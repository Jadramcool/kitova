//! 工具箱偏好：**哪些功能放进工具箱**。
//!
//! 插件声明 `features` 只说明「我能提供什么」；用户按插件维度决定「我要看到什么」。
//! 插件页里每个插件都有「功能」按钮，逐项开关，配置落在这里。
//! 卸载插件时默认保留这些偏好，用户也可以在卸载弹窗中明确选择一并删除。
//!
//! 语义是**缺省全开（opt-out）**，所以落盘的是「被移出」的名单：
//!
//! ```json
//! { "version": 1, "disabled": { "system": ["timer", "todo"] } }
//! ```
//!
//! 为什么不是「已启用」名单：缺省全开时，「名单里没有」必须等价于「启用」，
//! 否则插件升级新增的功能会因为不在名单里而被静默隐藏。
//!
//! 落盘位置：`%APPDATA%\app.kitova.desktop\toolbox.json`
//! （与 `config.json` 分开：设置页会整份回写 `config.json`，功能名单混在里面
//! 容易被一次「保存热键」覆盖掉）
//!
//! 从 `dashboard/prefs.rs` 迁出到本模块（只保留数据与文件读写）：
//! 注册表刷新要合并这份偏好，若它住在 `dashboard/` 下就会产生
//! `registry → dashboard → registry` 的模块环。业务命令（`set_feature_enabled`）
//! 仍留在 `dashboard/prefs.rs`，因为它要同时改偏好与注册表。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime};

/// 偏好文件版本（升级时用于迁移）
pub const PREFS_VERSION: u32 = 1;

/// 工具箱偏好
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolboxPrefs {
    #[serde(default = "default_version")]
    pub version: u32,
    /// 插件 ID → 被移出工具箱的功能 ID（缺省 = 全部启用）
    #[serde(default)]
    pub disabled: HashMap<String, Vec<String>>,
}

fn default_version() -> u32 {
    PREFS_VERSION
}

impl Default for ToolboxPrefs {
    fn default() -> Self {
        Self {
            version: PREFS_VERSION,
            disabled: HashMap::new(),
        }
    }
}

impl ToolboxPrefs {
    /// 该功能是否被用户移出工具箱
    pub fn is_disabled(&self, plugin_id: &str, feature_id: &str) -> bool {
        self.disabled
            .get(plugin_id)
            .map(|list| list.iter().any(|id| id == feature_id))
            .unwrap_or(false)
    }

    /// 某插件被移出工具箱的功能 ID（保持用户操作顺序）
    pub fn disabled_of(&self, plugin_id: &str) -> Vec<String> {
        self.disabled.get(plugin_id).cloned().unwrap_or_default()
    }

    /// 开关一个功能，返回该插件新的「已移出」列表。
    ///
    /// 空列表不写进文件：配置里只留「真的关掉了功能」的插件。
    /// 卸载时默认保留这份记录；用户明确选择不保留数据时才由 [`clear_plugin`] 删除。
    pub fn set(&mut self, plugin_id: &str, feature_id: &str, enabled: bool) -> Vec<String> {
        let entry = self.disabled.entry(plugin_id.to_string()).or_default();
        if enabled {
            entry.retain(|id| id != feature_id);
        } else if !entry.iter().any(|id| id == feature_id) {
            entry.push(feature_id.to_string());
        }
        let list = entry.clone();
        if list.is_empty() {
            self.disabled.remove(plugin_id);
        }
        list
    }

    /// 被移出工具箱的功能总数（广播事件用）
    pub fn total_disabled(&self) -> usize {
        self.disabled.values().map(|v| v.len()).sum()
    }

    /// 清除某个插件留下的功能偏好。仅在用户选择卸载时不保留数据时调用。
    pub fn clear_plugin(&mut self, plugin_id: &str) {
        self.disabled.remove(plugin_id);
    }
}

pub fn prefs_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("toolbox.json"))
}

