//! WebView2 配置占用统计与可再生缓存清理。
//!
//! 这里只处理 WebView2 的缓存类数据：
//! - 运行中的窗口优先走 `ICoreWebView2Profile2::ClearBrowsingData`
//!   （只选 Disk Cache / Cache Storage / Service Workers）
//! - 已关闭的插件窗口直接删除固定缓存目录
//!
//! localStorage、IndexedDB、Cookie、插件 KV 与用户配置都不在清理范围内。
//! 若文件被运行中的 WebView 锁住，会记录为待清理，并在下次启动或退出时重试。

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use crate::core::plugin::valid_plugin_id;
use crate::registry::PluginRegistry;
use crate::webview_profile::{
    env_app_roots, legacy_plugin_root, local_plugin_root, main_profile_webview_root,
    plugin_profile_roots, profile_roots_from_key, MAIN_PROFILE_KEY, PLUGIN_PROFILE_KEY_PREFIX,
    WEBVIEW_DIR,
};

const PENDING_FILE: &str = "webview-cache-pending.json";

/// 只包含可以重新生成、且不承载业务状态的目录。
const CACHE_SUBDIRS: &[&[&str]] = &[
    &["Default", "Cache"],
    &["Default", "Code Cache"],
    &["Default", "GPUCache"],
    &["Default", "DawnWebGPUCache"],
    &["Default", "DawnGraphiteCache"],
    &["GPUPersistentCache"],
    &["GrShaderCache"],
    &["ShaderCache"],
    &["component_crx_cache"],
    &["WidevineCdm"],
    &["Subresource Filter"],
];

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WebViewCacheKind {
    Main,
    Plugin,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebViewCacheProfile {
    /// 稳定标识：`main` 或 `plugin:<插件 ID>`。
    pub key: String,
    pub kind: WebViewCacheKind,
    pub name: String,
    pub plugin_id: Option<String>,
    pub total_bytes: u64,
    pub cache_bytes: u64,
    pub in_use: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebViewCacheStats {
    pub total_bytes: u64,
    pub cache_bytes: u64,
    pub profiles: Vec<WebViewCacheProfile>,
    pub pending_cleanup: bool,
    pub scanned_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebViewCacheClearResult {
    pub freed_bytes: u64,
    pub failed_files: usize,
    pub failed_profiles: Vec<String>,
    pub pending: bool,
    pub warning: Option<String>,
    pub stats: WebViewCacheStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PendingCleanup {
    profiles: Vec<String>,
}

#[derive(Debug, Clone)]
struct ProfileTarget {
    key: String,
    kind: WebViewCacheKind,
    name: String,
    plugin_id: Option<String>,
    roots: Vec<PathBuf>,
    in_use: bool,
    installed: bool,
}

#[derive(Debug, Default)]
struct ClearOutcome {
    freed_bytes: u64,
    failed_files: usize,
}

/// 扫描所有 WebView2 配置的占用。文件遍历放到 blocking 线程，避免堵塞 IPC。
#[tauri::command]
pub async fn webview_cache_stats(app: AppHandle) -> Result<WebViewCacheStats, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pending_cleanup = pending_path(&app)?.is_file();
        let targets = collect_targets(&app)?;
        Ok(scan_targets(targets, pending_cleanup))
    })
    .await
    .map_err(|e| format!("读取 WebView2 缓存失败: {e}"))?
}

/// 清理指定配置或全部配置的可再生缓存。
///
/// `target` 取值为 `all`、`main` 或 `plugin:<插件 ID>`。
#[tauri::command]
pub async fn clear_webview_cache(
    app: AppHandle,
    target: String,
) -> Result<WebViewCacheClearResult, String> {
    let prepare_handle = app.clone();
    let (selected, selected_keys, before_cache_bytes) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let targets = collect_targets(&prepare_handle)?;
            let selected = select_targets(&targets, &target)?;
            let selected_keys: BTreeSet<String> =
                selected.iter().map(|item| item.key.clone()).collect();
            let roots_before = selected
                .iter()
                .flat_map(|item| item.roots.iter().cloned())
                .collect::<Vec<_>>();
            let before_cache_bytes = roots_before
                .iter()
                .map(|root| tree_sizes(root).1)
                .sum::<u64>();
            Ok((selected, selected_keys, before_cache_bytes))
        })
        .await
        .map_err(|e| format!("读取清理前缓存占用失败: {e}"))??;

    // 运行中的 WebView 先走官方清理接口；它不会删除 localStorage / IndexedDB。
    let mut runtime_failed = BTreeSet::new();
    for item in &selected {
        if !item.in_use {
            continue;
        }
        if let Err(e) = clear_runtime_cache(&app, item).await {
            eprintln!(
                "[Kitova] 清理运行中的 WebView2 缓存失败（{}）: {e}",
                item.key
            );
            runtime_failed.insert(item.key.clone());
        }
    }

    let clear_targets = selected;
    let (file_freed_bytes, failed_files, file_failed_profiles) =
        tauri::async_runtime::spawn_blocking(move || {
            let mut freed_bytes = 0_u64;
            let mut failed_files = 0_usize;
            let mut failed_profiles = Vec::new();
            for item in &clear_targets {
                let outcome = clear_profile_files(&item.roots);
                freed_bytes = freed_bytes.saturating_add(outcome.freed_bytes);
                failed_files = failed_files.saturating_add(outcome.failed_files);
                if outcome.failed_files > 0 {
                    failed_profiles.push(item.key.clone());
                }
            }
            (freed_bytes, failed_files, failed_profiles)
        })
        .await
        .map_err(|e| format!("清理 WebView2 缓存失败: {e}"))?;

    // 运行中 WebView 的 runtime 清理是异步的，给 Chromium 一小段时间落盘。
    tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(350)))
        .await
        .map_err(|e| format!("等待 WebView2 缓存清理落盘失败: {e}"))?;

    let runtime_failed_any = !runtime_failed.is_empty();
    let mut failed_profiles: BTreeSet<String> = file_failed_profiles.into_iter().collect();
    failed_profiles.extend(runtime_failed);
    let failed_profiles = failed_profiles.into_iter().collect::<Vec<_>>();

    let marker_path = pending_path(&app)?;
    let mut warning = None;
    let pending = match update_pending(&marker_path, &selected_keys, &failed_profiles) {
        Ok(pending) => pending,
        Err(e) => {
            warning = Some(format!("部分缓存未能清理，且无法安排下次启动重试：{e}"));
            false
        }
    };

    let marker_exists = marker_path.is_file();
    let scan_handle = app.clone();
    let stats = tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
        let remaining_targets = collect_targets(&scan_handle)?;
        Ok(scan_targets(remaining_targets, marker_exists))
    })
    .await
    .map_err(|e| format!("刷新 WebView2 缓存占用失败: {e}"))??;

    let after_cache_bytes = stats
        .profiles
        .iter()
        .filter(|profile| selected_keys.contains(&profile.key))
        .map(|profile| profile.cache_bytes)
        .sum::<u64>();
    let freed_bytes = before_cache_bytes
        .saturating_sub(after_cache_bytes)
        .max(file_freed_bytes);

    if runtime_failed_any {
        warning.get_or_insert_with(|| "部分运行中的 WebView2 缓存清理失败".to_string());
    }

    Ok(WebViewCacheClearResult {
        freed_bytes,
        failed_files,
        failed_profiles,
        pending,
        warning,
        stats,
    })
}

