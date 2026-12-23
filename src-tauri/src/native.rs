//! 插件原生 sidecar 管理。
//!
//! 进程本身由 [`crate::process::sidecar`] 管理，本模块只负责：
//! - 安全校验（command 必须位于插件目录内）
//! - 按插件生命周期回收（窗口销毁 / 宿主退出）
//! - 对外暴露 `native_call` 命令

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::capability::PluginContext;
use crate::core::permission::Permission;
use crate::core::plugin::{is_authorized, NativeConfig, PluginMeta};
use crate::process::sidecar::{Sidecar, DIALOG_TIMEOUT};
use crate::registry::PluginRegistry;

/// ADB 配对、连接和 mDNS 收敛都属于可感知的网络操作。移动设备与
/// 无线调试握手经常超过普通 RPC 的 5 秒预算，但也不应等待文件对话框
/// 级别的 180 秒。
const ADB_OPERATION_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Default)]
pub struct NativeManager {
    procs: Mutex<HashMap<String, Arc<Sidecar>>>,
}

impl NativeManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// 获取或启动插件的 sidecar
    fn ensure_started(
        &self,
        plugin_id: &str,
        plugin_dir: &Path,
        native: &NativeConfig,
    ) -> Result<Arc<Sidecar>, String> {
        // 快路径：短暂持锁取一次已有进程。**磁盘校验与 spawn 都放到锁外** ——
        // 原来整段都压在 procs 这一把全局锁里，两次 canonicalize 加 subshell
        // 创建会让所有插件的首次 native 调用互相串行。
        if let Some(sidecar) = self.live(plugin_id) {
            return Ok(sidecar);
        }

        // command 必须位于插件目录内（防越权执行）
        if native.command.contains("..") || Path::new(&native.command).is_absolute() {
            return Err(format!(
                "非法 native.command '{}'：必须是插件目录内的相对路径",
                native.command
            ));
        }
        let exe = plugin_dir.join(&native.command);
        let canon_dir = plugin_dir.canonicalize().map_err(|e| e.to_string())?;
        let canon_exe = exe.canonicalize().map_err(|_| {
            format!(
                "原生可执行文件 '{}' 不存在（先编译/放入插件目录）",
                native.command
            )
        })?;
        if !canon_exe.starts_with(&canon_dir) {
            return Err("native.command 越出了插件目录".into());
        }

        // 再进一次锁：上面的两次 canonicalize 之间，别的调用可能已经把它拉起来了
        let mut procs = self.procs.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(sidecar) = procs.get(plugin_id) {
            if sidecar.is_alive() {
                return Ok(Arc::clone(sidecar));
            }
            procs.remove(plugin_id);
        }
        let sidecar = Sidecar::start(plugin_id, &canon_exe, &native.args, plugin_dir)?;
        procs.insert(plugin_id.to_string(), Arc::clone(&sidecar));
        Ok(sidecar)
    }

    /// 取一个**存活**的 sidecar；已退出的顺手清掉。
    fn live(&self, plugin_id: &str) -> Option<Arc<Sidecar>> {
        let mut procs = self.procs.lock().unwrap_or_else(|error| error.into_inner());
        let alive = procs
            .get(plugin_id)
            .filter(|s| s.is_alive())
            .map(Arc::clone);
        if alive.is_none() {
            procs.remove(plugin_id);
        }
        alive
    }

    /// 当前存活的 sidecar 进程快照（插件 ID → PID）。
    pub fn snapshot_pids(&self) -> Vec<(String, u32)> {
        let mut procs = self.procs.lock().unwrap_or_else(|error| error.into_inner());
        let mut out = Vec::new();
        let stale: Vec<String> = procs
            .iter()
            .filter(|(_, sidecar)| !sidecar.is_alive())
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            procs.remove(&id);
        }
        for (id, sidecar) in procs.iter() {
            if sidecar.is_alive() {
                out.push((id.clone(), sidecar.pid()));
            }
        }
        out
    }

    /// 回收某插件的进程
    pub fn kill_plugin(&self, plugin_id: &str) {
        let sidecar = self
            .procs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(plugin_id);
        if let Some(sidecar) = sidecar {
            sidecar.kill();
            eprintln!("[Kitova] 已回收插件 '{plugin_id}' 的原生进程");
        }
    }

    /// 仅当当前登记的仍是同一个 `Sidecar` 实例时才回收，避免超时并发误杀新拉起的健康进程。
    pub fn remove_if_same(&self, plugin_id: &str, target: &Arc<Sidecar>) {
        let removed = {
            let mut procs = self.procs.lock().unwrap_or_else(|error| error.into_inner());
            let same = procs
                .get(plugin_id)
                .is_some_and(|current| Arc::ptr_eq(current, target));
            if same {
                procs.remove(plugin_id)
            } else {
                None
            }
        };
        if let Some(sidecar) = removed {
            sidecar.kill();
            eprintln!("[Kitova] 已淘汰插件 '{plugin_id}' 的失效原生进程");
        }
    }

    /// 宿主退出时全量清理
    pub fn kill_all(&self) {
        let drained: Vec<(String, Arc<Sidecar>)> = self
            .procs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .drain()
            .collect();
        for (id, sidecar) in drained {
            sidecar.kill();
            eprintln!("[Kitova] 退出清理：已终止插件 '{id}' 的原生进程");
        }
    }
}

