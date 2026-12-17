//! 动态功能入口（Dynamic Features）。
//!
//! 已授权插件可以声明 `dynamicFeatures.entry`：宿主自动启动一个隐藏的后台页，
//! 页面通过 `KitovaDynamicFeatures.register([...])` 注册可搜索、可执行的条目
//! （例如场景切换的各个模式）。条目指向插件自己的静态 `featureId`，执行时复用
//! `toolbox::run` 的授权 / 权限 / 无头动作链路。
//!
//! 存储只存在于宿主内存：后台页每次启动 / 重载都会重新注册；插件停用、撤权、
//! 卸载或后台窗口销毁时清空。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capability::PluginContext;
use crate::core::feature::FeatureKind;
use crate::core::permission::Permission;
use crate::core::plugin::{
    dynamic_window_label, is_authorized, is_dynamic_window_label, valid_plugin_id, PluginMeta,
};
use crate::feature_scope::FeatureScopeRegistry;
use crate::registry::PluginRegistry;

const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'/');
const MAX_DYNAMIC_ENTRIES: usize = 64;
const MAX_NAME_CHARS: usize = 64;
const MAX_DESCRIPTION_CHARS: usize = 256;
const MAX_ICON_CHARS: usize = 64;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DynamicFeature {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// 指向本插件静态 features 中可执行的功能。
    pub feature_id: String,
}

#[derive(Default)]
pub struct DynamicFeatureStore {
    inner: Mutex<HashMap<String, Vec<DynamicFeature>>>,
}

impl DynamicFeatureStore {
    fn lock(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, HashMap<String, Vec<DynamicFeature>>>, String> {
        self.inner
            .lock()
            .map_err(|_| "动态入口状态锁已损坏".to_string())
    }

    pub fn replace(&self, plugin_id: &str, entries: Vec<DynamicFeature>) -> Result<(), String> {
        let mut inner = self.lock()?;
        if entries.is_empty() {
            inner.remove(plugin_id);
        } else {
            inner.insert(plugin_id.to_string(), entries);
        }
        Ok(())
    }

    pub fn clear(&self, plugin_id: &str) {
        if let Ok(mut inner) = self.lock() {
            inner.remove(plugin_id);
        }
    }

    pub fn list(&self, plugin_id: &str) -> Vec<DynamicFeature> {
        self.lock()
            .ok()
            .and_then(|inner| inner.get(plugin_id).cloned())
            .unwrap_or_default()
    }

    pub fn lookup(&self, plugin_id: &str, entry_id: &str) -> Option<DynamicFeature> {
        self.lock()
            .ok()?
            .get(plugin_id)?
            .iter()
            .find(|entry| entry.id == entry_id)
            .cloned()
    }
}

const CACHE_VERSION: u32 = 1;
const CACHE_FILE_NAME: &str = "dynamic-features-cache.json";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct CachedPluginFeatures {
    plugin_version: String,
    entries: Vec<DynamicFeature>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct DynamicFeaturesCache {
    version: u32,
    #[serde(default)]
    plugins: HashMap<String, CachedPluginFeatures>,
}

fn cache_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn cache_file<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join(CACHE_FILE_NAME))
}

fn load_cache_from(path: &Path) -> DynamicFeaturesCache {
    let Ok(text) = std::fs::read_to_string(path) else {
        return DynamicFeaturesCache {
            version: CACHE_VERSION,
            plugins: HashMap::new(),
        };
    };
    serde_json::from_str::<DynamicFeaturesCache>(&text)
        .ok()
        .filter(|cache| cache.version == CACHE_VERSION)
        .unwrap_or_else(|| DynamicFeaturesCache {
            version: CACHE_VERSION,
            plugins: HashMap::new(),
        })
}

fn save_cache_to(path: &Path, cache: &DynamicFeaturesCache) -> Result<(), String> {
    let text = serde_json::to_string(cache).map_err(|e| e.to_string())?;
    crate::store::atomic::write(path, text)
}

fn upsert_cache_entry(
    path: &Path,
    plugin_id: &str,
    plugin_version: &str,
    entries: &[DynamicFeature],
) {
    let _guard = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = load_cache_from(path);
    cache.version = CACHE_VERSION;
    if entries.is_empty() {
        cache.plugins.remove(plugin_id);
    } else {
        cache.plugins.insert(
            plugin_id.to_string(),
            CachedPluginFeatures {
                plugin_version: plugin_version.to_string(),
                entries: entries.to_vec(),
            },
        );
    }
    if let Err(error) = save_cache_to(path, &cache) {
        eprintln!("[Kitova] 写入动态入口缓存失败: {error}");
    }
}

