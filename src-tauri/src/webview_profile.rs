//! WebView2 插件配置目录的定位与旧路径迁移。
//!
//! 历史版本把每个插件的 WebView2 profile 放在：
//! `%APPDATA%\app.kitova.desktop\plugin-webview-data\<plugin-id>`
//!
//! 这些 profile 里主要是 Chromium 缓存、GPU/Shader 缓存和浏览器状态，不应进入
//! Roaming。新位置改为：
//! `%LOCALAPPDATA%\app.kitova.desktop\plugin-webview-data\<plugin-id>`
//!
//! 迁移必须保留 localStorage / IndexedDB 等浏览器状态，因此不能删旧目录后重建。
//! 这里采用「目标不存在时原子 rename；目标已存在时递归合并」的方式，并在失败时
//! 继续使用旧目录，保证插件不会因为迁移失败而丢掉已有状态。

use std::fs;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, Runtime};

use crate::core::plugin::valid_plugin_id;

pub const APP_IDENTIFIER: &str = "app.kitova.desktop";
pub const PLUGIN_WEBVIEW_DIR: &str = "plugin-webview-data";
pub const WEBVIEW_DIR: &str = "EBWebView";
pub const MAIN_PROFILE_KEY: &str = "main";
pub const PLUGIN_PROFILE_KEY_PREFIX: &str = "plugin:";

#[derive(Debug, Default, Clone)]
pub struct MigrationReport {
    pub moved_profiles: usize,
    pub moved_bytes: u64,
    pub failed_profiles: Vec<String>,
}

/// 宿主主 WebView2 使用的 profile 根目录（始终位于 Local）。
pub fn main_profile_webview_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join(WEBVIEW_DIR))
}

/// 当前插件 WebView2 profile 的 Local 根目录。
pub fn local_plugin_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join(PLUGIN_WEBVIEW_DIR))
}

/// 旧版插件 WebView2 profile 的 Roaming 根目录。
pub fn legacy_plugin_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join(PLUGIN_WEBVIEW_DIR))
}

/// 返回插件实际使用的 profile 目录。
///
/// - 迁移成功：返回 Local 路径
/// - 迁移失败但旧目录仍在：回退 Roaming，避免状态丢失
/// - 两边都不存在：返回 Local，让 WebView2 在新位置初始化
pub fn plugin_profile_dir<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
) -> Result<PathBuf, String> {
    if !valid_plugin_id(plugin_id) {
        return Err(format!("非法插件 ID '{plugin_id}'"));
    }
    let local = local_plugin_root(app)?.join(plugin_id);
    let legacy = legacy_plugin_root(app)?.join(plugin_id);
    if let Err(e) = migrate_profile_dir(&legacy, &local) {
        eprintln!("[Kitova] 插件 '{plugin_id}' WebView2 目录迁移失败，继续使用旧目录: {e}");
    }
    if legacy.exists() {
        Ok(legacy)
    } else {
        Ok(local)
    }
}

/// 列出某个插件在 Local / 旧 Roaming 下实际存在的 profile 目录。
pub fn plugin_profile_roots<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
) -> Result<Vec<PathBuf>, String> {
    if !valid_plugin_id(plugin_id) {
        return Err(format!("非法插件 ID '{plugin_id}'"));
    }
    let local = local_plugin_root(app)?.join(plugin_id);
    let legacy = legacy_plugin_root(app)?.join(plugin_id);
    Ok([local, legacy]
        .into_iter()
        .filter(|path| path.is_dir())
        .collect())
}

/// 按 `main` / `plugin:<id>` 稳定 key 展开缓存清理需要扫描的 WebView2 目录。
///
/// 迁移尚未完成时，同一个插件可能同时存在 Local 与旧 Roaming 副本；
/// 这里两个路径都返回，保证占用统计和补清理不会漏掉旧数据。
pub fn profile_roots_from_key(
    key: &str,
    roaming_app_root: &Path,
    local_app_root: &Path,
) -> Vec<PathBuf> {
    if key == MAIN_PROFILE_KEY {
        return vec![local_app_root.join(WEBVIEW_DIR)];
    }
    let Some(plugin_id) = key.strip_prefix(PLUGIN_PROFILE_KEY_PREFIX) else {
        return Vec::new();
    };
    if !valid_plugin_id(plugin_id) {
        return Vec::new();
    }
    vec![
        local_app_root
            .join(PLUGIN_WEBVIEW_DIR)
            .join(plugin_id)
            .join(WEBVIEW_DIR),
        roaming_app_root
            .join(PLUGIN_WEBVIEW_DIR)
            .join(plugin_id)
            .join(WEBVIEW_DIR),
    ]
}