fn parse_keep_alive(result: &Value) -> bool {
    result
        .get("keepAlive")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn has_plugin_window<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
    exclude_label: Option<&str>,
) -> bool {
    let exact = format!("plugin-{plugin_id}");
    let prefix = format!("plugin-{plugin_id}:");
    app.webview_windows().keys().any(|label| {
        exclude_label != Some(label.as_str()) && (*label == exact || label.starts_with(&prefix))
    })
}

fn can_keep_alive<R: Runtime>(app: &AppHandle<R>, meta: &PluginMeta) -> bool {
    !meta.is_draft()
        && meta
            .native
            .as_ref()
            .is_some_and(NativeConfig::supports_keep_alive)
        && meta
            .permissions
            .iter()
            .any(|permission| permission == Permission::Native.as_str())
        && is_authorized(meta)
        && !crate::store::plugin_state::is_disabled(app, &meta.id)
}

fn can_autostart<R: Runtime>(app: &AppHandle<R>, meta: &PluginMeta) -> bool {
    can_keep_alive(app, meta) && meta.native.as_ref().is_some_and(|n| n.autostart)
}

/// 插件窗口销毁时决定回收还是保活原生 sidecar。
///
/// 当同一插件已无其他窗口时：
/// - 未声明 `native.keepAlive` / `native.autostart`（或已停用/撤权）→ 立即同步回收；
/// - 声明了后台保活 → 在工作线程向 sidecar 查询 `background_status`，返回 `{ keepAlive: true }`
///   时保留进程在托盘后台继续运行，否则回收。
pub fn handle_window_destroyed<R: Runtime>(
    app: AppHandle<R>,
    plugin_id: String,
    destroyed_label: String,
) {
    if has_plugin_window(&app, &plugin_id, Some(&destroyed_label)) {
        return;
    }

    let meta = app.state::<PluginRegistry>().get(&plugin_id);
    if !meta.as_ref().is_some_and(|item| can_keep_alive(&app, item)) {
        app.state::<NativeManager>().kill_plugin(&plugin_id);
        return;
    }

    let Some(sidecar) = app.state::<NativeManager>().live(&plugin_id) else {
        return;
    };

    let thread_app = app.clone();
    let thread_id = plugin_id.clone();
    let spawn = std::thread::Builder::new()
        .name(format!("native-keepalive-{plugin_id}"))
        .spawn(move || {
            let keep = sidecar
                .request_with_timeout("background_status", json!({}), Duration::from_secs(2))
                .map(|value| parse_keep_alive(&value))
                .unwrap_or(false);
            if keep {
                eprintln!("[Kitova] 插件 '{thread_id}' 的原生 sidecar 保持后台运行");
            } else if !has_plugin_window(&thread_app, &thread_id, None) {
                thread_app
                    .state::<NativeManager>()
                    .remove_if_same(&thread_id, &sidecar);
            }
        });
    if let Err(error) = spawn {
        eprintln!("[Kitova] 创建 sidecar 保活检查线程失败（{plugin_id}）: {error}");
        app.state::<NativeManager>().kill_plugin(&plugin_id);
    }
}

