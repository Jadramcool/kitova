//! 宿主内建功能的稳定 ID。
//!
//! 具体实现登记在 [`super::host_tools::HOST_TOOLS`]；这里只保留会被服务层、
//! 目录层和配置迁移引用的字符串常量，避免每个模块各写一份 key。

/// 「剪贴板历史」的 key。
pub const CLIPBOARD_HISTORY: &str = "clipboard-history";

/// 「速记」：全局热键挥手即来、关闭即藏的便签窗口。
pub const QUICK_NOTE: &str = "quick-note";

/// 「计时器」：番茄钟 / 倒计时 / 秒表，独立窗口 + 宿主到点提醒。
pub const TIMER: &str = "timer";

/// 「脚本运行」：Python / Node.js / PowerShell 独立执行窗口。
pub const SCRIPT_RUNNER: &str = "script-runner";

/// 「系统信息」：宿主采集本机资源，并在自己的独立窗口里展示。
pub const SYSTEM_INFO: &str = "sysinfo";

/// 该 key 是否已有可直接执行的宿主实现。
pub fn is_implemented(key: &str) -> bool {
    super::host_tools::is_implemented(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_constants_match_registered_host_tools() {
        for key in [
            CLIPBOARD_HISTORY,
            QUICK_NOTE,
            TIMER,
            SCRIPT_RUNNER,
            SYSTEM_INFO,
        ] {
            assert!(is_implemented(key), "{key} 未在 host_tools 中登记");
        }
        assert!(!is_implemented("nope"));
    }
}
