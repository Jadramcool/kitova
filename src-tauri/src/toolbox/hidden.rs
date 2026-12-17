//! 被「隐藏窗口」收起来的窗口：记录、落盘、唤回前的身份校验。
//!
//! 为什么必须落盘：`SW_HIDE` 会让窗口同时从任务栏和 Alt-Tab 消失，
//! 如果这份记录只活在内存里，重启宿主就等于把用户的窗口永久弄丢。
//!
//! 为什么记句柄之外还要记 pid / tid：`HWND` 会被系统回收复用。窗口关掉之后，
//! 同一个句柄号可能分配给别的窗口，只凭句柄「唤回」会把无关窗口显示出来。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::platform::win32::{self, WindowId};

/// 最多记这么多条：再多也没有 UI 能好好列出来，而且越老的越可能是死窗口
const MAX_ENTRIES: usize = 16;

/// 一条「被我隐藏过的窗口」
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenWindow {
    pub hwnd: i64,
    pub pid: u32,
    pub tid: u32,
    /// 隐藏时的标题（窗口关掉后还能告诉用户「这条记录原来是谁」）
    pub title: String,
    /// 隐藏时刻（Unix 毫秒），用于排序
    pub at: u64,
}

static FILE: OnceLock<PathBuf> = OnceLock::new();
static MEMORY: OnceLock<Mutex<Vec<HiddenWindow>>> = OnceLock::new();
static LOCK: OnceLock<Mutex<()>> = OnceLock::new();

/// 由 `lib.rs` 的 setup 调用一次；未初始化时只在内存里记录（单元测试走这条路）
pub fn init(path: PathBuf) {
    let _ = FILE.set(path);
}

fn memory() -> &'static Mutex<Vec<HiddenWindow>> {
    MEMORY.get_or_init(|| Mutex::new(Vec::new()))
}

