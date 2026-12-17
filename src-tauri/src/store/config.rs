//! 宿主配置（`config.json`）：市场源与面板热键。
//!
//! 从 `market.rs` 迁出 —— 它是**全局宿主配置**，与「插件市场」没有关系；
//! 放在 market 里导致热键服务为了读配置而依赖市场模块，形成模块环。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime};

/// 一个市场源。位置可以是本地 `index.json` 路径，也可以是 HTTPS URL。
///
/// `id` 由位置稳定派生；前端的排序代表同名插件的优先级，越靠前优先级越高。
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarketSourceConfig {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub location: String,
    #[serde(default = "default_market_source_enabled")]
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HostConfig {
    /// 旧版单源字段。保留用于迁移和旧版本互操作；新配置使用 `market_sources`。
    #[serde(default)]
    pub market_source: String,
    /// 有序市场源列表；顺序即同名插件条目的优先级。
    #[serde(default)]
    pub market_sources: Vec<MarketSourceConfig>,
    /// 主窗口显隐热键
    #[serde(default = "default_main_toggle")]
    pub main_toggle_hotkey: String,
    /// 输入面板热键
    #[serde(default = "default_quick_toggle")]
    pub quick_toggle_hotkey: String,
    /// 每个内置功能的快捷键：键是 `FeatureRef::as_key()`（`plugin:<插件>:<功能>`），
    /// 值是小写热键串。
    ///
    /// 用一张表而不是给功能加字段：功能目录由插件声明、随时可增删，表里只留用户
    /// **真的设过**的那几条；功能被删掉后这里会留一条孤儿键，注册时忽略即可，
    /// 不影响整份配置的可读性。
    #[serde(default = "default_feature_hotkeys")]
    pub feature_hotkeys: BTreeMap<String, String>,
    /// 默认功能热键的迁移版本。老配置里没有这个字段时，给新增的系统工具补默认键；
    /// 迁移只插入缺失项，绝不覆盖用户自己改过的组合键。
    #[serde(default)]
    pub feature_hotkey_defaults_version: u32,
    /// 剪贴板历史的来源进程黑名单：这些进程复制的内容一律不入库。
    ///
    /// 存的是**进程名**（`keepass.exe` / `keepass` 都行，大小写不敏感），
    /// 匹配在平台层做（`platform::clipboard::is_blacklisted`）。空表 = 不过滤，
    /// 老配置文件没有这个键也读得出来。
    #[serde(default)]
    pub clipboard_blacklist: Vec<String>,
}

fn default_main_toggle() -> String {
    "ctrl+alt+shift+space".into()
}

fn default_quick_toggle() -> String {
    "alt+space".into()
}

fn default_market_source_enabled() -> bool {
    true
}

/// 市场源数量上限，防止配置文件被恶意/误操作撑爆请求量。
const MAX_MARKET_SOURCES: usize = 16;

fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn sanitize_market_sources(input: Vec<MarketSourceConfig>) -> Vec<MarketSourceConfig> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for mut source in input {
        let location = source.location.trim().to_string();
        if location.is_empty() {
            continue;
        }
        let key = market_source_key(&location);
        if !seen.insert(key) {
            continue;
        }
        source.location = location.clone();
        source.id = market_source_id(&location);
        source.name = if source.name.trim().is_empty() {
            infer_market_source_name(&location)
        } else {
            source.name.trim().to_string()
        };
        out.push(source);
        if out.len() == MAX_MARKET_SOURCES {
            break;
        }
    }
    out
}

fn market_source_key(location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        location.to_string()
    } else {
        location
            .strip_prefix("file://")
            .unwrap_or(location)
            .replace('\\', "/")
            .to_ascii_lowercase()
    }
}

fn market_source_id(location: &str) -> String {
    let digest = Sha256::digest(location.as_bytes());
    format!("source-{:x}", digest)[..19].to_string()
}

fn infer_market_source_name(location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        let without_scheme = location
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(location);
        return without_scheme
            .split('/')
            .next()
            .filter(|host| !host.is_empty())
            .unwrap_or("网络市场")
            .to_string();
    }
    let path = Path::new(location.strip_prefix("file://").unwrap_or(location));
    path.parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("本地市场")
        .to_string()
}

fn legacy_market_source(value: String) -> Option<MarketSourceConfig> {
    let location = value.trim().to_string();
    if location.is_empty() {
        return None;
    }
    Some(MarketSourceConfig {
        id: String::new(),
        name: String::new(),
        location,
        enabled: true,
    })
}