/// 启动第一阶段调用：在上创建 WebView2 之前补做上次被占用文件的清理。
pub fn cleanup_pending_before_start() {
    let Some((roaming_root, local_root)) = env_app_roots() else {
        return;
    };
    cleanup_pending_at(&roaming_root.join(PENDING_FILE), &roaming_root, &local_root);
}

/// 退出阶段调用：窗口已关闭，再尝试一次被占用文件的清理。
pub fn cleanup_pending_on_exit<R: Runtime>(app: &AppHandle<R>) {
    let Ok(path) = pending_path(app) else {
        return;
    };
    let Ok(roaming_root) = app.path().app_data_dir() else {
        return;
    };
    let Ok(local_root) = app.path().app_local_data_dir() else {
        return;
    };
    cleanup_pending_at(&path, &roaming_root, &local_root);
}

fn cleanup_pending_at(path: &Path, roaming_root: &Path, local_root: &Path) {
    let pending = load_pending(path);
    if pending.is_empty() {
        let _ = fs::remove_file(path);
        return;
    }

    let mut failed = BTreeSet::new();
    let mut freed = 0_u64;
    for key in pending {
        let roots = profile_roots_from_key(&key, roaming_root, local_root);
        if roots.is_empty() {
            continue;
        }
        let outcome = clear_profile_files(&roots);
        freed = freed.saturating_add(outcome.freed_bytes);
        if outcome.failed_files > 0 {
            failed.insert(key);
        }
    }

    if freed > 0 {
        eprintln!(
            "[Kitova] 已补清理 WebView2 缓存 {:.1} MB",
            freed as f64 / 1024.0 / 1024.0
        );
    }

    if failed.is_empty() {
        let _ = fs::remove_file(path);
    } else {
        let _ = write_pending(path, &failed.into_iter().collect::<Vec<_>>());
    }
}

