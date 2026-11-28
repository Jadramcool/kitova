//! 系统通知。
//!
//! 官方 `notification` 插件 API 不对插件窗口开放（见 `capabilities/plugin.json`），
//! 插件一律经此门禁调用，宿主侧按 `notification` 权限强校验。

use tauri_plugin_notification::NotificationExt;

use super::PluginContext;
use crate::core::permission::Permission;

/// 发送系统通知。需要 `notification` 权限。
pub fn notify(ctx: &PluginContext, title: String, body: String) -> Result<(), String> {
    ctx.require(Permission::Notification)?;
    ctx.app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}
