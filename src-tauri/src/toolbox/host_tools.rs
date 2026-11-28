//! 宿主工具注册表。
//!
//! 每个系统插件功能在这里登记一次「ID → 执行函数」。`toolbox::run` 只负责
//! 查询注册表，不再 switch 每个具体工具；新增工具也只需要补表项和实现模块，
//! 不再同时修改 `builtin.rs`、`run.rs` 两套分派。
//!
//! Tauri 的命令注册仍是编译期静态的，但工具**打开入口**已经从执行器的硬编码
//! 分支收敛成单一表。后续若要把命令也收口，可以在此基础上接通用 `host_tool_call`。

use tauri::{AppHandle, Runtime};

use super::builtin::{CLIPBOARD_HISTORY, QUICK_NOTE, SCRIPT_RUNNER, SYSTEM_INFO, TIMER};

/// 宿主工具的执行实现类型。
///
/// 这里用枚举而不是函数指针，因为 Tauri 的 `AppHandle<R>` 对 `Runtime` 泛型；
/// 泛型函数无法直接存进普通函数指针表。新增工具只改本文件的表项与这一个
/// match，不再散落到 `builtin.rs` / `run.rs`。
#[derive(Clone, Copy)]
enum HostToolImpl {
    PinWindow,
    HideWindow,
    RestoreWindow,
    ClipboardHistory,
    ScriptRunner,
    QuickNote,
    Timer,
    SystemInfo,
}

/// 一个宿主工具的实现入口。
#[derive(Clone, Copy)]
pub struct HostToolSpec {
    pub id: &'static str,
    imp: HostToolImpl,
}

impl HostToolSpec {
    const fn new(id: &'static str, imp: HostToolImpl) -> Self {
        Self { id, imp }
    }
}

/// 宿主自带功能的唯一实现表。
///
/// 顺序同时是系统工具在工具箱里的默认顺序；与 `system-plugin/plugin.json`
/// 的一致性由 `toolbox::run` 的测试锁住。
pub const HOST_TOOLS: &[HostToolSpec] = &[
    HostToolSpec::new("pin-window", HostToolImpl::PinWindow),
    HostToolSpec::new("hide-window", HostToolImpl::HideWindow),
    HostToolSpec::new("restore-window", HostToolImpl::RestoreWindow),
    HostToolSpec::new(CLIPBOARD_HISTORY, HostToolImpl::ClipboardHistory),
    HostToolSpec::new(SCRIPT_RUNNER, HostToolImpl::ScriptRunner),
    HostToolSpec::new(QUICK_NOTE, HostToolImpl::QuickNote),
    HostToolSpec::new(TIMER, HostToolImpl::Timer),
    HostToolSpec::new(SYSTEM_INFO, HostToolImpl::SystemInfo),
];

pub fn ids() -> impl Iterator<Item = &'static str> {
    HOST_TOOLS.iter().map(|tool| tool.id)
}

pub fn is_implemented(id: &str) -> bool {
    HOST_TOOLS.iter().any(|tool| tool.id == id)
}

/// 执行一个宿主编译期注册的工具。
pub fn run<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<String, String> {
    let tool = HOST_TOOLS
        .iter()
        .find(|tool| tool.id == id)
        .ok_or_else(|| format!("内置功能 '{id}' 没有可执行的宿主实现"))?;
    match tool.imp {
        HostToolImpl::PinWindow => open_pin_window(app),
        HostToolImpl::HideWindow => open_hide_window(app),
        HostToolImpl::RestoreWindow => open_restore_window(app),
        HostToolImpl::ClipboardHistory => super::clipboard_window::toggle_clipboard(app),
        HostToolImpl::ScriptRunner => crate::script_runner::open(app),
        HostToolImpl::QuickNote => crate::quick_note::toggle(app),
        HostToolImpl::Timer => crate::timer::open(app),
        HostToolImpl::SystemInfo => crate::system_info::open(app),
    }
}

/// 目标窗口句柄：**最近用过的外部窗口**，而不是「此刻的前台窗口」。
///
/// 因为工具箱按钮是在主窗口里点的，那一刻前台窗口就是 Kitova 自己。
fn target_or_hint() -> Result<isize, String> {
    crate::platform::win32::foreign_foreground().ok_or_else(|| {
        "没有记录到可操作的外部窗口 —— 先点一下目标窗口（比如记事本），再回来执行".into()
    })
}

/// 窗口标题后缀，用于反馈「对哪个窗口做了什么」
fn title_suffix(hwnd: isize) -> String {
    match crate::platform::win32::window_title(hwnd) {
        Some(t) if !t.trim().is_empty() => format!("：{t}"),
        _ => String::new(),
    }
}

fn open_pin_window<R: Runtime>(_app: &AppHandle<R>) -> Result<String, String> {
    let hwnd = target_or_hint()?;
    let suffix = title_suffix(hwnd);
    let now_topmost = crate::platform::win32::toggle_topmost(hwnd)?;
    // 置顶后给窗口描一圈强调色（Win11）；老系统不支持时返回 false，
    // 只是没有这条视觉线索，操作本身已经成功了，不该因此报错
    crate::platform::win32::set_topmost_highlight(hwnd, now_topmost);
    Ok(if now_topmost {
        format!("已置顶{suffix}")
    } else {
        format!("已取消置顶{suffix}")
    })
}

fn open_hide_window<R: Runtime>(_app: &AppHandle<R>) -> Result<String, String> {
    let hwnd = target_or_hint()?;
    let suffix = title_suffix(hwnd);
    // 先记身份再隐藏：隐藏本身可能被拒（UIPI），那时不该留下唤不回来的记录
    let id = crate::platform::win32::window_id(hwnd).ok_or("窗口已失效")?;
    crate::platform::win32::hide_window(hwnd)?;
    let title = crate::platform::win32::window_title(hwnd).unwrap_or_default();
    super::hidden::remember(id, title)?;
    Ok(format!("已隐藏{suffix}（可在上方「已隐藏的窗口」里唤回）"))
}

fn open_restore_window<R: Runtime>(_app: &AppHandle<R>) -> Result<String, String> {
    // 先取不删：唤回失败（目标提权被拒 / 窗口已关）时记录必须留着，
    // 否则那个窗口就再也没有回来入口了
    let entry = super::hidden::newest()?;
    crate::platform::win32::show_window(entry.hwnd as isize)?;
    super::hidden::forget(entry.hwnd)?;
    Ok(super::hidden::restored_message(&entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_unique_nonempty_ids() {
        let mut seen = std::collections::HashSet::new();
        for id in ids() {
            assert!(!id.is_empty());
            assert!(seen.insert(id), "重复的宿主工具 ID: {id}");
        }
    }

    #[test]
    fn known_tools_are_registered_in_manifest_order() {
        assert_eq!(
            ids().collect::<Vec<_>>(),
            vec![
                "pin-window",
                "hide-window",
                "restore-window",
                "clipboard-history",
                "script-runner",
                "quick-note",
                "timer",
                "sysinfo",
            ]
        );
    }

    #[test]
    fn unknown_tool_is_not_registered() {
        assert!(!is_implemented("nope"));
    }
}