fn host_profile_window<R: Runtime>(app: &AppHandle<R>) -> Option<tauri::WebviewWindow<R>> {
    app.webview_windows()
        .into_iter()
        .find(|(label, _)| !label.starts_with("plugin-"))
        .map(|(_, window)| window)
}

fn collect_targets<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<ProfileTarget>, String> {
    let registry = app.state::<PluginRegistry>();
    let installed: HashMap<String, String> = registry
        .list()
        .into_iter()
        .map(|meta| (meta.id, meta.name))
        .collect();

    let mut targets = Vec::new();
    if let Ok(root) = main_profile_webview_root(app) {
        targets.push(ProfileTarget {
            key: MAIN_PROFILE_KEY.to_string(),
            kind: WebViewCacheKind::Main,
            name: "Kitova 主界面".to_string(),
            plugin_id: None,
            roots: vec![root],
            in_use: host_profile_window(app).is_some(),
            installed: true,
        });
    }

    let mut plugin_ids = BTreeSet::new();
    if let Ok(root) = local_plugin_root(app) {
        collect_profile_ids(&root, &mut plugin_ids);
    }
    if let Ok(root) = legacy_plugin_root(app) {
        collect_profile_ids(&root, &mut plugin_ids);
    }
    for plugin_id in plugin_ids {
        let roots = plugin_profile_roots(app, &plugin_id)?
            .into_iter()
            .map(|path| path.join(WEBVIEW_DIR))
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>();
        if roots.is_empty() {
            continue;
        }
        let window_label = format!("plugin-{plugin_id}");
        targets.push(ProfileTarget {
            key: format!("{PLUGIN_PROFILE_KEY_PREFIX}{plugin_id}"),
            kind: WebViewCacheKind::Plugin,
            name: installed
                .get(&plugin_id)
                .cloned()
                .unwrap_or_else(|| format!("已移除插件 · {plugin_id}")),
            installed: installed.contains_key(&plugin_id),
            plugin_id: Some(plugin_id),
            roots,
            in_use: app.get_webview_window(&window_label).is_some(),
        });
    }

    Ok(targets)
}

fn collect_profile_ids(root: &Path, ids: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if valid_plugin_id(&id) {
            ids.insert(id);
        }
    }
}