fn bootstrap_background_sidecar<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) {
    let Some(meta) = app.state::<PluginRegistry>().get(plugin_id) else {
        return;
    };
    if !can_autostart(app, &meta) {
        return;
    }
    let Some(native) = meta.native.as_ref() else {
        return;
    };

    let manager = app.state::<NativeManager>();
    if manager.live(plugin_id).is_some() {
        return;
    }

    let has_storage = meta
        .permissions
        .iter()
        .any(|permission| permission == Permission::Storage.as_str());
    let storage = if has_storage {
        match crate::capability::storage::load_for_background(app, plugin_id) {
            Ok(Some(value)) => Some(value),
            Ok(None) => return,
            Err(error) => {
                eprintln!("[Kitova] 读取插件 '{plugin_id}' 后台存储失败: {error}");
                return;
            }
        }
    } else {
        None
    };

    let sidecar = match manager.ensure_started(plugin_id, &meta.dir, native) {
        Ok(sidecar) => sidecar,
        Err(error) => {
            eprintln!("[Kitova] 后台启动插件 '{plugin_id}' 的 sidecar 失败: {error}");
            return;
        }
    };

    let keep = match sidecar.request_with_timeout(
        "background_start",
        json!({ "storage": storage }),
        Duration::from_secs(5),
    ) {
        Ok(value) => parse_keep_alive(&value),
        Err(error) => {
            eprintln!("[Kitova] 插件 '{plugin_id}' 后台初始化失败: {error}");
            false
        }
    };

    if keep {
        eprintln!("[Kitova] 插件 '{plugin_id}' 后台服务已自动启动");
    } else if !has_plugin_window(app, plugin_id, None) {
        manager.remove_if_same(plugin_id, &sidecar);
    }
}

/// 宿主启动时在后台拉起声明了 `native.autostart` 的已授权插件 sidecar（不创建 WebView2）。
pub fn start_background_sidecars<R: Runtime>(app: AppHandle<R>) {
    let ids: Vec<String> = app
        .state::<PluginRegistry>()
        .list()
        .into_iter()
        .filter(|meta| can_autostart(&app, meta))
        .map(|meta| meta.id)
        .collect();
    if ids.is_empty() {
        return;
    }

    let spawn = std::thread::Builder::new()
        .name("native-autostart".to_string())
        .spawn(move || {
            for id in ids {
                bootstrap_background_sidecar(&app, &id);
            }
        });
    if let Err(error) = spawn {
        eprintln!("[Kitova] 后台 sidecar 自启线程创建失败: {error}");
    }
}

/// 授权或重新启用插件后，按需在后台拉起自启 sidecar。
pub fn spawn_background_sidecar<R: Runtime>(app: AppHandle<R>, plugin_id: String) {
    let should_start = app
        .state::<PluginRegistry>()
        .get(&plugin_id)
        .is_some_and(|meta| can_autostart(&app, &meta));
    if !should_start {
        return;
    }

    let thread_id = plugin_id.clone();
    let spawn = std::thread::Builder::new()
        .name(format!("native-autostart-{plugin_id}"))
        .spawn(move || {
            bootstrap_background_sidecar(&app, &thread_id);
        });
    if let Err(error) = spawn {
        eprintln!("[Kitova] 后台 sidecar 启动线程创建失败（{plugin_id}）: {error}");
    }
}