/// 新配置的默认功能热键。速记的「挥手即来 / 挥手即去」如果还要先去设置页
/// 配一次，就失去了即时性；计时器与脚本运行也各给一个常用入口。
///
/// 字段一旦被写进 config.json（哪怕是空表），后续读取就不会再套这份默认值，
/// 所以用户清空快捷键后不会在重启时被悄悄恢复。
fn default_feature_hotkeys() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "plugin:system:quick-note".to_string(),
            "ctrl+alt+n".to_string(),
        ),
        ("plugin:system:timer".to_string(), "ctrl+alt+t".to_string()),
        (
            "plugin:system:script-runner".to_string(),
            "ctrl+alt+r".to_string(),
        ),
    ])
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            market_source: String::new(),
            market_sources: Vec::new(),
            main_toggle_hotkey: default_main_toggle(),
            quick_toggle_hotkey: default_quick_toggle(),
            feature_hotkeys: default_feature_hotkeys(),
            feature_hotkey_defaults_version: 1,
            clipboard_blacklist: Vec::new(),
        }
    }
}

fn migrate_config(mut cfg: HostConfig) -> HostConfig {
    if cfg.feature_hotkey_defaults_version < 1 {
        for (key, hotkey) in default_feature_hotkeys() {
            cfg.feature_hotkeys.entry(key).or_insert(hotkey);
        }
        cfg.feature_hotkey_defaults_version = 1;
    }
    if cfg.market_sources.is_empty() {
        if let Some(source) = legacy_market_source(cfg.market_source.clone()) {
            cfg.market_sources = vec![source];
        }
    }
    cfg.market_sources = sanitize_market_sources(cfg.market_sources);
    cfg
}

pub fn config_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("config.json"))
}

type ConfigFileStamp = (u64, u128);
type ConfigCacheMap = std::collections::HashMap<PathBuf, (Option<ConfigFileStamp>, HostConfig)>;

fn config_cache() -> &'static std::sync::RwLock<ConfigCacheMap> {
    static CACHE: OnceLock<std::sync::RwLock<ConfigCacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()))
}

fn config_file_stamp(path: &Path) -> Option<ConfigFileStamp> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((meta.len(), modified))
}

/// 读取宿主配置；文件缺失或损坏都回落到默认值（带文件 stamp 内存缓存）
pub fn load_config<R: Runtime>(app: &AppHandle<R>) -> HostConfig {
    let path = match config_file(app) {
        Ok(p) => p,
        Err(_) => return HostConfig::default(),
    };
    let stamp = config_file_stamp(&path);
    if let Some((cached_stamp, cached_cfg)) = config_cache()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(&path)
    {
        if *cached_stamp == stamp {
            return cached_cfg.clone();
        }
    }
    let cfg = match fs::read_to_string(&path) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => HostConfig::default(),
    };
    let migrated = migrate_config(cfg);
    config_cache()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path, (stamp, migrated.clone()));
    migrated
}

/// 读取宿主配置。
///
/// 直接返回 `HostConfig` 而不是 `Result`：`load_config` 对缺失与损坏一律回落默认值，
/// 这个命令**不可能失败**，套一层 `Result` 只会让前端多一次无意义的错误分支。
#[tauri::command]
pub fn get_config(app: AppHandle) -> HostConfig {
    load_config(&app)
}

/// set_config 的部分更新补丁：**只改出现过的字段**。
///
/// 原先 set_config 直接收整份 HostConfig，而前端把它当部分更新用 —— 两处都
/// 成功返回、无任何报错，只是静默清空对方的配置：
/// - 设置页保存热键时只传两个热键 → market_source 落成空字符串
/// - 市场页记住市场源时只传 marketSource → 两个热键落成 serde 默认值
///   （是默认值，不是用户当前的设置）
///
/// 改成 Option 字段后，缺省 = 保持原值，这才是「部分更新」应有的语义。
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostConfigPatch {
    /// 旧版单源补丁；新代码应使用 `market_sources`。
    pub market_source: Option<String>,
    pub market_sources: Option<Vec<MarketSourceConfig>>,
    pub main_toggle_hotkey: Option<String>,
    pub quick_toggle_hotkey: Option<String>,
    pub clipboard_blacklist: Option<Vec<String>>,
}