fn select_targets(targets: &[ProfileTarget], target: &str) -> Result<Vec<ProfileTarget>, String> {
    let normalized = target.trim().to_ascii_lowercase();
    if normalized == "all" {
        return Ok(targets.to_vec());
    }
    targets
        .iter()
        .find(|item| item.key == normalized)
        .cloned()
        .map(|item| vec![item])
        .ok_or_else(|| format!("未找到 WebView2 配置 '{target}'"))
}

fn scan_targets(targets: Vec<ProfileTarget>, pending_cleanup: bool) -> WebViewCacheStats {
    let mut profiles: Vec<WebViewCacheProfile> = targets
        .into_iter()
        .map(|item| {
            let (total_bytes, cache_bytes) = item.roots.iter().fold((0_u64, 0_u64), |acc, root| {
                let (total, cache) = tree_sizes(root);
                (acc.0.saturating_add(total), acc.1.saturating_add(cache))
            });
            WebViewCacheProfile {
                key: item.key,
                kind: item.kind,
                name: item.name,
                plugin_id: item.plugin_id,
                total_bytes,
                cache_bytes,
                in_use: item.in_use,
                installed: item.installed,
            }
        })
        .collect();

    profiles.sort_by(|left, right| {
        let kind_rank = |kind| match kind {
            WebViewCacheKind::Main => 0,
            WebViewCacheKind::Plugin => 1,
        };
        kind_rank(left.kind)
            .cmp(&kind_rank(right.kind))
            .then_with(|| right.cache_bytes.cmp(&left.cache_bytes))
            .then_with(|| left.name.cmp(&right.name))
    });

    WebViewCacheStats {
        total_bytes: profiles.iter().map(|item| item.total_bytes).sum(),
        cache_bytes: profiles.iter().map(|item| item.cache_bytes).sum(),
        profiles,
        pending_cleanup,
        scanned_at_ms: now_ms(),
    }
}

fn cache_paths(root: &Path) -> Vec<PathBuf> {
    CACHE_SUBDIRS
        .iter()
        .map(|parts| {
            parts
                .iter()
                .fold(root.to_path_buf(), |path, part| path.join(part))
        })
        .collect()
}

fn tree_sizes(root: &Path) -> (u64, u64) {
    let Ok(metadata) = fs::symlink_metadata(root) else {
        return (0, 0);
    };
    if metadata.file_type().is_symlink() {
        return (0, 0);
    }
    if metadata.is_file() {
        return (metadata.len(), 0);
    }
    if !metadata.is_dir() {
        return (0, 0);
    }

    let cache_roots = cache_paths(root);
    let mut total = 0_u64;
    let mut cache = 0_u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                if let Ok(metadata) = entry.metadata() {
                    total = total.saturating_add(metadata.len());
                    let path = entry.path();
                    if cache_roots
                        .iter()
                        .any(|cache_root| path.starts_with(cache_root))
                    {
                        cache = cache.saturating_add(metadata.len());
                    }
                }
            }
        }
    }
    (total, cache)
}

fn clear_profile_files(roots: &[PathBuf]) -> ClearOutcome {
    let mut outcome = ClearOutcome::default();
    for root in roots {
        for path in cache_paths(root) {
            let result = clear_tree(&path);
            outcome.freed_bytes = outcome.freed_bytes.saturating_add(result.freed_bytes);
            outcome.failed_files = outcome.failed_files.saturating_add(result.failed_files);
        }
    }
    outcome
}

