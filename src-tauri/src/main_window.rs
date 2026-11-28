//! 主窗口按配置创建。托盘启动时，直到首次唤起才分配 WebView。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Runtime, WebviewWindowBuilder};

#[derive(Default)]
pub struct MainWindowState {
    creation: Mutex<()>,
    tray_ready: AtomicBool,
}

impl MainWindowState {
    pub fn enable_tray(&self) {
        self.tray_ready.store(true, Ordering::Release);
    }

    pub fn has_tray(&self) -> bool {
        self.tray_ready.load(Ordering::Acquire)
    }
}

/// 从后台线程调用。建窗需要事件循环处理消息，主线程不能等待创建锁。
pub fn show<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let state = app.state::<MainWindowState>();
    let _guard = state.creation.lock().unwrap_or_else(|e| e.into_inner());
    let window = match app.get_webview_window("main") {
        Some(window) => window,
        None => {
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .ok_or_else(|| "缺少主窗口配置".to_string())?;
            WebviewWindowBuilder::from_config(app, config)
                .and_then(|builder| builder.build())
                .map_err(|e| format!("创建主窗口失败: {e}"))?
        }
    };
    window.show().map_err(|e| e.to_string())?;
    window.unminimize().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

pub fn request_show<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = show(&app) {
            eprintln!("[Kitova] 显示主窗口失败: {e}");
            if !app.state::<MainWindowState>().has_tray()
                && app.get_webview_window("main").is_none()
            {
                app.exit(1);
            }
        }
    });
}