/// 启动早期迁移全部旧 profile。必须在创建任何插件窗口前调用。
pub fn migrate_legacy_profiles_before_start() {
    let Some((roaming_root, local_root)) = env_app_roots() else {
        return;
    };
    match migrate_all_profiles(
        &roaming_root.join(PLUGIN_WEBVIEW_DIR),
        &local_root.join(PLUGIN_WEBVIEW_DIR),
    ) {
        Ok(report) if report.moved_profiles > 0 || !report.failed_profiles.is_empty() => {
            eprintln!(
                "[Kitova] WebView2 旧目录迁移：{} 个 profile，{:.1} MB，失败 {} 个",
                report.moved_profiles,
                report.moved_bytes as f64 / 1024.0 / 1024.0,
                report.failed_profiles.len()
            );
        }
        Ok(_) => {}
        Err(e) => eprintln!("[Kitova] WebView2 旧目录迁移失败: {e}"),
    }
}

/// 同步迁移全部旧 profile，返回汇总。供启动和测试复用。
pub fn migrate_all_profiles(
    source_root: &Path,
    target_root: &Path,
) -> Result<MigrationReport, String> {
    let mut report = MigrationReport::default();
    let Ok(entries) = fs::read_dir(source_root) else {
        return Ok(report);
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let plugin_id = entry.file_name().to_string_lossy().to_string();
        if !valid_plugin_id(&plugin_id) {
            continue;
        }
        let source = entry.path();
        let target = target_root.join(&plugin_id);
        let bytes = tree_size(&source);
        match migrate_profile_dir(&source, &target) {
            Ok(()) => {
                report.moved_profiles += 1;
                report.moved_bytes = report.moved_bytes.saturating_add(bytes);
            }
            Err(e) => {
                eprintln!(
                    "[Kitova] 迁移插件 WebView2 目录失败 {}: {e}",
                    source.display()
                );
                report.failed_profiles.push(plugin_id);
            }
        }
    }

    // 旧根目录只有在完全空的时候才移除；失败项和未知文件会保留下来供下次重试。
    let _ = fs::remove_dir(source_root);
    Ok(report)
}

fn migrate_profile_dir(source: &Path, target: &Path) -> Result<(), String> {
    if fs::symlink_metadata(target).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!("拒绝写入符号链接目标 {}", target.display()));
    }
    if !source.exists() {
        return Ok(());
    }
    if !source.is_dir() {
        return Err("旧配置路径不是目录".to_string());
    }
    if !target.exists() {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目标父目录失败 {}: {e}", parent.display()))?;
        }
        match fs::rename(source, target) {
            Ok(()) => return Ok(()),
            Err(rename_error) => {
                eprintln!(
                    "[Kitova] WebView2 profile rename 失败，改用逐项合并 {} -> {}: {rename_error}",
                    source.display(),
                    target.display()
                );
            }
        }
    }

    merge_tree(source, target)
}

fn merge_tree(source: &Path, target: &Path) -> Result<(), String> {
    let source_meta = fs::symlink_metadata(source)
        .map_err(|e| format!("读取旧目录失败 {}: {e}", source.display()))?;
    if source_meta.file_type().is_symlink() || !source_meta.is_dir() {
        return Err(format!("拒绝合并非普通目录 {}", source.display()));
    }
    if fs::symlink_metadata(target).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!("拒绝合并到符号链接 {}", target.display()));
    }

    fs::create_dir_all(target)
        .map_err(|e| format!("创建目标目录失败 {}: {e}", target.display()))?;
    let entries =
        fs::read_dir(source).map_err(|e| format!("读取旧目录失败 {}: {e}", source.display()))?;

    let mut errors = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                errors.push(e.to_string());
                continue;
            }
        };
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(e) => {
                errors.push(format!("{}: {e}", source_path.display()));
                continue;
            }
        };

        if file_type.is_symlink() {
            errors.push(format!("跳过符号链接 {}", source_path.display()));
            continue;
        }
        if file_type.is_dir() {
            if fs::symlink_metadata(&target_path).is_ok_and(|meta| meta.file_type().is_symlink()) {
                errors.push(format!("目标同名路径是符号链接 {}", target_path.display()));
                continue;
            }
            if target_path.exists() && !target_path.is_dir() {
                errors.push(format!("目标同名路径不是目录 {}", target_path.display()));
                continue;
            }
            if let Err(e) = merge_tree(&source_path, &target_path) {
                errors.push(e);
                continue;
            }
        } else if file_type.is_file() {
            if fs::symlink_metadata(&target_path).is_ok_and(|meta| meta.file_type().is_symlink()) {
                errors.push(format!("目标同名路径是符号链接 {}", target_path.display()));
                continue;
            }
            if target_path.exists() {
                // 目标目录来自先前一次迁移，保留目标文件，移除旧副本。
                if let Err(e) = fs::remove_file(&source_path) {
                    errors.push(format!("移除旧文件失败 {}: {e}", source_path.display()));
                }
                continue;
            }
            if let Some(parent) = target_path.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    errors.push(format!("创建目标父目录失败 {}: {e}", parent.display()));
                    continue;
                }
            }
            if let Err(e) = move_file(&source_path, &target_path) {
                errors.push(e);
            }
        } else {
            errors.push(format!("跳过不支持的文件类型 {}", source_path.display()));
        }
    }

    if errors.is_empty() {
        fs::remove_dir(source)
            .map_err(|e| format!("删除已迁移旧目录失败 {}: {e}", source.display()))
    } else {
        Err(errors.join("; "))
    }
}