/// 清洗剪贴板黑名单：逐项 `trim`、丢掉空串、大小写不敏感去重。
///
/// 保留**先出现**那一项的原始写法（用户输入的 `KeePass` 不会被悄悄改写），
/// 但重复项按进程名实际的比较方式（大小写不敏感）折叠成一条。
///
/// 为什么非要清洗：这份配置是用户可以拿编辑器直接改的 `config.json`，
/// 而空白项在平台层虽被忽略，却会让用户以为「明明配了却不生效」。
/// 纯函数 —— 保存时（[`apply_patch`]）与起监听前（`service::clipboard::sync`）
/// 各过一遍，两道互不依赖。
pub fn sanitize_blacklist(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        let item = item.trim().to_string();
        if item.is_empty() {
            continue;
        }
        if out.iter().any(|kept| kept.eq_ignore_ascii_case(&item)) {
            continue;
        }
        out.push(item);
    }
    out
}

/// 把补丁合并进现有配置；只校验**真的被改到**的字段。
///
/// 纯函数，便于直接单测（这条逻辑正是 P0 缺陷的所在）。
fn apply_patch(mut current: HostConfig, patch: HostConfigPatch) -> Result<HostConfig, String> {
    if let Some(v) = patch.main_toggle_hotkey {
        let v = v.trim().to_string();
        if v.is_empty() {
            return Err("主窗口热键不能为空".into());
        }
        current.main_toggle_hotkey = v;
    }
    if let Some(v) = patch.quick_toggle_hotkey {
        let v = v.trim().to_string();
        if v.is_empty() {
            return Err("输入面板热键不能为空".into());
        }
        current.quick_toggle_hotkey = v;
    }
    // 新字段优先：一旦传入市场源列表，就清掉旧版单源字段，避免两份配置分叉。
    if let Some(v) = patch.market_sources {
        current.market_sources = sanitize_market_sources(v);
        current.market_source.clear();
    } else if let Some(v) = patch.market_source {
        let location = v.trim().to_string();
        current.market_source = location.clone();
        current.market_sources = legacy_market_source(location)
            .map(|source| sanitize_market_sources(vec![source]))
            .unwrap_or_default();
    }
    // 黑名单同样允许清空：空表 = 不按来源进程过滤。
    if let Some(v) = patch.clipboard_blacklist {
        current.clipboard_blacklist = sanitize_blacklist(v);
    }
    Ok(current)
}

/// 把整份配置原子落盘。
///
/// 用原子写：这份文件被截断会回落默认值，用户的热键与市场源静默丢失。
pub fn save_config<R: Runtime>(app: &AppHandle<R>, cfg: &HostConfig) -> Result<(), String> {
    let _guard = write_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    save_config_unlocked(app, cfg)
}

fn save_config_unlocked<R: Runtime>(app: &AppHandle<R>, cfg: &HostConfig) -> Result<(), String> {
    let path = config_file(app)?;
    let s = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    super::atomic::write(&path, s)?;
    let stamp = config_file_stamp(&path);
    config_cache()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path, (stamp, cfg.clone()));
    Ok(())
}

/// 写入宿主配置（**部分更新**：只改传入的字段），返回合并后的完整配置。
#[tauri::command]
pub fn set_config(app: AppHandle, config: HostConfigPatch) -> Result<HostConfig, String> {
    let _guard = write_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let merged = apply_patch(load_config(&app), config)?;
    save_config_unlocked(&app, &merged)?;
    Ok(merged)
}

/// 写入 / 清除一条功能快捷键（纯函数：便于单测，也让「清空」只有一种语义）。
///
/// - `Some(非空)`：小写化后写入（大小写不敏感，避免 `Ctrl+Alt+P` 与 `ctrl+alt+p`
///   在冲突检测里各算一条）
/// - `Some(空串)` 或 `None`：删掉这条 —— 前端「清除」按钮传的就是空串
fn with_feature_hotkey(mut cfg: HostConfig, key: &str, hotkey: Option<&str>) -> HostConfig {
    match hotkey.map(str::trim) {
        Some(v) if !v.is_empty() => {
            cfg.feature_hotkeys
                .insert(key.to_string(), v.to_lowercase());
        }
        _ => {
            cfg.feature_hotkeys.remove(key);
        }
    }
    cfg
}

