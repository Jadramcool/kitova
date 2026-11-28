//! 能力桥：插件窗口可用的宿主命令。
//!
//! **薄层**：只负责「从窗口推导身份 → 转发到能力层」。
//! 鉴权与实现都在 [`crate::capability`]，此处不得出现业务逻辑。
//!
//! 安全设计：
//! 1. 插件身份由窗口 label（`plugin-{id}`）在宿主侧推导，无法伪造他人身份
//! 2. 每个命令按清单声明的权限强制校验（统一在 `PluginContext::require`）
//! 3. 撤销授权后窗口会被关闭，即使残留调用也会被权限校验拦截

use tauri::{AppHandle, WebviewWindow};

use crate::capability::{self, PluginContext};

/// 读取当前插件的 KV 存储（首次返回空对象）。需要 `storage` 权限。
#[tauri::command]
pub fn storage_load(app: AppHandle, window: WebviewWindow) -> Result<serde_json::Value, String> {
    capability::storage::load(&PluginContext::from_window(&app, &window)?)
}

/// 保存当前插件的 KV 存储（整体覆盖写）。需要 `storage` 权限。
#[tauri::command]
pub fn storage_save(
    app: AppHandle,
    window: WebviewWindow,
    data: serde_json::Value,
) -> Result<(), String> {
    capability::storage::save(&PluginContext::from_window(&app, &window)?, data)
}

/// 读取剪贴板文本。需要 `clipboard:read` 权限。
#[tauri::command]
pub fn clipboard_read(app: AppHandle, window: WebviewWindow) -> Result<String, String> {
    capability::clipboard::read(&PluginContext::from_window(&app, &window)?)
}

/// 写入剪贴板文本。需要 `clipboard:write` 权限。
#[tauri::command]
pub fn clipboard_write(app: AppHandle, window: WebviewWindow, text: String) -> Result<(), String> {
    capability::clipboard::write(&PluginContext::from_window(&app, &window)?, text)
}

/// 取走快捷面板为当前功能准备的一次性粘贴内容。需要 `quick-input:read`。
#[tauri::command]
pub fn quick_input_take(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
) -> Result<crate::quick_input::QuickInputPayload, String> {
    capability::quick_input::take(&PluginContext::from_window(&app, &window)?, &id)
}

/// 发送系统通知。需要 `notification` 权限。
#[tauri::command]
pub fn notify(
    app: AppHandle,
    window: WebviewWindow,
    title: String,
    body: String,
) -> Result<(), String> {
    capability::notification::notify(&PluginContext::from_window(&app, &window)?, title, body)
}
