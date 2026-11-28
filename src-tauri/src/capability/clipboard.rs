//! 剪贴板读写。
//!
//! 官方 `clipboard-manager` 插件 API 不对插件窗口开放（见 `capabilities/plugin.json`），
//! 插件一律经此门禁调用，宿主侧按 `clipboard:read` / `clipboard:write` 强校验。

use tauri_plugin_clipboard_manager::ClipboardExt;

use super::PluginContext;
use crate::core::permission::Permission;

/// 读取剪贴板文本。需要 `clipboard:read` 权限。
pub fn read(ctx: &PluginContext) -> Result<String, String> {
    ctx.require(Permission::ClipboardRead)?;
    ctx.app.clipboard().read_text().map_err(|e| e.to_string())
}

/// 写入剪贴板文本。需要 `clipboard:write` 权限。
pub fn write(ctx: &PluginContext, text: String) -> Result<(), String> {
    ctx.require(Permission::ClipboardWrite)?;
    ctx.app
        .clipboard()
        .write_text(text)
        .map_err(|e| e.to_string())
}
