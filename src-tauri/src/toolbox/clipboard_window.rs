//! 剪贴板历史窗口：窗口创建、显隐切换与关闭。
//!
//! 这里只负责窗口生命周期；监听、存储和列表命令仍在 `service::clipboard`。
//! 这样宿主工具注册表、剪贴板服务和执行层都不必把窗口代码塞在 `run.rs` 里。

use std::sync::Mutex;
use tauri::{AppHandle, Manager, Runtime};

/// 剪贴板历史窗口的 label（Tauri 保证 label 唯一，所以「已存在」= 已经建过）
pub const CLIPBOARD_WINDOW_LABEL: &str = "clipboard";

/// 「剪贴板历史已变化」事件名。
///
/// 前端对应常量在 `src/lib/clipboard.ts` 的 `CLIPBOARD_EVENT_NEW`，两侧必须同字面量
/// （`service::clipboard` 的单测钉住了这一点）。它没进 [`crate::bus::name`]：
/// 那里是宿主 → 前端的**公共**事件总线，而这条是剪贴板历史这块功能的私有通道 ——
/// 同样转发给所有窗口，但语义上只有剪贴板窗口关心。
pub const CLIPBOARD_EVENT_NEW: &str = "clipboard://new";

/// 窗口标题，同时作为「执行」成功的提示文案
const CLIPBOARD_WINDOW_TITLE: &str = "剪贴板历史";

/// 窗口默认尺寸：左列表 + 右 320px 预览，外加顶部/底部外壳（契约 §5）。
/// 可调整 —— 长文本预览和多列元信息需要用户自己决定宽高，但再小也要能放下
/// 列表与预览两栏，所以给一个最小尺寸兜底。
const CLIPBOARD_WINDOW_WIDTH: f64 = 880.0;
const CLIPBOARD_WINDOW_HEIGHT: f64 = 620.0;
const CLIPBOARD_WINDOW_MIN_WIDTH: f64 = 720.0;
const CLIPBOARD_WINDOW_MIN_HEIGHT: f64 = 460.0;

/// 串行化「查窗口 → build」，连续热键触发时只有一个线程能创建 WebView。
static CLIPBOARD_WINDOW_CREATION_LOCK: Mutex<()> = Mutex::new(());

/// 创建剪贴板历史窗口（已存在则直接返回：label 唯一即幂等）。
///
/// 只在「用户要看」的那一刻调用 —— 不要在 setup 里无条件建，那会让每个
/// 从不使用剪贴板的用户都白付一个 WebView 实例。调用方必须在非主线程，
/// 否则创建窗口会等待主线程事件循环而自己卡死。
pub fn ensure_clipboard_window<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    crate::plugin_window::assert_off_main_thread(
        "打开剪贴板历史窗口",
        crate::plugin_window::main_thread_id(),
    );
    let _creation_guard = CLIPBOARD_WINDOW_CREATION_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if app.get_webview_window(CLIPBOARD_WINDOW_LABEL).is_some() {
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(
        app,
        CLIPBOARD_WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/clipboard".into()),
    )
    .title(CLIPBOARD_WINDOW_TITLE)
    .inner_size(CLIPBOARD_WINDOW_WIDTH, CLIPBOARD_WINDOW_HEIGHT)
    .resizable(true)
    .min_inner_size(CLIPBOARD_WINDOW_MIN_WIDTH, CLIPBOARD_WINDOW_MIN_HEIGHT)
    // 居中：取用型窗口出现在屏幕中间，鼠标不用跨半个屏去找
    .center()
    .decorations(false)
    // 透明 + 关阴影：与快速面板同一套外观（圆角与边框由窗口自己画）
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()
    .map_err(|e| e.to_string())?;

    Ok(())
}

/// 关闭剪贴板历史窗口（写回剪贴板成功后自动关窗、Esc、关闭按钮都走这里）
pub fn close_clipboard_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(CLIPBOARD_WINDOW_LABEL) {
        let _ = win.close();
    }
}

/// 切换剪贴板历史窗口：不可见 → 显示并聚焦；可见 → 关闭。
///
/// 返回给用户看的一句话（工具箱 toast / 快捷键日志用）。
pub fn toggle_clipboard<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    ensure_clipboard_window(app)?;
    let win = app
        .get_webview_window(CLIPBOARD_WINDOW_LABEL)
        .ok_or_else(|| "剪贴板历史窗口没能创建".to_string())?;

    let minimized = win.is_minimized().unwrap_or(false);
    if win.is_visible().unwrap_or(false) && !minimized {
        win.close().map_err(|e| e.to_string())?;
        return Ok(CLIPBOARD_WINDOW_TITLE.to_string());
    }

    if minimized {
        win.unminimize().map_err(|e| e.to_string())?;
    }
    win.show().map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    // 打开即刷新：恢复最小化窗口时，历史可能已经变化
    crate::bus::emit(app, CLIPBOARD_EVENT_NEW, ());
    Ok(CLIPBOARD_WINDOW_TITLE.to_string())
}