fn clear_tree(root: &Path) -> ClearOutcome {
    let mut outcome = ClearOutcome::default();
    let Ok(metadata) = fs::symlink_metadata(root) else {
        return outcome;
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return outcome;
    }

    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                eprintln!("[Kitova] 读取缓存目录失败 {}: {e}", dir.display());
                outcome.failed_files = outcome.failed_files.saturating_add(1);
                continue;
            }
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                dirs.push(entry.path());
                stack.push(entry.path());
            } else if file_type.is_file() {
                files.push(entry.path());
            }
        }
    }

    for file in files {
        let size = fs::symlink_metadata(&file)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        match fs::remove_file(&file) {
            Ok(()) => outcome.freed_bytes = outcome.freed_bytes.saturating_add(size),
            Err(e) => {
                eprintln!(
                    "[Kitova] 删除 WebView2 缓存文件失败 {}: {e}",
                    file.display()
                );
                outcome.failed_files = outcome.failed_files.saturating_add(1);
            }
        }
    }

    dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for dir in dirs {
        let _ = fs::remove_dir(&dir);
    }
    outcome
}

#[cfg(windows)]
async fn clear_runtime_cache<R: Runtime>(
    app: &AppHandle<R>,
    target: &ProfileTarget,
) -> Result<(), String> {
    let window = match target.kind {
        WebViewCacheKind::Main => host_profile_window(app),
        WebViewCacheKind::Plugin => app.get_webview_window(&format!(
            "plugin-{}",
            target.plugin_id.as_deref().ok_or("插件配置缺少插件 ID")?
        )),
    };
    let Some(window) = window else {
        return Ok(());
    };

    let (tx, rx) = std::sync::mpsc::channel();
    let schedule_tx = tx.clone();
    let scheduled = window.with_webview(move |webview| {
        use webview2_com::ClearBrowsingDataCompletedHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Profile2, ICoreWebView2_13,
            COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            COREWEBVIEW2_BROWSING_DATA_KINDS_SERVICE_WORKERS,
        };
        use windows::core::Interface as _;

        let result = (|| -> windows::core::Result<()> {
            unsafe {
                let controller = webview.controller();
                let core = controller.CoreWebView2()?.cast::<ICoreWebView2_13>()?;
                let profile = core.Profile()?.cast::<ICoreWebView2Profile2>()?;
                let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
                    | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE
                    | COREWEBVIEW2_BROWSING_DATA_KINDS_SERVICE_WORKERS;
                let callback_tx = tx.clone();
                let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                    let message = if result.is_ok() {
                        Ok(())
                    } else {
                        Err(format!("ClearBrowsingData 失败: {result:?}"))
                    };
                    let _ = callback_tx.send(message);
                    Ok(())
                }));
                profile.ClearBrowsingData(kinds, &handler)?;
            }
            Ok(())
        })();

        if let Err(e) = result {
            let _ = tx.send(Err(format!("提交 WebView2 缓存清理失败: {e}")));
        }
    });
    if let Err(e) = scheduled {
        let _ = schedule_tx.send(Err(format!("调度 WebView2 缓存清理失败: {e}")));
    }

    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(Duration::from_secs(30))
            .map_err(|_| "等待 WebView2 缓存清理超时".to_string())?
    })
    .await
    .map_err(|e| format!("等待 WebView2 缓存清理失败: {e}"))?
}

#[cfg(not(windows))]
async fn clear_runtime_cache<R: Runtime>(
    _app: &AppHandle<R>,
    _target: &ProfileTarget,
) -> Result<(), String> {
    Ok(())
}

fn pending_path<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join(PENDING_FILE))
}

fn load_pending(path: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(pending) = serde_json::from_str::<PendingCleanup>(&raw) else {
        return Vec::new();
    };
    pending
        .profiles
        .into_iter()
        .map(|key| key.to_ascii_lowercase())
        .filter(|key| profile_key_is_valid(key))
        .collect()
}

fn update_pending(
    path: &Path,
    selected: &BTreeSet<String>,
    failed: &[String],
) -> Result<bool, String> {
    let mut next: BTreeSet<String> = load_pending(path)
        .into_iter()
        .filter(|key| !selected.contains(key))
        .collect();
    next.extend(failed.iter().map(|key| key.to_ascii_lowercase()));
    if next.is_empty() {
        let _ = fs::remove_file(path);
        return Ok(false);
    }
    write_pending(path, &next.into_iter().collect::<Vec<_>>())?;
    Ok(true)
}