/// 注册表刷新后校正无窗口后台运行的 sidecar：
/// - 已被删除 / 停用 / 撤权 / 取消保活的，立即回收；
/// - 文件被热更新触碰的，重启后台实例以加载新资源。
pub fn reconcile_background_sidecars<R: Runtime>(
    app: &AppHandle<R>,
    affected_ids: &HashSet<String>,
) {
    let manager = app.state::<NativeManager>();
    let registry = app.state::<PluginRegistry>();
    for (id, _) in manager.snapshot_pids() {
        if has_plugin_window(app, &id, None) {
            continue;
        }
        let meta = registry.get(&id);
        if !meta.as_ref().is_some_and(|item| can_keep_alive(app, item)) {
            manager.kill_plugin(&id);
        } else if affected_ids.contains(&id) {
            manager.kill_plugin(&id);
            spawn_background_sidecar(app.clone(), id);
        }
    }
}

fn require_native_sidecar_meta<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
) -> Result<(PluginMeta, NativeConfig), String> {
    let meta = app
        .state::<PluginRegistry>()
        .get(plugin_id)
        .ok_or_else(|| format!("未找到插件 '{plugin_id}'"))?;
    if meta.is_draft() {
        return Err(format!("插件 '{plugin_id}' 当前不可用"));
    }
    if !meta.system && crate::store::plugin_state::is_disabled(app, plugin_id) {
        return Err(format!("插件 '{plugin_id}' 已停用"));
    }
    if !meta
        .permissions
        .iter()
        .any(|permission| permission == Permission::Native.as_str())
    {
        return Err(format!("插件 '{plugin_id}' 未声明 native 权限"));
    }
    if !is_authorized(&meta) {
        return Err(format!("插件 '{plugin_id}' 未授权或权限已变更"));
    }
    let native = meta
        .native
        .clone()
        .ok_or_else(|| format!("插件 '{plugin_id}' 未配置 native.command"))?;
    Ok((meta, native))
}

/// 宿主直接调用已授权插件的原生 sidecar（按需拉起），供无 WebView 的后台能力使用。
pub(crate) fn call_plugin_sidecar<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let (meta, native) = require_native_sidecar_meta(app, plugin_id)?;
    let sidecar = app
        .state::<NativeManager>()
        .ensure_started(plugin_id, &meta.dir, &native)?;
    sidecar.request_with_timeout(method, params, timeout)
}

/// 仅当插件的原生 sidecar 已经在运行时发送通知式 RPC，避免仅为清理缓存而冷启进程。
pub(crate) fn call_live_plugin_sidecar<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<(), String> {
    let Some(sidecar) = app.state::<NativeManager>().live(plugin_id) else {
        return Ok(());
    };
    let _ = require_native_sidecar_meta(app, plugin_id)?;
    sidecar
        .request_with_timeout(method, params, timeout)
        .map(|_| ())
}

/// 前端 → 宿主 → 原生 sidecar 的 JSON-RPC 调用。
/// 需要 `native` 权限；方法/参数由插件自定义。
#[tauri::command]
pub async fn native_call(
    app: AppHandle,
    window: WebviewWindow,
    method: String,
    params: Value,
) -> Result<Value, String> {
    // 统一门禁：身份推导 + 授权 + 权限校验
    let ctx = PluginContext::from_window(&app, &window)?;
    ctx.require(Permission::Native)?;
    // 只取需要的两个小值（native 配置 + 插件目录），不整份克隆 PluginMeta
    let (native, plugin_dir) = ctx
        .with_meta(|m| (m.native.clone(), m.dir.clone()))
        .ok_or_else(|| "插件不存在或已被移除".to_string())?;
    let native = native.ok_or_else(|| "插件未配置 native sidecar".to_string())?;

    // 拉起/复用进程（可阻塞，放阻塞线程池）
    let app2 = app.clone();
    let pid2 = ctx.id.clone();
    let sidecar = tauri::async_runtime::spawn_blocking(move || {
        let manager = app2.state::<NativeManager>();
        manager.ensure_started(&pid2, &plugin_dir, &native)
    })
    .await
    .map_err(|e| format!("任务调度失败: {e}"))??;

    // JSON-RPC 调用（阻塞读，放阻塞线程池）。
    // 文件对话框和大文件扫描可能持续很久，不能套用普通方法的 5 秒超时。
    let timeout = native_call_timeout(&method);
    let cleanup_ref = Arc::clone(&sidecar);
    let request_plugin_id = ctx.id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        sidecar.request_with_timeout(&method, params, timeout)
    })
    .await
    .map_err(|e| format!("任务调度失败: {e}"))?;

    // 超时或管道断开后 sidecar 会标记为不健康并自行回收；这里仅淘汰出错的实例，
    // 防止并发请求刚拉起的新健康进程被误杀。
    if result.is_err() && !cleanup_ref.is_alive() {
        app.state::<NativeManager>()
            .remove_if_same(&request_plugin_id, &cleanup_ref);
    }
    result
}