/// 读取偏好；文件缺失或损坏都回落到「全部启用」
pub fn load<R: Runtime>(app: &AppHandle<R>) -> ToolboxPrefs {
    match prefs_file(app) {
        Ok(path) => load_from(&path),
        Err(e) => {
            eprintln!("[Kitova] 工具箱偏好路径不可用: {e}");
            ToolboxPrefs::default()
        }
    }
}

pub fn save<R: Runtime>(app: &AppHandle<R>, prefs: &ToolboxPrefs) -> Result<(), String> {
    let path = prefs_file(app)?;
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    save_to(&path, prefs)
}

/// 偏好文件的读-改-写锁。
///
/// 「开关一个功能」是 load → 改 → save 三步，而主窗与看板窗可能同时调用：
/// 两边各读一份旧快照、各写回一次，后写的会把先写的覆盖掉（丢一次开关）。
/// 一把进程内互斥就能把三步串起来 —— 本应用单实例，不需要跨进程锁。
fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// 原子地「读取 → 修改 → 写回」，返回闭包的返回值。
///
/// 锁中毒（持锁线程 panic）时取回内层值继续：这里保护的是一个纯数据文件，
/// 让后续所有开关因为一次 panic 永久失败，比带伤继续更糟。
pub fn update<R: Runtime, T>(
    app: &AppHandle<R>,
    f: impl FnOnce(&mut ToolboxPrefs) -> T,
) -> Result<T, String> {
    update_at(&prefs_file(app)?, f)
}

fn update_at<T>(path: &Path, f: impl FnOnce(&mut ToolboxPrefs) -> T) -> Result<T, String> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut prefs = load_from(path);
    let out = f(&mut prefs);
    save_to(path, &prefs)?;
    Ok(out)
}

// 纯文件读写单独拆出来，便于用临时目录直接单测

type ToolboxFileStamp = (u64, u128);
type ToolboxCacheMap = std::collections::HashMap<PathBuf, (Option<ToolboxFileStamp>, ToolboxPrefs)>;

fn toolbox_cache() -> &'static std::sync::RwLock<ToolboxCacheMap> {
    static CACHE: OnceLock<std::sync::RwLock<ToolboxCacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()))
}

fn toolbox_file_stamp(path: &Path) -> Option<ToolboxFileStamp> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((meta.len(), modified))
}

fn load_from(path: &Path) -> ToolboxPrefs {
    let stamp = toolbox_file_stamp(path);
    if let Some((cached_stamp, cached_prefs)) = toolbox_cache()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
    {
        if *cached_stamp == stamp {
            return cached_prefs.clone();
        }
    }
    let prefs = match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<ToolboxPrefs>(&text) {
            Ok(mut p) => {
                p.version = PREFS_VERSION;
                p
            }
            Err(e) => {
                eprintln!(
                    "[Kitova] 工具箱偏好解析失败（按全部启用处理）{}: {e}",
                    path.display()
                );
                ToolboxPrefs::default()
            }
        },
        Err(_) => ToolboxPrefs::default(),
    };
    toolbox_cache()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path.to_path_buf(), (stamp, prefs.clone()));
    prefs
}