fn write_pending(path: &Path, profiles: &[String]) -> Result<(), String> {
    let payload = PendingCleanup {
        profiles: profiles.to_vec(),
    };
    let text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    crate::store::atomic::write(path, text)
}

fn profile_key_is_valid(key: &str) -> bool {
    if key == MAIN_PROFILE_KEY {
        return true;
    }
    key.strip_prefix(PLUGIN_PROFILE_KEY_PREFIX)
        .is_some_and(valid_plugin_id)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("kitova-webview-cache-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn cache_scan_and_clear_preserves_business_data() {
        let root = temp_root("clear");
        let profile = root.join(WEBVIEW_DIR);
        let cache = profile.join("Default").join("Cache");
        let keep = profile.join("Default").join("WebStorage");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&keep).unwrap();
        fs::write(cache.join("entry.bin"), vec![1_u8; 4096]).unwrap();
        fs::write(keep.join("state.json"), b"keep").unwrap();

        assert!(tree_sizes(&cache).0 >= 4096);
        let (total, cached) = tree_sizes(&profile);
        assert!(total >= 4100);
        assert_eq!(cached, 4096);

        let outcome = clear_profile_files(std::slice::from_ref(&profile));
        assert!(outcome.freed_bytes >= 4096);
        assert_eq!(outcome.failed_files, 0);
        assert!(!cache.exists());
        assert!(keep.join("state.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn profile_keys_resolve_local_and_legacy_roots_and_reject_invalid_ids() {
        let roaming = PathBuf::from(r"C:\roaming");
        let local = PathBuf::from(r"C:\local");
        assert_eq!(
            profile_roots_from_key("main", &roaming, &local),
            vec![local.join(WEBVIEW_DIR)]
        );
        let plugin_roots = profile_roots_from_key("plugin:hello", &roaming, &local);
        assert_eq!(plugin_roots.len(), 2);
        assert_eq!(
            plugin_roots[0],
            local
                .join(crate::webview_profile::PLUGIN_WEBVIEW_DIR)
                .join("hello")
                .join(WEBVIEW_DIR)
        );
        assert_eq!(
            plugin_roots[1],
            roaming
                .join(crate::webview_profile::PLUGIN_WEBVIEW_DIR)
                .join("hello")
                .join(WEBVIEW_DIR)
        );
        assert!(profile_roots_from_key("plugin:../evil", &roaming, &local).is_empty());
        assert!(profile_roots_from_key("plugin:Hello", &roaming, &local).is_empty());
        assert!(profile_roots_from_key("other", &roaming, &local).is_empty());
    }

    #[test]
    fn pending_update_only_removes_selected_profiles() {
        let root = temp_root("pending-update");
        let path = root.join(PENDING_FILE);
        write_pending(&path, &["main".into(), "plugin:hello".into()]).unwrap();
        let selected = BTreeSet::from(["main".to_string()]);
        assert!(update_pending(&path, &selected, &[]).unwrap());
        assert_eq!(load_pending(&path), vec!["plugin:hello"]);

        let selected = BTreeSet::from(["plugin:hello".to_string()]);
        assert!(!update_pending(&path, &selected, &[]).unwrap());
        assert!(!path.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pending_roundtrip_drops_invalid_entries() {
        let root = temp_root("pending");
        let path = root.join(PENDING_FILE);
        write_pending(&path, &["main".into(), "plugin:hello".into()]).unwrap();
        assert_eq!(load_pending(&path), vec!["main", "plugin:hello"]);

        fs::write(&path, r#"{"profiles":["main","plugin:../bad","other"]}"#).unwrap();
        assert_eq!(load_pending(&path), vec!["main"]);
        let _ = fs::remove_dir_all(root);
    }
}
