//! 插件运行状态与资源占用。
//!
//! 宿主把三类运行迹象汇总到插件维度：
//! - 可见插件窗口 `plugin-<id>`；
//! - 隐藏窗口：provider / 动态入口后台页 / 无头动作；
//! - 原生 sidecar 进程，以及该插件的 WebView2 进程树。
//!
//! 资源占用来自 sysinfo 的进程快照：按 sidecar PID 与 WebView2 profile 目录
//! 匹配进程，再沿父子关系补齐渲染 / GPU 子进程。CPU 百分比基于两次刷新的差值。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Manager};

use crate::core::plugin::{
    is_dynamic_window_label, is_headless_action_label, plugin_id_from_label,
};
use crate::registry::PluginRegistry;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeWindow {
    pub label: String,
    /// `visible` | `provider` | `dynamic` | `action` | `background`
    pub kind: String,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRuntimeStatus {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub background: bool,
    pub running: bool,
    pub windows: Vec<RuntimeWindow>,
    pub sidecar_pid: Option<u32>,
    pub memory_bytes: u64,
    pub cpu_percent: f64,
    pub process_count: usize,
}

struct ProcessSnapshot {
    children: HashMap<u32, Vec<u32>>,
    memory: HashMap<u32, u64>,
    cpu: HashMap<u32, f32>,
    cmdlines: HashMap<u32, String>,
}

static PROCESS_SYSTEM: OnceLock<Mutex<System>> = OnceLock::new();

fn snapshot_processes() -> Option<ProcessSnapshot> {
    let cell = PROCESS_SYSTEM.get_or_init(|| Mutex::new(System::new().unwrap_or_default_system()));
    let mut system = cell.lock().unwrap_or_else(|error| error.into_inner());
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_memory()
            .with_cpu()
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );
    let mut snapshot = ProcessSnapshot {
        children: HashMap::new(),
        memory: HashMap::new(),
        cpu: HashMap::new(),
        cmdlines: HashMap::new(),
    };
    let mut start_times: HashMap<u32, u64> = HashMap::new();
    let mut parent_edges: Vec<(u32, u32, u64)> = Vec::new();
    for (pid, process) in system.processes() {
        let pid = pid.as_u32();
        let start_time = process.start_time();
        start_times.insert(pid, start_time);
        if let Some(parent) = process.parent() {
            parent_edges.push((pid, parent.as_u32(), start_time));
        }
        snapshot.memory.insert(pid, process.memory());
        snapshot.cpu.insert(pid, process.cpu_usage());
        let command = process
            .cmd()
            .iter()
            .map(|part| part.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join(" ")
            .replace('/', "\\")
            .to_lowercase();
        snapshot.cmdlines.insert(pid, command);
    }
    for (pid, parent, child_start) in parent_edges {
        if start_times
            .get(&parent)
            .is_some_and(|&parent_start| child_start >= parent_start)
        {
            snapshot.children.entry(parent).or_default().push(pid);
        }
    }
    Some(snapshot)
}

trait SystemFallback {
    fn unwrap_or_default_system(self) -> System;
}

impl SystemFallback for Result<System, sysinfo::Error> {
    fn unwrap_or_default_system(self) -> System {
        self.unwrap_or_else(|_| {
            // System::new 失败时返回空系统；下次刷新仍会尝试重新填充。
            System::new_with_specifics(sysinfo::RefreshKind::nothing())
                .unwrap_or_else(|_| unreachable!("空 RefreshKind 不应失败"))
        })
    }
}

fn normalize_path(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .to_lowercase()
        .trim_end_matches('\\')
        .to_string()
}

fn profile_needles<R: tauri::Runtime>(app: &AppHandle<R>, plugin_id: &str) -> Vec<String> {
    let mut needles = Vec::new();
    if let Ok(root) = crate::webview_profile::local_plugin_root(app) {
        needles.push(format!("{}\\", normalize_path(&root.join(plugin_id))));
    }
    if let Ok(root) = crate::webview_profile::legacy_plugin_root(app) {
        needles.push(format!("{}\\", normalize_path(&root.join(plugin_id))));
    }
    needles
}

fn collect_descendants(
    root_pids: &[u32],
    children: &HashMap<u32, Vec<u32>>,
    out: &mut HashSet<u32>,
) {
    let mut queue: VecDeque<u32> = VecDeque::new();
    for pid in root_pids {
        if out.insert(*pid) {
            queue.push_back(*pid);
        }
    }
    while let Some(pid) = queue.pop_front() {
        if let Some(kids) = children.get(&pid) {
            for kid in kids {
                if out.insert(*kid) {
                    queue.push_back(*kid);
                }
            }
        }
    }
}

#[tauri::command]
pub async fn plugin_runtime_status(app: AppHandle) -> Result<Vec<PluginRuntimeStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || plugin_runtime_status_blocking(&app))
        .await
        .map_err(|e| format!("采集插件运行状态失败：{e}"))?
}

