//! 插件级启用状态。
//!
//! 与“授权”和“功能是否放进工具箱”分开：
//! - 授权决定插件能否获得清单声明的能力；
//! - `toolbox.json` 决定单个功能是否显示在工具库；
//! - 本文件决定整个插件是否运行，禁用时保留原授权，便于之后直接启用。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};
use tauri::{AppHandle, Manager, Runtime};

const STATE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub disabled: Vec<String>,
}

fn default_version() -> u32 {
    STATE_VERSION
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            disabled: Vec::new(),
        }
    }
}

impl PluginState {
    pub fn is_disabled(&self, id: &str) -> bool {
        self.disabled.iter().any(|item| item == id)
    }

    pub fn set_disabled(&mut self, id: &str, disabled: bool) {
        if disabled {
            if !self.is_disabled(id) {
                self.disabled.push(id.to_string());
            }
        } else {
            self.disabled.retain(|item| item != id);
        }
    }
}

fn state_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("plugin-state.json"))
}

fn load_from(path: &Path) -> PluginState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn cache() -> &'static RwLock<HashMap<PathBuf, PluginState>> {
    static CACHE: OnceLock<RwLock<HashMap<PathBuf, PluginState>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn load_locked_from_cache_or_disk(path: &Path) -> PluginState {
    if let Some(state) = cache()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .get(path)
        .cloned()
    {
        return state;
    }

    let state = load_from(path);
    cache()
        .write()
        .unwrap_or_else(|error| error.into_inner())
        .insert(path.to_path_buf(), state.clone());
    state
}

fn load_path(path: &Path) -> PluginState {
    if let Some(state) = cache()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .get(path)
        .cloned()
    {
        return state;
    }

    let _guard = write_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    load_locked_from_cache_or_disk(path)
}

fn set_disabled_path(path: &Path, id: &str, disabled: bool) -> Result<(), String> {
    let _guard = write_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut state = load_locked_from_cache_or_disk(path);
    state.version = STATE_VERSION;
    state.set_disabled(id, disabled);
    let text = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
    super::atomic::write(path, text)?;
    cache()
        .write()
        .unwrap_or_else(|error| error.into_inner())
        .insert(path.to_path_buf(), state);
    Ok(())
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> PluginState {
    state_file(app)
        .map(|path| load_path(&path))
        .unwrap_or_default()
}

pub fn disabled_ids<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    load(app).disabled
}

pub fn is_disabled<R: Runtime>(app: &AppHandle<R>, id: &str) -> bool {
    let Ok(path) = state_file(app) else {
        return false;
    };
    if let Some(state) = cache()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .get(&path)
    {
        return state.is_disabled(id);
    }
    load_path(&path).is_disabled(id)
}

pub fn set_disabled<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    disabled: bool,
) -> Result<(), String> {
    let path = state_file(app)?;
    set_disabled_path(&path, id, disabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(1);

    fn tmpdir(tag: &str) -> PathBuf {
        let sequence = TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kitova-test-plugin-state-{tag}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_state(path: &Path, disabled: &[&str]) {
        let state = PluginState {
            version: STATE_VERSION,
            disabled: disabled.iter().map(|id| (*id).to_string()).collect(),
        };
        fs::write(path, serde_json::to_vec_pretty(&state).unwrap()).unwrap();
    }

    fn forget_cached(path: &Path) {
        cache()
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .remove(path);
    }

    #[test]
    fn disable_list_is_idempotent_and_reversible() {
        let mut state = PluginState::default();
        state.set_disabled("hello", true);
        state.set_disabled("hello", true);
        assert!(state.is_disabled("hello"));
        assert_eq!(state.disabled.len(), 1);

        state.set_disabled("hello", false);
        assert!(!state.is_disabled("hello"));
        assert!(state.disabled.is_empty());
    }

    #[test]
    fn load_serves_cached_state_without_rereading_disk() {
        let dir = tmpdir("cache-hit");
        let path = dir.join("plugin-state.json");
        write_state(&path, &["cached-plugin"]);

        assert!(load_path(&path).is_disabled("cached-plugin"));
        write_state(&path, &["new-on-disk"]);
        let cached = load_path(&path);

        assert!(cached.is_disabled("cached-plugin"));
        assert!(!cached.is_disabled("new-on-disk"));

        forget_cached(&path);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_disabled_updates_cache_and_disk() {
        let dir = tmpdir("cache-update");
        let path = dir.join("plugin-state.json");
        write_state(&path, &["existing"]);
        assert!(load_path(&path).is_disabled("existing"));

        set_disabled_path(&path, "new-plugin", true).unwrap();

        let cached = load_path(&path);
        assert!(cached.is_disabled("existing"));
        assert!(cached.is_disabled("new-plugin"));
        let disk: PluginState = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(disk.is_disabled("new-plugin"));

        forget_cached(&path);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_isolated_by_resolved_file_path() {
        let dir = tmpdir("path-isolation");
        let first_path = dir.join("first").join("plugin-state.json");
        let second_path = dir.join("second").join("plugin-state.json");
        fs::create_dir_all(first_path.parent().unwrap()).unwrap();
        fs::create_dir_all(second_path.parent().unwrap()).unwrap();
        write_state(&first_path, &["first-plugin"]);
        write_state(&second_path, &["second-plugin"]);

        let first = load_path(&first_path);
        let second = load_path(&second_path);

        assert!(first.is_disabled("first-plugin"));
        assert!(!first.is_disabled("second-plugin"));
        assert!(second.is_disabled("second-plugin"));
        assert!(!second.is_disabled("first-plugin"));

        forget_cached(&first_path);
        forget_cached(&second_path);
        let _ = fs::remove_dir_all(&dir);
    }
}
