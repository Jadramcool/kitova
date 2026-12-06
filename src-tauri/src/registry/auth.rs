//! 授权记录（`plugin-auth.json`）：插件 ID → 已授权权限列表。
//!
//! 与 [`super::scan`] 一样放在注册表下：注册表刷新时要把它合并进插件元信息，
//! 若留在 `plugin_manager` 就会形成 `registry ↔ plugin_manager` 的模块环。
//!
//! 判定「是否已授权」的纯逻辑在 [`crate::core::plugin::is_authorized`]。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime};

fn auth_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn auth_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("plugin-auth.json"))
}

/// pluginId → 已授权权限列表
pub fn load_auth<R: Runtime>(app: &AppHandle<R>) -> Result<HashMap<String, Vec<String>>, String> {
    let _guard = auth_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = auth_file(app)?;
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let s = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

pub fn save_auth<R: Runtime>(
    app: &AppHandle<R>,
    auth: &HashMap<String, Vec<String>>,
) -> Result<(), String> {
    let _guard = auth_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = auth_file(app)?;
    let s = serde_json::to_string_pretty(auth).map_err(|e| e.to_string())?;
    // 原子写：这份文件一旦截断，load_auth 会一直返回 Err，
    // 注册表刷新与整条授权链路都会失灵，且不会自愈。
    crate::store::atomic::write(&path, s)
}