fn plugin_runtime_status_blocking(app: &AppHandle) -> Result<Vec<PluginRuntimeStatus>, String> {
    let plugins = app.state::<PluginRegistry>().list_valid();
    let windows = app.webview_windows();
    let mut windows_by_plugin: HashMap<String, Vec<RuntimeWindow>> = HashMap::new();
    for (label, window) in windows {
        if !label.starts_with("plugin-") {
            continue;
        }
        let Ok(plugin_id) = plugin_id_from_label(&label) else {
            continue;
        };
        let visible = window.is_visible().unwrap_or(false);
        let kind = if is_headless_action_label(&label) {
            "action"
        } else if is_dynamic_window_label(&label) {
            "dynamic"
        } else if label == format!("plugin-{plugin_id}") {
            if visible {
                "visible"
            } else {
                "provider"
            }
        } else {
            "background"
        };
        windows_by_plugin
            .entry(plugin_id)
            .or_default()
            .push(RuntimeWindow {
                label,
                kind: kind.to_string(),
                visible,
            });
    }

    let sidecars: HashMap<String, u32> = app
        .state::<crate::native::NativeManager>()
        .snapshot_pids()
        .into_iter()
        .collect();
    let snapshot = snapshot_processes();

    let mut result = Vec::new();
    for plugin in plugins {
        if plugin.system {
            continue;
        }
        let mut plugin_windows = windows_by_plugin.remove(&plugin.id).unwrap_or_default();
        plugin_windows.sort_by(|left, right| {
            left.kind
                .cmp(&right.kind)
                .then(left.label.cmp(&right.label))
        });
        let sidecar_pid = sidecars.get(&plugin.id).copied();

        let mut pids: HashSet<u32> = HashSet::new();
        if let Some(snapshot) = snapshot.as_ref() {
            let mut roots: Vec<u32> = Vec::new();
            if let Some(pid) = sidecar_pid {
                roots.push(pid);
            }
            let needles = profile_needles(app, &plugin.id);
            if !needles.is_empty() {
                for (pid, command) in &snapshot.cmdlines {
                    if needles.iter().any(|needle| command.contains(needle)) {
                        roots.push(*pid);
                    }
                }
            }
            collect_descendants(&roots, &snapshot.children, &mut pids);
        }

        let mut memory_bytes = 0u64;
        let mut cpu_percent = 0.0f64;
        if let Some(snapshot) = snapshot.as_ref() {
            for pid in &pids {
                memory_bytes += snapshot.memory.get(pid).copied().unwrap_or(0);
                cpu_percent += snapshot.cpu.get(pid).copied().unwrap_or(0.0) as f64;
            }
        }

        let visible = plugin_windows
            .iter()
            .any(|window| window.kind == "visible" && window.visible);
        let background = plugin_windows
            .iter()
            .any(|window| !(window.kind == "visible" && window.visible))
            || sidecar_pid.is_some();
        let running = visible || background || !pids.is_empty();
        result.push(PluginRuntimeStatus {
            id: plugin.id,
            name: plugin.name,
            visible,
            background,
            running,
            windows: plugin_windows,
            sidecar_pid,
            memory_bytes,
            cpu_percent,
            process_count: pids.len(),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descendants_follow_parent_tree() {
        let mut children = HashMap::new();
        children.insert(1, vec![2, 3]);
        children.insert(2, vec![4]);
        let mut out = HashSet::new();
        collect_descendants(&[1], &children, &mut out);
        assert_eq!(out, HashSet::from([1, 2, 3, 4]));
    }

    #[test]
    fn profile_needles_use_backslashes_and_lowercase() {
        let path = normalize_path(std::path::Path::new(
            r"C:/Users/Test/AppData/Local/app.kitova.desktop/plugin-webview-data/Demo",
        ));
        assert_eq!(
            path,
            r"c:\users\test\appdata\local\app.kitova.desktop\plugin-webview-data\demo"
        );
    }
}
