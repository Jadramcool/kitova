//! 插件级启用状态。
//!
//! 与“授权”和“功能是否放进工具箱”分开：
//! - 授权决定插件能否获得清单声明的能力；
//! - `toolbox.json` 决定单个功能是否显示在工具库；
//! - 本文件决定整个插件是否运行，禁用时保留原授权，便于之后直接启用。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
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

fn load_from(path: &std::path::Path) -> PluginState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> PluginState {
    state_file(app)
        .map(|path| load_from(&path))
        .unwrap_or_default()
}

pub fn disabled_ids<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    load(app).disabled
}

pub fn is_disabled<R: Runtime>(app: &AppHandle<R>, id: &str) -> bool {
    load(app).is_disabled(id)
}

pub fn set_disabled<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    disabled: bool,
) -> Result<(), String> {
    let _guard = write_lock().lock().map_err(|e| e.to_string())?;
    let path = state_file(app)?;
    let mut state = load_from(&path);
    state.version = STATE_VERSION;
    state.set_disabled(id, disabled);
    let text = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
    super::atomic::write(&path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
