//! 事件总线：宿主 → 前端（UI / 插件窗口）的类型化事件。
//!
//! 事件名与 payload 集中在此定义，**禁止**再出现裸字符串 `emit("xxx")`；
//! 前端对应声明见 `src/types/events.ts`，两侧必须同步。

use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

/// 事件名常量（与前端 `src/types/events.ts` 一一对应）
pub mod name {
    /// 插件列表发生变化（目录增删改 / 授权变更）
    pub const PLUGINS_CHANGED: &str = "plugins-changed";
    /// 任务（脚本 / 子进程）输出了一行
    pub const TASK_OUTPUT: &str = "task-output";
    /// 工具箱开关变化（某个功能被放进 / 移出工具箱）
    pub const TOOLBOX_CHANGED: &str = "toolbox-changed";
    /// 宿主计时器到点
    pub const TIMER_FINISHED: &str = "timer://finished";
    /// 开机自启状态变化（托盘菜单或设置页修改）
    pub const AUTOSTART_CHANGED: &str = "autostart-changed";
    /// 快捷面板请求主窗口切换到指定一级页面
    pub const MAIN_PAGE_REQUESTED: &str = "main-page-requested";
}

/// `plugins-changed` 的载荷
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginsChanged {
    /// 当前已加载的插件数量
    pub count: usize,
}

/// `toolbox-changed` 的载荷
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolboxChanged {
    /// 当前被移出工具箱的功能总数
    pub disabled: usize,
}

/// `task-output` 的载荷
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOutput {
    /// 任务名
    pub task: String,
    /// `stdout` | `stderr`
    pub stream: String,
    /// 一行输出（不含换行符）
    pub line: String,
}

/// `autostart-changed` 的载荷
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartChanged {
    pub enabled: bool,
}

/// `main-page-requested` 的载荷
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MainPageRequested {
    pub page: String,
}

/// 统一广播入口：失败只记录日志，不影响调用方。
pub fn emit<R: Runtime, P: Serialize + Clone>(app: &AppHandle<R>, event: &str, payload: P) {
    if let Err(e) = app.emit(event, payload) {
        eprintln!("[Kitova] 广播事件 '{event}' 失败: {e}");
    }
}

/// 广播「插件列表已变化」
pub fn plugins_changed<R: Runtime>(app: &AppHandle<R>, count: usize) {
    emit(app, name::PLUGINS_CHANGED, PluginsChanged { count });
}

/// 广播「工具箱开关已变化」（工具箱视图据此把卡片标成「已停用」）
pub fn toolbox_changed<R: Runtime>(app: &AppHandle<R>, disabled: usize) {
    emit(app, name::TOOLBOX_CHANGED, ToolboxChanged { disabled });
}

/// 广播「开机自启状态已变化」
pub fn autostart_changed<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    emit(app, name::AUTOSTART_CHANGED, AutostartChanged { enabled });
}

/// 只通知主窗口切换页面，不把导航意图广播给插件窗口。
pub fn main_page_requested<R: Runtime>(app: &AppHandle<R>, page: &str) {
    if let Err(e) = app.emit_to(
        "main",
        name::MAIN_PAGE_REQUESTED,
        MainPageRequested {
            page: page.to_string(),
        },
    ) {
        eprintln!("[Kitova] 通知主窗口切换页面失败: {e}");
    }
}

/// 广播「任务输出了一行」。
///
/// **接入前请先批量**：这是逐行广播，每行都要序列化一次并发给**所有**窗口
/// （含插件窗口）。一个输出十万行的构建脚本就是十万次跨进程事件 × N 窗口，
/// 足以拖垮 UI。真正接入脚本运行器时，按 50ms 或 200 行聚合后再发。
///
/// 目前**没有任何生产者调用它**（脚本运行器尚未接上），前端也只有事件名与
/// 类型声明、没有订阅 —— 所以这里保持简单是对的，别为不存在的负载做优化。
pub fn task_output<R: Runtime>(app: &AppHandle<R>, task: &str, stream: &str, line: &str) {
    emit(
        app,
        name::TASK_OUTPUT,
        TaskOutput {
            task: task.to_string(),
            stream: stream.to_string(),
            line: line.to_string(),
        },
    );
}