fn move_file(source: &Path, target: &Path) -> Result<(), String> {
    match fs::rename(source, target) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(source, target).map_err(|e| {
                format!(
                    "复制文件失败 {} -> {}: {e}",
                    source.display(),
                    target.display()
                )
            })?;
            fs::remove_file(source).map_err(|e| format!("删除旧文件失败 {}: {e}", source.display()))
        }
    }
}

fn tree_size(root: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            total = total.saturating_add(tree_size(&entry.path()));
        } else if file_type.is_file() {
            if let Ok(metadata) = entry.metadata() {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    total
}

pub fn env_app_roots() -> Option<(PathBuf, PathBuf)> {
    let roaming = std::env::var_os("APPDATA")?;
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some((
        PathBuf::from(roaming).join(APP_IDENTIFIER),
        PathBuf::from(local).join(APP_IDENTIFIER),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "kitova-webview-profile-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn app_identifier_matches_tauri_config() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], APP_IDENTIFIER);
    }

    #[test]
    fn migrates_profile_when_target_does_not_exist() {
        let root = temp_root("move");
        let source = root
            .join("roaming")
            .join("plugin-webview-data")
            .join("hello");
        let target = root.join("local").join("plugin-webview-data").join("hello");
        fs::create_dir_all(source.join("EBWebView").join("Default")).unwrap();
        fs::write(
            source.join("EBWebView").join("Default").join("state.json"),
            b"keep",
        )
        .unwrap();

        migrate_profile_dir(&source, &target).unwrap();
        assert!(!source.exists());
        assert_eq!(
            fs::read(target.join("EBWebView").join("Default").join("state.json")).unwrap(),
            b"keep"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn merges_without_overwriting_existing_target_files() {
        let root = temp_root("merge");
        let source = root.join("source");
        let target = root.join("target");
        fs::create_dir_all(source.join("Default").join("Local Storage")).unwrap();
        fs::create_dir_all(target.join("Default").join("Local Storage")).unwrap();
        fs::write(
            source.join("Default").join("Local Storage").join("same"),
            b"source",
        )
        .unwrap();
        fs::write(
            source
                .join("Default")
                .join("Local Storage")
                .join("only-source"),
            b"source-only",
        )
        .unwrap();
        fs::write(
            target.join("Default").join("Local Storage").join("same"),
            b"target",
        )
        .unwrap();

        migrate_profile_dir(&source, &target).unwrap();
        assert!(!source.exists());
        assert_eq!(
            fs::read(target.join("Default").join("Local Storage").join("same")).unwrap(),
            b"target"
        );
        assert_eq!(
            fs::read(
                target
                    .join("Default")
                    .join("Local Storage")
                    .join("only-source")
            )
            .unwrap(),
            b"source-only"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn migrates_all_valid_profiles_and_keeps_unknown_entries() {
        let root = temp_root("all");
        let source = root.join("source");
        let target = root.join("target");
        fs::create_dir_all(source.join("hello")).unwrap();
        fs::write(source.join("hello").join("state"), b"ok").unwrap();
        fs::write(source.join("notes.txt"), b"unknown").unwrap();

        let report = migrate_all_profiles(&source, &target).unwrap();
        assert_eq!(report.moved_profiles, 1);
        assert!(target.join("hello").join("state").exists());
        assert!(!source.join("hello").exists());
        assert!(source.join("notes.txt").exists());
        let _ = fs::remove_dir_all(root);
    }
}
