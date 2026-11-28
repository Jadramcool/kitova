//! 托盘图标与开机自启。
//!
//! 常驻工具必须有托盘：用户能随时知道它在跑，并能快速唤回面板或退出。
//! 主窗口关闭后销毁 WebView，宿主驻留托盘，只有托盘菜单的「退出」才真正结束进程。

use std::sync::Mutex;

use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, Wry};
use tauri_plugin_autostart::ManagerExt as _;

const TRAY_ID: &str = "kitova-tray";

/// 开机自启状态的跨语言契约。
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    pub enabled: bool,
}

/// 托盘里的自启勾选项。设置页修改后也通过它同步菜单状态。
#[derive(Default)]
pub struct AutostartState {
    item: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl AutostartState {
    fn set_item(&self, item: CheckMenuItem<Wry>) {
        let mut guard = match self.item.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = Some(item);
    }

    fn item(&self) -> Option<CheckMenuItem<Wry>> {
        let guard = match self.item.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.clone()
    }
}

/// 创建托盘图标与菜单
pub fn setup(app: &AppHandle) -> Result<(), String> {
    let show = MenuItem::with_id(app, "show", "打开主面板", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quick = MenuItem::with_id(app, "quick", "输入面板（快速启动）", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let autostart_enabled = match autostart_status(app) {
        Ok(status) => status.enabled,
        Err(e) => {
            eprintln!("[Kitova] 初始化托盘时读取开机自启状态失败: {e}");
            false
        }
    };
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "开机自启",
        true,
        autostart_enabled,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "退出 Kitova", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let separator = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;

    let menu = Menu::with_items(app, &[&show, &quick, &separator, &autostart, &quit])
        .map_err(|e| e.to_string())?;

    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| "缺少应用图标".to_string())?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Kitova")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => crate::main_window::request_show(app),
            "quick" => crate::service::hotkey::toggle_quick(app),
            "autostart" => toggle_autostart(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 左键单击托盘图标 → 唤出主面板
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::main_window::request_show(tray.app_handle());
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;

    app.state::<AutostartState>().set_item(autostart);
    Ok(())
}

/// 切换开机自启（托盘菜单项）
fn toggle_autostart(app: &AppHandle) {
    let current = match autostart_status(app) {
        Ok(status) => status.enabled,
        Err(e) => {
            eprintln!("[Kitova] 读取开机自启状态失败: {e}");
            return;
        }
    };
    match set_autostart_enabled(app, !current) {
        Ok(status) => eprintln!(
            "[Kitova] 开机自启已{}",
            if status.enabled { "开启" } else { "关闭" }
        ),
        Err(e) => {
            eprintln!("[Kitova] 切换开机自启失败: {e}");
            // 勾选项会先随点击自动翻转；写入失败时恢复成系统里的真实状态。
            sync_tray_autostart(app, current);
        }
    }
}

/// 读取当前用户的开机自启状态，并让托盘勾选项与实际状态一致。
#[tauri::command]
pub fn get_autostart(app: AppHandle) -> Result<AutostartStatus, String> {
    let status = autostart_status(&app)?;
    sync_tray_autostart(&app, status.enabled);
    Ok(status)
}

/// 开启或关闭开机自启。设置页与托盘共用同一实现，成功后广播事件。
#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<AutostartStatus, String> {
    set_autostart_enabled(&app, enabled)
}

/// 从快捷面板回到主窗口工作台。主窗口只显示还不够，还必须把一级页面切回首页。
#[tauri::command]
pub async fn open_main_page(app: AppHandle) -> Result<String, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::main_window::show(&handle))
        .await
        .map_err(|e| format!("打开主窗口失败: {e}"))??;
    crate::bus::main_page_requested(&app, "workbench");
    Ok("已打开 Kitova 主页面".to_string())
}

fn autostart_status<R: Runtime>(app: &AppHandle<R>) -> Result<AutostartStatus, String> {
    let enabled = app
        .autolaunch()
        .is_enabled()
        .map_err(|e| format!("读取开机自启状态失败: {e}"))?;
    Ok(AutostartStatus { enabled })
}

fn set_autostart_enabled<R: Runtime>(
    app: &AppHandle<R>,
    enabled: bool,
) -> Result<AutostartStatus, String> {
    let autolaunch = app.autolaunch();
    let result = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    result.map_err(|e| format!("设置开机自启失败: {e}"))?;

    let status = autostart_status(app)?;
    sync_tray_autostart(app, status.enabled);
    crate::bus::autostart_changed(app, status.enabled);
    Ok(status)
}

fn sync_tray_autostart<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    let Some(item) = app.state::<AutostartState>().item() else {
        return;
    };
    if let Err(e) = item.set_checked(enabled) {
        eprintln!("[Kitova] 同步托盘开机自启状态失败: {e}");
    }
}