fn lock() -> &'static Mutex<()> {
    LOCK.get_or_init(|| Mutex::new(()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn load_from(path: &Path) -> Vec<HiddenWindow> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_to(path: &Path, list: &[HiddenWindow]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(list).map_err(|e| format!("序列化失败: {e}"))?;
    crate::store::atomic::write(path, text)
}

/// 丢弃失效的记录，保留最近的 [`MAX_ENTRIES`] 条（新的在前）。
///
/// 判定条件抽成参数，便于在没有真实窗口的单元测试里验证裁剪逻辑。
fn prune_with<F>(list: Vec<HiddenWindow>, alive: F) -> Vec<HiddenWindow>
where
    F: Fn(&HiddenWindow) -> bool,
{
    let mut kept: Vec<HiddenWindow> = list.into_iter().filter(|w| alive(w)).collect();
    kept.sort_by_key(|w| std::cmp::Reverse(w.at));
    kept.truncate(MAX_ENTRIES);
    kept
}

fn is_alive(entry: &HiddenWindow) -> bool {
    win32::is_alive(&WindowId {
        hwnd: entry.hwnd as isize,
        pid: entry.pid,
        tid: entry.tid,
    })
}

/// 内存 + 磁盘合并后的记录（磁盘那份是为了重启后还能唤回）
fn current() -> Vec<HiddenWindow> {
    let mut out = memory().lock().map(|g| g.clone()).unwrap_or_default();
    if let Some(path) = FILE.get() {
        for entry in load_from(path) {
            if !out
                .iter()
                .any(|w| w.hwnd == entry.hwnd && w.pid == entry.pid)
            {
                out.push(entry);
            }
        }
    }
    out
}

fn commit(list: Vec<HiddenWindow>) -> Result<(), String> {
    if let Some(path) = FILE.get() {
        save_to(path, &list)?;
    }
    if let Ok(mut guard) = memory().lock() {
        *guard = list;
    }
    Ok(())
}

/// 记下一个刚被隐藏的窗口
pub fn remember(id: WindowId, title: String) -> Result<(), String> {
    let _guard = lock().lock().map_err(|_| "隐藏记录锁已中毒".to_string())?;
    let mut list = current();
    list.retain(|w| !(w.hwnd == id.hwnd as i64 && w.pid == id.pid));
    list.push(HiddenWindow {
        hwnd: id.hwnd as i64,
        pid: id.pid,
        tid: id.tid,
        title,
        at: now_ms(),
    });
    commit(prune_with(list, is_alive))
}

/// 当前还活着的记录（新的在前）；仅在有失效条目被裁剪时才写盘
pub fn list() -> Vec<HiddenWindow> {
    let Ok(_guard) = lock().lock() else {
        return Vec::new();
    };
    let before = current();
    let kept = prune_with(before.clone(), is_alive);
    if kept != before {
        // 清理失败不影响「列出还活着的窗口」这件事本身
        let _ = commit(kept.clone());
    }
    kept
}

/// 按句柄取一条记录（不判断存活，交给调用方）
pub fn find(hwnd: i64) -> Option<HiddenWindow> {
    let _guard = lock().lock().ok()?;
    current().into_iter().find(|w| w.hwnd == hwnd)
}

/// 从记录里删掉一条（唤回成功或用户放弃后用）
pub fn forget(hwnd: i64) -> Result<(), String> {
    let _guard = lock().lock().map_err(|_| "隐藏记录锁已中毒".to_string())?;
    let mut list = current();
    list.retain(|w| w.hwnd != hwnd);
    commit(list)
}

/// 唤回成功的提示文案（两个入口共用，避免文案漂移）
pub fn restored_message(entry: &HiddenWindow) -> String {
    let title = entry.title.trim();
    if title.is_empty() {
        "已唤回窗口".to_string()
    } else {
        format!("已唤回：{title}")
    }
}

/// 这条记录是否仍指向同一个窗口（句柄没被回收给别的窗口）
pub fn alive(entry: &HiddenWindow) -> bool {
    is_alive(entry)
}

/// 最近一条仍然有效的记录（**不移除**）
///
/// 「唤回窗口」这个按钮没有参数，所以它总是作用于最近隐藏的那个。
/// 记录必须留到唤回真的成功之后再删：唤回失败时（比如目标提权被拒）
/// 删掉记录等于把那个窗口唯一的回来入口也一起丢了。
pub fn newest() -> Result<HiddenWindow, String> {
    let _guard = lock().lock().map_err(|_| "隐藏记录锁已中毒".to_string())?;
    let kept = prune_with(current(), is_alive);
    let Some(entry) = kept.first().cloned() else {
        return Err("还没有「隐藏过」的窗口可以唤回 —— 先用「隐藏窗口」收一个".into());
    };
    // 顺手把失效的兄弟记录清掉，免得下次还从它们开始试
    let _ = commit(kept);
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(hwnd: i64, at: u64) -> HiddenWindow {
        HiddenWindow {
            hwnd,
            pid: 1,
            tid: 1,
            title: format!("w{hwnd}"),
            at,
        }
    }

    /// 失效窗口（已关闭 / 句柄被回收）必须被丢掉，不能留在列表里误导用户
    #[test]
    fn prune_drops_dead_windows() {
        let kept = prune_with(vec![entry(1, 10), entry(2, 20)], |w| w.hwnd == 2);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].hwnd, 2);
    }

    /// 记录按时间倒序，且不超过上限
    #[test]
    fn prune_keeps_newest_first_and_caps_the_list() {
        let many: Vec<HiddenWindow> = (0..MAX_ENTRIES as i64 + 5)
            .map(|i| entry(i, i as u64))
            .collect();
        let kept = prune_with(many, |_| true);
        assert_eq!(kept.len(), MAX_ENTRIES);
        assert_eq!(kept[0].hwnd, MAX_ENTRIES as i64 + 4, "最新的应排在最前");
    }

    #[test]
    fn serializes_as_camel_case_round_trip() {
        let json = serde_json::to_string(&entry(42, 7)).unwrap();
        assert!(json.contains("\"hwnd\":42"), "{json}");
        assert!(json.contains("\"at\":7"), "{json}");
        let back: HiddenWindow = serde_json::from_str(&json).unwrap();
        assert_eq!(back, entry(42, 7));
    }

    /// 没有记录时「唤回」要给可操作的提示，而不是静默成功
    #[test]
    fn newest_without_history_explains_itself() {
        let err = newest().unwrap_err();
        assert!(err.contains("隐藏"), "{err}");
    }
}