/// 原生调用的超时策略。
///
/// ADB 无线操作需要覆盖设备握手和 mDNS 收敛；其余配置为长任务的方法
/// 使用 180 秒窗口，普通 RPC 保持 5 秒。
fn native_call_timeout(method: &str) -> Duration {
    if method.starts_with("adb_") {
        return ADB_OPERATION_TIMEOUT;
    }
    if method.starts_with("scene_") {
        return DIALOG_TIMEOUT;
    }

    const LONG_RUNNING: &[&str] = &[
        "pick_images",
        "save_image",
        "pick_files",
        "pick_folder",
        "scan_files",
        "hash_files",
        "rename_files",
        "undo_rename",
        "find_duplicates",
        "send_request",
        "scan_projects",
        "git_status",
        "git_action",
        "package_windows",
        "list_installers",
        "list_devices",
        "session_action",
        "session_request",
        "network_snapshot",
        "refresh_control_state",
        "test_connectivity",
        "set_internet_block",
        "set_throttle",
        "reset_network_controls",
        "set_dns",
    ];
    if LONG_RUNNING.contains(&method) {
        DIALOG_TIMEOUT
    } else {
        Duration::from_secs(5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_operations_get_the_long_timeout() {
        assert_eq!(native_call_timeout("scene_execute_plan"), DIALOG_TIMEOUT);
        assert_eq!(native_call_timeout("scene_list_processes"), DIALOG_TIMEOUT);
    }

    #[test]
    fn adb_operations_get_a_network_timeout() {
        for method in [
            "adb_status",
            "adb_pair",
            "adb_connect",
            "adb_disconnect",
            "adb_restart",
            "adb_tcpip",
        ] {
            assert_eq!(
                native_call_timeout(method),
                ADB_OPERATION_TIMEOUT,
                "{method}"
            );
        }
    }

    #[test]
    fn long_running_native_methods_get_the_long_timeout() {
        for method in [
            "pick_files",
            "pick_folder",
            "scan_files",
            "hash_files",
            "rename_files",
            "undo_rename",
            "find_duplicates",
            "send_request",
            "scan_projects",
            "git_action",
            "package_windows",
            "list_devices",
            "session_action",
            "session_request",
            "network_snapshot",
            "refresh_control_state",
            "test_connectivity",
            "set_internet_block",
            "set_throttle",
            "reset_network_controls",
            "set_dns",
        ] {
            assert_eq!(native_call_timeout(method), DIALOG_TIMEOUT, "{method}");
        }
        assert_eq!(native_call_timeout("ping"), Duration::from_secs(5));
    }

    #[test]
    fn parse_keep_alive_requires_explicit_true_boolean() {
        assert!(parse_keep_alive(&json!({ "keepAlive": true })));
        assert!(!parse_keep_alive(&json!({ "keepAlive": false })));
        assert!(!parse_keep_alive(&json!({})));
        assert!(!parse_keep_alive(&json!({ "keepAlive": "true" })));
        assert!(!parse_keep_alive(&Value::Null));
    }
}