fn remove_cache_entry(path: &Path, plugin_id: &str) {
    let _guard = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = load_cache_from(path);
    if cache.plugins.remove(plugin_id).is_some() {
        if let Err(error) = save_cache_to(path, &cache) {
            eprintln!("[Kitova] 清理动态入口缓存失败: {error}");
        }
    }
}
fn validate_entries(meta: &PluginMeta, entries: &[DynamicFeature]) -> Result<(), String> {
    if entries.len() > MAX_DYNAMIC_ENTRIES {
        return Err(format!("动态入口最多 {MAX_DYNAMIC_ENTRIES} 条"));
    }
    let mut seen = HashSet::new();
    for entry in entries {
        if !valid_plugin_id(&entry.id) {
            return Err(format!("非法动态入口 ID '{}'", entry.id));
        }
        if !seen.insert(entry.id.as_str()) {
            return Err(format!("动态入口 ID 重复 '{}'", entry.id));
        }
        if entry.name.trim().is_empty() || entry.name.chars().count() > MAX_NAME_CHARS {
            return Err(format!("动态入口 '{}' 缺少名称或名称过长", entry.id));
        }
        if entry.description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(format!("动态入口 '{}' 描述过长", entry.id));
        }
        if let Some(icon) = &entry.icon {
            if icon.chars().count() > MAX_ICON_CHARS {
                return Err(format!("动态入口 '{}' 图标过长", entry.id));
            }
        }
        let target = meta
            .features
            .iter()
            .find(|feature| feature.id == entry.feature_id)
            .ok_or_else(|| {
                format!(
                    "动态入口 '{}' 指向不存在的功能 '{}'",
                    entry.id, entry.feature_id
                )
            })?;
        if target.kind == FeatureKind::Widget {
            return Err(format!(
                "动态入口 '{}' 不能指向 widget 功能 '{}'",
                entry.id, entry.feature_id
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn dynamic_features_register(
    app: AppHandle,
    window: WebviewWindow,
    entries: Vec<DynamicFeature>,
) -> Result<usize, String> {
    let context = PluginContext::from_window(&app, &window)?;
    context.require(Permission::DynamicFeaturesRegister)?;
    let plugin_id = context.id.clone();
    let visible_label = format!("plugin-{plugin_id}");
    if window.label() != visible_label && !is_dynamic_window_label(window.label()) {
        return Err("该命令只能由插件窗口或动态入口后台页调用".to_string());
    }
    let meta = context.meta()?;
    validate_entries(&meta, &entries)?;
    let count = entries.len();
    app.state::<DynamicFeatureStore>()
        .replace(&plugin_id, entries.clone())?;
    if let Some(path) = cache_file(&app) {
        upsert_cache_entry(&path, &plugin_id, &meta.version, &entries);
    }
    let disabled = crate::store::toolbox::load(&app).total_disabled();
    crate::bus::toolbox_changed(&app, disabled);
    // 动态后台页的职责只是把条目交给宿主：注册完成后关闭隐藏 WebView2，
    // 避免常驻数百 MB 内存；条目保留在宿主内存中，执行时再按需启动无头动作。
    if is_dynamic_window_label(window.label()) {
        let app_close = app.clone();
        let label = window.label().to_string();
        let _ = std::thread::Builder::new()
            .name("dynamic-features-close".to_string())
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(250));
                if let Some(win) = app_close.get_webview_window(&label) {
                    let _ = win.close();
                }
            });
    }
    Ok(count)
}

fn background_entry_url(plugin_id: &str, entry: &str) -> Result<tauri::Url, String> {
    let url = format!(
        "plugin://localhost/{plugin_id}/{}",
        utf8_percent_encode(entry, PATH_SEGMENT)
    );
    tauri::Url::parse(&url).map_err(|error| error.to_string())
}

fn background_window_label(plugin_id: &str) -> String {
    dynamic_window_label(plugin_id)
}

fn can_run_background<R: Runtime>(app: &AppHandle<R>, meta: &PluginMeta) -> Result<(), String> {
    if meta.is_draft() {
        return Err(format!("插件 '{}' 当前不可用", meta.id));
    }
    let config = meta
        .dynamic_features
        .as_ref()
        .ok_or_else(|| format!("插件 '{}' 未声明 dynamicFeatures", meta.id))?;
    config.validate()?;
    if !meta
        .permissions
        .iter()
        .any(|permission| permission == Permission::DynamicFeaturesRegister.as_str())
    {
        return Err(format!(
            "插件 '{}' 未声明 dynamic-features:register 权限",
            meta.id
        ));
    }
    if !is_authorized(meta) {
        return Err(format!("插件 '{}' 未授权或权限已变更", meta.id));
    }
    if crate::store::plugin_state::is_disabled(app, &meta.id) {
        return Err(format!("插件 '{}' 已停用", meta.id));
    }
    Ok(())
}

fn ensure_window<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) -> Result<(), String> {
    let meta = app
        .state::<PluginRegistry>()
        .get(plugin_id)
        .ok_or_else(|| format!("未找到插件 '{plugin_id}'"))?;
    can_run_background(app, &meta)?;
    let config = meta
        .dynamic_features
        .as_ref()
        .ok_or_else(|| format!("插件 '{plugin_id}' 未声明 dynamicFeatures"))?;
    let label = background_window_label(plugin_id);
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }

    let target = background_entry_url(plugin_id, &config.entry)?;
    let data_dir = crate::webview_profile::plugin_profile_dir(app, plugin_id)?;
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target))
        .title(format!("{} 动态入口", meta.name))
        .inner_size(480.0, 360.0)
        .visible(false)
        .skip_taskbar(true)
        .decorations(false)
        .resizable(false)
        .focused(false)
        .data_directory(data_dir)
        .build()
        .map_err(|error| format!("创建动态入口后台页失败: {error}"))?;

    let destroy_app = app.clone();
    let destroy_label = label.clone();
    let destroy_id = plugin_id.to_string();
    let visible_label = format!("plugin-{plugin_id}");
    let sub_prefix = format!("plugin-{plugin_id}:");
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            use tauri::Manager as _;
            // 条目由 clear_plugin / 插件状态变化清理；后台页正常注册后关闭时保留。
            destroy_app
                .state::<FeatureScopeRegistry>()
                .clear(&destroy_label);
            let has_other_window = destroy_app.webview_windows().keys().any(|lbl| {
                lbl != &destroy_label && (lbl == &visible_label || lbl.starts_with(&sub_prefix))
            });
            if !has_other_window {
                destroy_app
                    .state::<crate::native::NativeManager>()
                    .kill_plugin(&destroy_id);
            }
        }
    });

    // 建窗期间插件可能刚好被停用 / 撤权 / 卸载。
    let still_valid = app
        .state::<PluginRegistry>()
        .get(plugin_id)
        .map(|meta| can_run_background(app, &meta).is_ok())
        .unwrap_or(false);
    if !still_valid {
        app.state::<DynamicFeatureStore>().clear(plugin_id);
        let _ = win.close();
    }
    Ok(())
}

