//! 宿主退出信号。
//!
//! 本宿主开了几条与窗口无关的后台线程（插件目录监控、看板贴边监听、
//! 前台窗口记录），它们原本**没有任何停止通路** —— 只能随进程一起消失。
//! 能工作，但有两个实际问题：
//!
//! - 退出流程里 RunEvent::Exit 已经在回收 sidecar 与热键，而监控线程可能
//!   正好在这时去读注册表状态，行为取决于竞态
//! - 进程退出前的这段时间里，轮询线程仍在按 30ms / 300ms 唤醒 CPU
//!
//! 这里提供一个单向的全局标志：退出时置位，各循环自己检查后返回。
//! 放在独立顶层模块（与 bus 同级）而不是某个业务模块里，是为了避免让
//! 「低层轮询线程」去依赖任何一个上层 —— 它谁都依赖，谁都不依赖它。

use std::sync::atomic::{AtomicBool, Ordering};

static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// 标记进入退出流程（幂等）。
pub fn begin() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
}

/// 是否正在退出。后台循环据此结束自己。
pub fn is_shutting_down() -> bool {
    SHUTTING_DOWN.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只验证「置位后可读」这一条契约；不验证复位，
    /// 因为这是**单向**标志，设计上就不该复位（进程退出是终点）
    #[test]
    fn flag_is_settable_and_readable() {
        begin();
        assert!(is_shutting_down());
    }
}
