//! 服务层：后台常驻任务，**生命周期与窗口无关**。
//!
//! 约定：
//! - 由宿主在 `setup` 中启动、退出时停止
//! - 启动失败**不得**影响宿主启动（记录日志后降级运行）
//! - 服务产生的数据通过 [`crate::bus`] 推送给前端 / 插件

pub mod clipboard;
pub mod hotkey;

use tauri::AppHandle;

/// 后台服务契约。
///
/// 注意：这里用具体的 `AppHandle`（默认 Wry 运行时）而非泛型 `R`，
/// 因为泛型方法会让 trait 失去 dyn 兼容性，无法放进 `&[&dyn Service]`。
pub trait Service: Send + Sync + 'static {
    /// 服务名（日志展示用）
    fn name(&self) -> &'static str;

    /// 启动服务
    fn start(&self, app: &AppHandle) -> Result<(), String>;

    /// 停止服务（宿主退出时调用）；默认无操作
    fn stop(&self, _app: &AppHandle) {}
}

/// 启动一批服务。
///
/// 单个服务失败只记录日志，**不中断**其他服务，也不影响宿主启动。
pub fn start_all(app: &AppHandle, services: &[&dyn Service]) {
    for s in services {
        match s.start(app) {
            Ok(()) => eprintln!("[Kitova] 服务已启动：{}", s.name()),
            Err(e) => eprintln!("[Kitova] 服务启动失败 {}：{e}", s.name()),
        }
    }
}

/// 停止一批服务（宿主退出时调用）
pub fn stop_all(app: &AppHandle, services: &[&dyn Service]) {
    for s in services {
        s.stop(app);
    }
}