/// 在后台线程确保指定插件的动态入口页已启动（可在主线程命令里调用）。
pub fn spawn_ensure_window<R: Runtime>(app: AppHandle<R>, plugin_id: String) {
    let spawn = std::thread::Builder::new()
        .name("dynamic-features-ensure".to_string())
        .spawn(move || {
            if let Err(error) = ensure_window(&app, &plugin_id) {
                eprintln!("[Kitova] 启动动态入口后台页失败（{plugin_id}）: {error}");
            }
        });
    if let Err(error) = spawn {
        eprintln!("[Kitova] 动态入口后台线程创建失败: {error}");
    }
}

/// 应用启动时确保所有符合条件的插件后台页已启动（优先命中磁盘缓存，避免每次冷起隐藏 WebView2）。
pub fn start_background_features<R: Runtime>(app: AppHandle<R>) {
    let cache = cache_file(&app)
        .map(|path| load_cache_from(&path))
        .unwrap_or_default();
    let metas: Vec<PluginMeta> = app
        .state::<PluginRegistry>()
        .list()
        .into_iter()
        .filter(|meta| meta.dynamic_features.is_some())
        .collect();
    let mut missing_ids = Vec::new();
    for meta in metas {
        if can_run_background(&app, &meta).is_err() {
            continue;
        }
        if let Some(cached) = cache.plugins.get(&meta.id) {
            if cached.plugin_version == meta.version
                && validate_entries(&meta, &cached.entries).is_ok()
            {
                let _ = app
                    .state::<DynamicFeatureStore>()
                    .replace(&meta.id, cached.entries.clone());
                continue;
            }
        }
        missing_ids.push(meta.id);
    }
    if missing_ids.is_empty() {
        return;
    }
    let spawn = std::thread::Builder::new()
        .name("dynamic-features-bootstrap".to_string())
        .spawn(move || {
            for id in missing_ids {
                if let Err(error) = ensure_window(&app, &id) {
                    eprintln!("[Kitova] 启动动态入口后台页失败（{id}）: {error}");
                }
            }
        });
    if let Err(error) = spawn {
        eprintln!("[Kitova] 动态入口引导线程创建失败: {error}");
    }
}