fn save_to(path: &Path, prefs: &ToolboxPrefs) -> Result<(), String> {
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    // 原子写：截断的偏好会被当成「全部启用」，用户的开关静默复位
    super::atomic::write(path, text)
        .map_err(|e| format!("写入工具箱偏好失败 {}: {e}", path.display()))?;
    let stamp = toolbox_file_stamp(path);
    toolbox_cache()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path.to_path_buf(), (stamp, prefs.clone()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_enabled() {
        let p = ToolboxPrefs::default();
        assert!(!p.is_disabled("system", "timer"));
        assert!(p.disabled_of("system").is_empty());
        assert_eq!(p.total_disabled(), 0);
        // 缺省全开：空文件的语义就是「什么都别藏」
        assert!(
            !load_from(Path::new("C:\\definitely\\missing\\toolbox.json")).is_disabled("a", "b")
        );
    }

    #[test]
    fn set_and_unset_roundtrip() {
        let mut p = ToolboxPrefs::default();
        let list = p.set("system", "timer", false);
        assert_eq!(list, vec!["timer".to_string()]);
        assert!(p.is_disabled("system", "timer"));
        assert!(!p.is_disabled("system", "todo"));
        assert_eq!(p.disabled_of("system"), vec!["timer".to_string()]);
        assert_eq!(p.total_disabled(), 1);

        // 重复关闭不应产生重复项
        let list = p.set("system", "timer", false);
        assert_eq!(list.len(), 1);

        // 重新打开 → 列表清空 → 该插件整个键被移除
        let list = p.set("system", "timer", true);
        assert!(list.is_empty());
        assert!(!p.is_disabled("system", "timer"));
        assert!(!p.disabled.contains_key("system"));
        assert_eq!(p.total_disabled(), 0);

        p.set("hello", "ping", false);
        p.clear_plugin("hello");
        assert!(p.disabled_of("hello").is_empty());
        assert_eq!(p.total_disabled(), 0);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let tmp = std::env::temp_dir().join("kitova-test-prefs");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("toolbox.json");

        let mut p = ToolboxPrefs::default();
        p.set("system", "todo", false);
        p.set("hello", "ping", false);
        save_to(&file, &p).unwrap();

        let back = load_from(&file);
        assert!(back.is_disabled("system", "todo"));
        assert!(back.is_disabled("hello", "ping"));
        assert!(!back.is_disabled("system", "timer"));
        assert_eq!(back.version, PREFS_VERSION);

        // 损坏的文件回落到「全部启用」，而不是让宿主起不来
        fs::write(&file, "{ not json").unwrap();
        assert!(!load_from(&file).is_disabled("system", "todo"));

        let _ = fs::remove_dir_all(&tmp);
    }

    /// 版本号归一：老文件（没写 version）读出来后应补成当前版本
    #[test]
    fn missing_version_is_normalized() {
        let tmp = std::env::temp_dir().join("kitova-test-prefs-version");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("toolbox.json");
        fs::write(&file, r#"{"disabled":{"system":["timer"]}}"#).unwrap();

        let p = load_from(&file);
        assert_eq!(p.version, PREFS_VERSION);
        assert!(p.is_disabled("system", "timer"));

        let _ = fs::remove_dir_all(&tmp);
    }

    // ---------- 读-改-写：连续两次修改都要落在同一份文件里 ----------

    #[test]
    fn update_at_keeps_previous_changes() {
        let tmp = std::env::temp_dir().join("kitova-test-prefs-update");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("toolbox.json");

        // 分两次开关，等价于主窗与看板窗各点了一下（各读各写会丢更新）
        update_at(&file, |p| p.set("system", "todo", false)).unwrap();
        update_at(&file, |p| p.set("system", "timer", false)).unwrap();

        let back = load_from(&file);
        assert!(
            back.is_disabled("system", "todo"),
            "第一次的修改不能被第二次覆盖"
        );
        assert!(back.is_disabled("system", "timer"));
        assert_eq!(back.total_disabled(), 2);

        let _ = fs::remove_dir_all(&tmp);
    }

    /// 闭包能拿到改完之后的状态：命令层要用它算广播里的 total，
    /// 否则得再读一遍文件（又多一次 IO，还多一个不一致窗口）
    #[test]
    fn update_at_returns_closure_value() {
        let tmp = std::env::temp_dir().join("kitova-test-prefs-update-ret");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("toolbox.json");

        let (list, total) = update_at(&file, |p| {
            let list = p.set("hello", "ping", false);
            (list, p.total_disabled())
        })
        .unwrap();
        assert_eq!(list, vec!["ping".to_string()]);
        assert_eq!(total, 1);

        let _ = fs::remove_dir_all(&tmp);
    }
}