/// 给某个功能写 / 清快捷键并落盘，返回合并后的完整配置。
///
/// 冲突与格式校验在 `service::hotkey`（那里才知道别的热键都被谁占着）；
/// 本函数只负责持久化，保持 store 是叶子模块。
pub fn upsert_feature_hotkey<R: Runtime>(
    app: &AppHandle<R>,
    key: &str,
    hotkey: Option<&str>,
) -> Result<HostConfig, String> {
    let _guard = write_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let merged = with_feature_hotkey(load_config(app), key, hotkey);
    save_config_unlocked(app, &merged)?;
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_config_defaults_from_empty_json() {
        let c = migrate_config(serde_json::from_str::<HostConfig>("{}").unwrap());
        assert_eq!(c.main_toggle_hotkey, "ctrl+alt+shift+space");
        assert_eq!(c.quick_toggle_hotkey, "alt+space");
        assert_eq!(c.market_source, "");
        assert_eq!(c.feature_hotkey_defaults_version, 1);
        assert_eq!(
            c.feature_hotkeys.get("plugin:system:quick-note"),
            Some(&"ctrl+alt+n".to_string()),
            "老配置里没有这张表时，速记应获得默认可用的唤起热键"
        );
        assert!(
            c.clipboard_blacklist.is_empty(),
            "老配置里没有黑名单，缺省为空"
        );
    }

    #[test]
    fn single_market_source_migrates_to_ordered_list() {
        let old: HostConfig =
            serde_json::from_str(r#"{"marketSource":" D:/market/index.json "}"#).unwrap();
        let migrated = migrate_config(old);
        assert_eq!(migrated.market_sources.len(), 1);
        assert_eq!(migrated.market_sources[0].location, "D:/market/index.json");
        assert!(migrated.market_sources[0].enabled);
        assert!(!migrated.market_sources[0].id.is_empty());
    }

    #[test]
    fn market_sources_are_trimmed_deduplicated_and_keep_order() {
        let sources = sanitize_market_sources(vec![
            MarketSourceConfig {
                id: String::new(),
                name: " 主市场 ".into(),
                location: " D:/market/index.json ".into(),
                enabled: true,
            },
            MarketSourceConfig {
                id: "ignored".into(),
                name: "重复".into(),
                location: r"d:\MARKET\index.json".into(),
                enabled: false,
            },
            MarketSourceConfig {
                id: String::new(),
                name: String::new(),
                location: "https://plugins.example.com/index.json".into(),
                enabled: true,
            },
            MarketSourceConfig {
                id: String::new(),
                name: "空地址".into(),
                location: "   ".into(),
                enabled: true,
            },
        ]);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].name, "主市场");
        assert_eq!(sources[0].location, "D:/market/index.json");
        assert_eq!(sources[1].name, "plugins.example.com");
        assert!(!sources[0].id.is_empty());
        assert!(!sources[1].id.is_empty());
    }

    #[test]
    fn new_market_sources_patch_clears_legacy_single_source() {
        let merged = apply_patch(
            HostConfig {
                market_source: "D:/old/index.json".into(),
                main_toggle_hotkey: "ctrl+alt+m".into(),
                quick_toggle_hotkey: "alt+q".into(),
                ..Default::default()
            },
            HostConfigPatch {
                market_sources: Some(vec![MarketSourceConfig {
                    id: String::new(),
                    name: "新市场".into(),
                    location: " https://example.com/index.json ".into(),
                    enabled: true,
                }]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(merged.market_source, "");
        assert_eq!(merged.market_sources.len(), 1);
        assert_eq!(merged.market_sources[0].name, "新市场");
        assert_eq!(merged.main_toggle_hotkey, "ctrl+alt+m");
        assert_eq!(merged.quick_toggle_hotkey, "alt+q");
    }

    #[test]
    fn host_config_roundtrip() {
        let c = HostConfig {
            market_source: "D:/market/index.json".into(),
            main_toggle_hotkey: "ctrl+alt+shift+space".into(),
            quick_toggle_hotkey: "ctrl+alt+space".into(),
            ..Default::default()
        };
        let s = serde_json::to_string(&c).unwrap();
        let back: HostConfig = serde_json::from_str(&s).unwrap();
        assert_eq!(back.quick_toggle_hotkey, "ctrl+alt+space");
        assert_eq!(back.feature_hotkey_defaults_version, 1);
    }

    #[test]
    fn old_config_with_empty_hotkey_map_gets_new_system_tool_defaults() {
        let old: HostConfig = serde_json::from_str(r#"{"featureHotkeys":{}}"#).unwrap();
        let migrated = migrate_config(old);
        assert_eq!(migrated.feature_hotkey_defaults_version, 1);
        assert_eq!(
            migrated.feature_hotkeys.get("plugin:system:quick-note"),
            Some(&"ctrl+alt+n".to_string())
        );
        assert_eq!(
            migrated.feature_hotkeys.get("plugin:system:timer"),
            Some(&"ctrl+alt+t".to_string())
        );
        assert_eq!(
            migrated.feature_hotkeys.get("plugin:system:script-runner"),
            Some(&"ctrl+alt+r".to_string())
        );
    }

    #[test]
    fn migration_preserves_custom_hotkeys_and_does_not_reapply_after_clear() {
        let old: HostConfig =
            serde_json::from_str(r#"{"featureHotkeys":{"plugin:system:quick-note":"ctrl+alt+x"}}"#)
                .unwrap();
        let migrated = migrate_config(old);
        assert_eq!(
            migrated.feature_hotkeys.get("plugin:system:quick-note"),
            Some(&"ctrl+alt+x".to_string())
        );
        assert!(migrated.feature_hotkeys.contains_key("plugin:system:timer"));

        let cleared = HostConfig {
            feature_hotkeys: BTreeMap::new(),
            feature_hotkey_defaults_version: 1,
            ..Default::default()
        };
        assert!(migrate_config(cleared).feature_hotkeys.is_empty());
    }

    // ---------- 部分更新语义（P0：曾把对方的字段静默清空） ----------

    /// 只传热键时，市场源必须原样保留 —— 这是「保存热键清空市场源」那半个缺陷
    #[test]
    fn patch_keeps_fields_that_are_not_sent() {
        let cur = HostConfig {
            market_source: "D:/market/index.json".into(),
            main_toggle_hotkey: "ctrl+alt+m".into(),
            quick_toggle_hotkey: "alt+q".into(),
            clipboard_blacklist: vec!["keepass".into()],
            ..Default::default()
        };
        let merged = apply_patch(
            cur,
            HostConfigPatch {
                market_source: None,
                main_toggle_hotkey: Some("ctrl+alt+n".into()),
                quick_toggle_hotkey: None,
                clipboard_blacklist: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(merged.main_toggle_hotkey, "ctrl+alt+n");
        assert_eq!(merged.quick_toggle_hotkey, "alt+q", "未传的热键不能被重置");
        assert_eq!(
            merged.market_source, "D:/market/index.json",
            "未传的市场源不能被清空"
        );
        assert_eq!(
            merged.clipboard_blacklist,
            vec!["keepass".to_string()],
            "未传的黑名单不能被清空"
        );
    }

    /// 只传市场源时，两个热键必须原样保留 —— 这是「加载市场重置热键」那半个缺陷
    #[test]
    fn patch_market_source_keeps_custom_hotkeys() {
        let cur = HostConfig {
            market_source: String::new(),
            main_toggle_hotkey: "ctrl+alt+m".into(),
            quick_toggle_hotkey: "alt+q".into(),
            ..Default::default()
        };
        let merged = apply_patch(
            cur,
            HostConfigPatch {
                market_source: Some(" https://example.com/index.json ".into()),
                main_toggle_hotkey: None,
                quick_toggle_hotkey: None,
                clipboard_blacklist: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(merged.market_source, "https://example.com/index.json");
        assert_eq!(merged.main_toggle_hotkey, "ctrl+alt+m");
        assert_eq!(merged.quick_toggle_hotkey, "alt+q");
    }

    /// 空热键被拒（会注册失败），但空市场源是合法语义（回落到默认市场文件）
    #[test]
    fn patch_rejects_empty_hotkey_but_allows_empty_market_source() {
        let cur = HostConfig::default();
        assert!(apply_patch(
            cur.clone(),
            HostConfigPatch {
                main_toggle_hotkey: Some("   ".into()),
                ..Default::default()
            },
        )
        .is_err());
        assert!(apply_patch(
            cur.clone(),
            HostConfigPatch {
                quick_toggle_hotkey: Some(String::new()),
                ..Default::default()
            },
        )
        .is_err());

        let merged = apply_patch(
            cur,
            HostConfigPatch {
                market_source: Some("  ".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(merged.market_source, "");
    }

    // ---------- 功能快捷键 ----------

    /// 存入时小写化；空串与 `None` 都表示「清除」
    #[test]
    fn feature_hotkey_is_stored_lowercase_and_cleared_by_empty() {
        let key = "plugin:system:pin-window";
        let cfg = with_feature_hotkey(HostConfig::default(), key, Some(" Ctrl+Alt+P "));
        assert_eq!(
            cfg.feature_hotkeys.get(key).map(String::as_str),
            Some("ctrl+alt+p")
        );

        let cleared = with_feature_hotkey(cfg.clone(), key, Some("   "));
        assert!(!cleared.feature_hotkeys.contains_key(key), "空串等于清除");

        let removed = with_feature_hotkey(cfg, key, None);
        assert!(!removed.feature_hotkeys.contains_key(key), "None 等于清除");
    }

    /// 只改市场源 / 两个内置热键的补丁**不能碰**功能快捷键表
    #[test]
    fn partial_patch_leaves_feature_hotkeys_alone() {
        let key = "plugin:system:hide-window";
        let cur = with_feature_hotkey(HostConfig::default(), key, Some("ctrl+alt+h"));
        let merged = apply_patch(
            cur,
            HostConfigPatch {
                market_source: Some("https://example.com/index.json".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            merged.feature_hotkeys.get(key).map(String::as_str),
            Some("ctrl+alt+h")
        );
    }

    // ---------- 剪贴板来源进程黑名单 ----------

    /// 老配置文件里没有 `clipboardBlacklist`：必须读成空表（= 不过滤），不能读崩
    #[test]
    fn clipboard_blacklist_defaults_to_empty_for_old_config() {
        let c: HostConfig = serde_json::from_str("{}").unwrap();
        assert!(c.clipboard_blacklist.is_empty(), "老配置缺这个键 = 不过滤");
        // 前端按 `clipboardBlacklist` 读它，字段名对不上就永远看不到用户配的值
        let cfg = HostConfig {
            clipboard_blacklist: vec!["keepass".into()],
            ..Default::default()
        };
        let s = serde_json::to_string(&cfg).unwrap();
        assert!(s.contains("\"clipboardBlacklist\""), "实际序列化：{s}");
        let back: HostConfig = serde_json::from_str(&s).unwrap();
        assert_eq!(back.clipboard_blacklist, vec!["keepass".to_string()]);
    }

    /// 只改黑名单的补丁**不能碰**热键与市场源（部分更新的老账）
    #[test]
    fn patch_blacklist_leaves_other_fields_alone() {
        let cur = HostConfig {
            market_source: "D:/market/index.json".into(),
            main_toggle_hotkey: "ctrl+alt+m".into(),
            quick_toggle_hotkey: "alt+q".into(),
            ..Default::default()
        };
        let merged = apply_patch(
            cur,
            HostConfigPatch {
                clipboard_blacklist: Some(vec!["keepass.exe".into()]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(merged.clipboard_blacklist, vec!["keepass.exe".to_string()]);
        assert_eq!(
            merged.main_toggle_hotkey, "ctrl+alt+m",
            "未传的热键不能被重置"
        );
        assert_eq!(merged.quick_toggle_hotkey, "alt+q");
        assert_eq!(merged.market_source, "D:/market/index.json");
    }

    /// 脏数据在**入库前**就被清掉：配置是手写的，空白项与重复项不该进监听器
    #[test]
    fn patch_cleans_dirty_blacklist_entries() {
        let merged = apply_patch(
            HostConfig::default(),
            HostConfigPatch {
                clipboard_blacklist: Some(vec![
                    "  KeePass.EXE  ".into(),
                    String::new(),
                    "   ".into(),
                    "KEEPASS.exe".into(), // 与第一条只差大小写
                    "chrome".into(),
                ]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            merged.clipboard_blacklist,
            vec!["KeePass.EXE".to_string(), "chrome".to_string()],
            "trim + 丢空串 + 大小写不敏感去重，且保留先出现的原始写法"
        );
    }

    /// 空表是合法语义（= 关闭过滤），不能被当成「没传」而保留旧值
    #[test]
    fn empty_blacklist_patch_clears_the_list() {
        let cur = HostConfig {
            clipboard_blacklist: vec!["keepass".into()],
            ..Default::default()
        };
        let merged = apply_patch(
            cur,
            HostConfigPatch {
                clipboard_blacklist: Some(Vec::new()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(merged.clipboard_blacklist.is_empty(), "传空表 = 清空过滤");
    }
    /// 前端按 `featureHotkeys` 读它，字段名对不上就是空表
    #[test]
    fn feature_hotkeys_serialize_as_camel_case() {
        let cfg = with_feature_hotkey(HostConfig::default(), "plugin:system:timer", Some("f9"));
        let s = serde_json::to_string(&cfg).unwrap();
        assert!(s.contains("\"featureHotkeys\""), "实际序列化：{s}");
        let back: HostConfig = serde_json::from_str(&s).unwrap();
        assert_eq!(
            back.feature_hotkeys
                .get("plugin:system:timer")
                .map(String::as_str),
            Some("f9")
        );
    }
}