/// 关闭动态入口后台页并清空条目（停用 / 撤权 / 卸载 / 替换插件时调用）。
pub fn clear_plugin<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) {
    app.state::<DynamicFeatureStore>().clear(plugin_id);
    if let Some(path) = cache_file(app) {
        remove_cache_entry(&path, plugin_id);
    }
    let label = background_window_label(plugin_id);
    app.state::<FeatureScopeRegistry>().clear(&label);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

/// 插件目录更新后重载动态入口后台页，让它重新读取资源并重新注册。
pub fn reload_plugin<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) {
    let label = background_window_label(plugin_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.reload();
    } else {
        spawn_ensure_window(app.clone(), plugin_id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::feature::{Feature, FeatureKind};
    use crate::core::plugin::PluginMeta;
    use std::path::PathBuf;

    fn feature(id: &str, kind: FeatureKind, headless: bool) -> Feature {
        Feature {
            id: id.into(),
            kind,
            name: "功能".into(),
            icon: None,
            description: String::new(),
            entry: if kind == FeatureKind::Action && !headless {
                None
            } else {
                Some("action.html".into())
            },
            headless,
            permissions: Vec::new(),
            quick_input: Vec::new(),
            size: None,
            host: false,
        }
    }

    fn plugin() -> PluginMeta {
        PluginMeta {
            id: "demo".into(),
            name: "Demo".into(),
            version: "1.0.0".into(),
            description: String::new(),
            api_version: 1,
            min_host_version: None,
            entry: "index.html".into(),
            launcher_provider: None,
            dynamic_features: None,
            hotkey: None,
            dir: PathBuf::new(),
            permissions: vec!["dynamic-features:register".into()],
            granted: vec!["dynamic-features:register".into()],
            native: None,
            window: None,
            features: vec![
                feature("run", FeatureKind::Action, true),
                feature("window", FeatureKind::Module, false),
            ],
            dev: false,
            system: false,
            disabled_features: Vec::new(),
            load_error: None,
        }
    }

    #[test]
    fn store_replaces_and_clears_entries() {
        let store = DynamicFeatureStore::default();
        let entries = vec![DynamicFeature {
            id: "work".into(),
            name: "工作模式".into(),
            description: String::new(),
            icon: None,
            feature_id: "run".into(),
        }];
        store.replace("demo", entries.clone()).unwrap();
        assert_eq!(store.list("demo"), entries);
        assert_eq!(store.lookup("demo", "work").unwrap().name, "工作模式");
        store.replace("demo", Vec::new()).unwrap();
        assert!(store.list("demo").is_empty());
    }

    #[test]
    fn validation_rejects_bad_targets_and_duplicates() {
        let meta = plugin();
        let good = DynamicFeature {
            id: "work".into(),
            name: "工作模式".into(),
            description: String::new(),
            icon: None,
            feature_id: "run".into(),
        };
        assert!(validate_entries(&meta, std::slice::from_ref(&good)).is_ok());

        let mut duplicate = good.clone();
        assert!(validate_entries(&meta, &[good.clone(), duplicate.clone()]).is_err());

        duplicate.id = "other".into();
        duplicate.feature_id = "missing".into();
        assert!(validate_entries(&meta, &[duplicate]).is_err());

        let mut bad_id = good;
        bad_id.id = "Bad ID".into();
        assert!(validate_entries(&meta, &[bad_id]).is_err());
    }

    #[test]
    fn disk_cache_roundtrip_and_removal() {
        let tmp = std::env::temp_dir().join("kitova-test-dynamic-cache");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join(CACHE_FILE_NAME);
        let entries = vec![DynamicFeature {
            id: "work".into(),
            name: "工作模式".into(),
            description: String::new(),
            icon: None,
            feature_id: "run".into(),
        }];

        upsert_cache_entry(&path, "demo", "1.0.0", &entries);
        let loaded = load_cache_from(&path);
        assert_eq!(loaded.plugins.get("demo").unwrap().plugin_version, "1.0.0");
        assert_eq!(loaded.plugins.get("demo").unwrap().entries, entries);

        remove_cache_entry(&path, "demo");
        let after_remove = load_cache_from(&path);
        assert!(!after_remove.plugins.contains_key("demo"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
