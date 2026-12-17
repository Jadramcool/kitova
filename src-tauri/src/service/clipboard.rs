//! 剪贴板历史：后台监听 → 入库 → 落盘 → 广播。
//!
//! 三块拼图各归其位：
//! - [`crate::platform::clipboard`]：Win32 监听（消息窗 + `WM_CLIPBOARDUPDATE`），
//!   只回答「有文本进来了、来源进程是谁」，命中黑名单时静默丢弃
//! - [`crate::store::clipboard`]：历史结构与落盘（去重 / 100KB 截断 /
//!   500 条与 8 MiB 上限 / 固定 / 类型判定）
//! - 本模块：把两者接起来，并持有**唯一的**监听器实例与内存历史
//!
//! # 生命周期
//!
//! 监听是否在跑由用户的工具箱开关决定（「剪贴板历史」是 `widget` 粒度的内置功能，
//! 关掉它就不该继续读剪贴板）。[`sync`] 是唯一的启停入口，**幂等**：读一次偏好，
//! 该停就停、该起就起，已经在跑则什么都不做。
//!
//! 来源进程黑名单（`HostConfig::clipboard_blacklist`）同理：它在起线程时被拷进
//! 平台层的 `thread_local`，没有热更新通道，所以配置一变就得重启监听 —— 变没变
//! 靠 [`State::blacklist`] 那份快照比对，没变仍然走幂等的 return。
//!
//! # 为什么同步触发不放在 `toolbox::prefs`
//!
//! `set_feature_enabled` 保存后会广播 `toolbox-changed`（见 [`crate::bus`]），
//! 这里订阅那条事件来调 [`sync`]。反过来让 `prefs.rs` 直接调本模块，就成了
//! `toolbox → service` 的依赖边；而 `service → toolbox` 早已成立（功能快捷键要执行
//! 功能，走 `toolbox::run::run`），两条加起来就是环 —— `scripts/check_deps.py`
//! 会拒绝，`docs/ARCHITECTURE.md` 也把「toolbox 不依赖 service」写成了不变量。
//!
//! # 线程纪律
//!
//! `on_text` 在**监听线程**上被调用。回调里只碰内存锁与 `emit`（线程安全）：
//! 建窗 / 碰 webview 会与主线程的事件循环互相等待，直接死锁。
//! 锁一律走 [`lock`]（中毒也继续），监听线程不能因为别人 panic 过就永久瘫痪。

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Listener, Runtime};
use tauri_plugin_clipboard_manager::ClipboardExt;

use super::Service;
use crate::platform::clipboard::{ClipSample, ClipboardWatcher};
use crate::store::clipboard::{self as clip_store, ClipboardHistory, ClipboardHistoryView};
use crate::store::config::{self as config_store, sanitize_blacklist};

/// 进程内唯一的剪贴板状态。
struct State {
    /// 内存历史（最新在前）
    history: ClipboardHistory,
    /// 当前监听器；`None` = 没在监听
    watcher: Option<ClipboardWatcher>,
    /// 正在跑的那个监听器**实际在用**的黑名单快照。
    ///
    /// 平台层把黑名单拷进监听线程的 `thread_local`，起线程时一次性定死，没有
    /// 热更新通道；所以配置一变就必须重启监听，而「变没变」只能跟这份快照比。
    blacklist: Vec<String>,
    /// 是否已经从磁盘读过一次。
    ///
    /// 一旦置位就不再读：落盘失败时内存里才是最新的那份，每次 sync 都重读
    /// 会把用户刚复制的记录悄悄退回到上一版。
    loaded: bool,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            history: ClipboardHistory::new(),
            watcher: None,
            blacklist: Vec::new(),
            loaded: false,
        })
    })
}

/// 取状态锁；**中毒也继续**。
///
/// 监听线程与命令线程共用这把锁，任一侧 panic 都会让它中毒。这里刻意不用
/// `unwrap()`：因为锁中毒就 panic，等于让剪贴板历史永久静默失效；而内层
/// 只是「历史结构 + 监听器句柄」，没有写了一半的中间态，继续用是安全的。
fn lock() -> MutexGuard<'static, State> {
    state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 首次访问时把历史从磁盘读进内存（幂等）
fn ensure_loaded_locked<R: Runtime>(state: &mut State, app: &AppHandle<R>) {
    if state.loaded {
        return;
    }
    state.history = clip_store::load(app);
    state.loaded = true;
}

/// 当前 Unix 毫秒（`copiedAt` 的单位，前端 `relativeTime` 按毫秒算）
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// 「剪贴板历史」这一项是否还在工具箱里（用户有没有把它关掉）
fn feature_enabled<R: Runtime>(app: &AppHandle<R>) -> bool {
    !crate::store::toolbox::load(app).is_disabled(
        crate::system_plugin::SYSTEM_PLUGIN_ID,
        crate::toolbox::builtin::CLIPBOARD_HISTORY,
    )
}

/// [`sync`] 该对监听器做什么。
///
/// 抽成纯函数是为了能单测：`AppHandle` 在单测里造不出来，而「什么时候该重启」
/// 恰恰是本模块最容易写错的一半 —— 写错要么起了第二个监听线程（平台层的消息窗与
/// `thread_local` 都只支持单个），要么配置改了却不生效。
#[derive(Debug, PartialEq, Eq)]
enum Plan {
    /// 配置与运行状态一致：什么都不做（幂等走的就是这条）
    Keep,
    /// 功能被关掉了：停监听
    Stop,
    /// 功能开着但没在跑：起一个
    Start,
    /// 在跑但黑名单变了：停掉旧的，用新表起一个
    Restart,
}

fn plan(enabled: bool, running: bool, current: &[String], desired: &[String]) -> Plan {
    match (enabled, running) {
        (false, true) => Plan::Stop,
        (false, false) => Plan::Keep,
        (true, false) => Plan::Start,
        (true, true) if current == desired => Plan::Keep,
        (true, true) => Plan::Restart,
    }
}

/// 按当前启用状态与黑名单起 / 停 / 重启监听。**幂等**，可以随便重复调用。
///
/// 黑名单来自宿主配置（设置页「剪贴板」分区）。它变没变由 [`State::blacklist`]
/// 那份快照比对得出：没变就是纯幂等的 return，变了才重启监听线程。
pub fn sync<R: Runtime>(app: &AppHandle<R>) {
    let enabled = feature_enabled(app);
    // 再清洗一遍：保存路径已经洗过，但 `config.json` 是用户能手改的
    let desired = sanitize_blacklist(config_store::load_config(app).clipboard_blacklist);

    let (stopping, starting) = {
        let mut st = lock();
        // 停监听之前先把历史读进内存：禁用期间窗口照样能打开、也能看到旧记录
        ensure_loaded_locked(&mut st, app);
        // 重启同样要「先停后起」：平台层单实例，新的起得来前提是旧的已经退出
        match plan(enabled, st.watcher.is_some(), &st.blacklist, &desired) {
            Plan::Keep => return,
            Plan::Stop => (st.watcher.take(), false),
            Plan::Start => (None, true),
            Plan::Restart => (st.watcher.take(), true),
        }
    };
    if let Some(watcher) = stopping {
        // 出锁再停：stop 会 join 监听线程，而那个线程可能正卡在 on_text 里等这把锁
        watcher.stop();
    }
    if !starting {
        return;
    }

    let handle = app.clone();
    let started = ClipboardWatcher::start(desired.clone(), move |sample: ClipSample| {
        on_text(&handle, sample);
    });
    match started {
        Ok(watcher) => {
            // 双重检查：本函数是命令 / 事件 / 启动三条路径的共同入口，
            // 万一并发进来两次，多出来的那个当场收掉，不留第二条监听线程
            let stale = {
                let mut st = lock();
                if st.watcher.is_none() {
                    st.watcher = Some(watcher);
                    // 快照跟着换：下次 sync 就是拿它比，不会无谓重启
                    st.blacklist = desired;
                    None
                } else {
                    Some(watcher)
                }
            };
            if let Some(stale) = stale {
                stale.stop();
            }
        }
        Err(e) => eprintln!("[Kitova] 剪贴板监听未启动：{e}"),
    }
}

fn emit_clipboard_new<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit_to(
        crate::toolbox::clipboard_window::CLIPBOARD_WINDOW_LABEL,
        crate::toolbox::clipboard_window::CLIPBOARD_EVENT_NEW,
        (),
    );
}

/// 监听线程收到一次剪贴板变化：入库 → 变了才落盘 → 广播。
///
/// 来源进程与文本一起到达，入库时一并存下；`kind` 由 store 在入库那一刻判定。
fn on_text<R: Runtime>(app: &AppHandle<R>, sample: ClipSample) {
    {
        let mut st = lock();
        // push 已经处理掉空白、与队首重复、超长截断、容量淘汰这几种情况
        if !st
            .history
            .push(&sample.text, sample.source.as_deref(), now_ms())
        {
            return;
        }
        // 落盘失败不能让监听线程崩：内存历史仍然有效，至少这个会话还能用
        if let Err(e) = clip_store::save(app, &st.history) {
            eprintln!("[Kitova] 剪贴板历史落盘失败：{e}");
        }
    }
    emit_clipboard_new(app);
}

/// 剪贴板历史服务：常驻，随宿主启动。
///
/// 启动只做两件事：历史进内存、按启用状态起监听。窗口**不在这里创建** ——
/// 它按需出现在「用户要看的」那一刻（工具箱点一下 / 按了快捷键）。
pub struct ClipboardService;

impl Service for ClipboardService {
    fn name(&self) -> &'static str {
        "剪贴板历史"
    }

    fn start(&self, app: &AppHandle) -> Result<(), String> {
        // 顺序要紧：先 load 进内存，再起监听。反过来的话，监听线程可能先收到
        // 一条文本、把「未加载」的空历史推到盘上，把旧记录冲掉
        {
            let mut st = lock();
            ensure_loaded_locked(&mut st, app);
        }

        // 工具箱开关保存后只广播 toolbox-changed（toolbox/prefs.rs），
        // 订阅它就能立刻启停，而不必让下层反向依赖本服务
        let handle = app.clone();
        let _ = app.listen(crate::bus::name::TOOLBOX_CHANGED, move |_| sync(&handle));

        sync(app);
        Ok(())
    }

    fn stop(&self, _app: &AppHandle) {
        // 出锁再停（理由同 sync）
        let watcher = { lock().watcher.take() };
        if let Some(watcher) = watcher {
            watcher.stop();
        }
    }
}

// ---------------- Tauri commands ----------------

/// 当前历史（最新在前）。窗口打开、收到 `clipboard://new` 后都走这条。
///
/// 返回的是**派生快照**（`preview` / `textBytes` 现算），完整文本留在内存与磁盘里，
/// 由 [`clipboard_history_text`] 按需取 —— 列表一次最多 500 条，全文一起传会把
/// IPC 撑到几十 MB。
#[tauri::command]
pub async fn clipboard_history_list(app: AppHandle) -> Result<ClipboardHistoryView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut st = lock();
        ensure_loaded_locked(&mut st, &app);
        st.history.snapshot()
    })
    .await
    .map_err(|e| format!("读取剪贴板历史失败：{e}"))
}

/// 按 id 取某条记录的**全文**（预览面板选中时才调）。
#[tauri::command]
pub async fn clipboard_history_text(app: AppHandle, id: u64) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut st = lock();
        ensure_loaded_locked(&mut st, &app);
        st.history
            .entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.text.clone())
            .ok_or_else(|| "这条记录已经不在历史里了（可能被新复制的内容挤出去了）".to_string())
    })
    .await
    .map_err(|e| format!("读取剪贴板内容失败：{e}"))?
}

/// 切换固定。超过固定上限时 store 返回可读错误，原样交给前端提示。
#[tauri::command]
pub async fn clipboard_history_set_pinned(
    app: AppHandle,
    id: u64,
    pinned: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        {
            let mut st = lock();
            ensure_loaded_locked(&mut st, &app);
            st.history.set_pinned(id, pinned)?;
            // 上限校验发生在改动之前：出错时内存里没有变更，不需要回滚
            clip_store::save(&app, &st.history)?;
        }
        // 固定状态影响分组（已固定 / 今天 / …），必须让窗口重新拉快照
        emit_clipboard_new(&app);
        Ok(())
    })
    .await
    .map_err(|e| format!("更新剪贴板固定状态失败：{e}"))?
}

/// 去掉所有空白字符，用于「去空格复制」。
///
/// 不用 `replace(' ', "")`：从 PDF / 聊天记录里带过来的往往还有全角空格
/// `\u{3000}`、NBSP `\u{00a0}`、制表与换行，`char::is_whitespace` 一并覆盖。
fn strip_all_whitespace(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 把某条历史写回系统剪贴板，成功后**由宿主自己关窗**（前端不调 close）。
///
/// `strip_whitespace = true` 时先把全文里的空白字符全部删掉再写回：
/// 复制 PDF / 聊天记录时经常带着换行和断行空格，用户要的是能直接粘贴的连续文本。
#[tauri::command]
pub async fn clipboard_history_copy(
    app: AppHandle,
    id: u64,
    strip_whitespace: Option<bool>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let raw = {
            let mut st = lock();
            ensure_loaded_locked(&mut st, &app);
            st.history
                .entries
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.text.clone())
                .ok_or_else(|| {
                    "这条记录已经不在历史里了（可能被新复制的内容挤出去了）".to_string()
                })?
        };
        let strip = strip_whitespace.unwrap_or(false);
        let text = if strip {
            strip_all_whitespace(&raw)
        } else {
            raw
        };
        if strip && text.is_empty() {
            return Err("这条记录去掉空格后没有内容了".to_string());
        }

        app.clipboard()
            .write_text(text)
            .map_err(|e| format!("写入剪贴板失败：{e}"))?;

        crate::toolbox::clipboard_window::close_clipboard_window(&app);
        emit_clipboard_new(&app);
        Ok(())
    })
    .await
    .map_err(|e| format!("复制剪贴板历史失败：{e}"))?
}

/// 删除一条历史
#[tauri::command]
pub async fn clipboard_history_remove(app: AppHandle, id: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        {
            let mut st = lock();
            ensure_loaded_locked(&mut st, &app);
            let removed = st
                .history
                .entries
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.text.clone());
            if !st.history.remove(id) {
                // 已被新复制的内容挤出历史 / 前端列表过期：不是错误，也无变化可广播
                return Ok(());
            }
            clip_store::save(&app, &st.history)?;
            // 删掉的正是「上次入库的那条」时，让监听器忘掉这段文本：用户再复制一模一样的内容
            // 属于新的一次复制，要重新入库。序列号不动，所以迟到的重复通知仍然进不来。
            if let (Some(text), Some(watcher)) = (removed, st.watcher.as_ref()) {
                watcher.forget_text(&text);
            }
        }
        emit_clipboard_new(&app);
        Ok(())
    })
    .await
    .map_err(|e| format!("删除剪贴板历史失败：{e}"))?
}

/// 清空历史，返回**删除的条数**（前端据此更新确认条里的计数）。
///
/// `include_pinned = false` 只清未固定项：用户固定下来的就是不想被一次误操作
/// 带走的内容。只有真正被删掉的文本才需要通知监听器「忘记它的去重状态」，
/// 保留下来的固定项不能忘 —— 否则同一段内容会被重复通知重新写回一条。
#[tauri::command]
pub async fn clipboard_history_clear(app: AppHandle, include_pinned: bool) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let removed;
        {
            let mut st = lock();
            ensure_loaded_locked(&mut st, &app);
            let forgotten: Vec<String> = st
                .history
                .entries
                .iter()
                .filter(|e| include_pinned || !e.pinned)
                .map(|e| e.text.clone())
                .collect();
            removed = st.history.clear(include_pinned);
            clip_store::save(&app, &st.history)?;
            if let Some(watcher) = st.watcher.as_ref() {
                for text in &forgotten {
                    watcher.forget_text(text);
                }
            }
        }
        emit_clipboard_new(&app);
        // 上限是 MAX_ENTRIES 条，u32 绰绰有余
        Ok(removed as u32)
    })
    .await
    .map_err(|e| format!("清空剪贴板历史失败：{e}"))?
}

/// Esc / 关闭按钮：关闭窗口（窗口还没建过就是无事可做，不报错）
#[tauri::command]
pub fn close_clipboard_window(app: AppHandle) {
    crate::toolbox::clipboard_window::close_clipboard_window(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 事件名是与前端的**字面量契约**（`src/lib/clipboard.ts` 的
    /// `CLIPBOARD_EVENT_NEW`）：改一边而另一边没跟上，症状是「历史变了但列表不动」，
    /// 没有任何编译或运行时报错。用测试钉住。
    #[test]
    fn event_name_matches_frontend_contract() {
        assert_eq!(
            crate::toolbox::clipboard_window::CLIPBOARD_EVENT_NEW,
            "clipboard://new"
        );
    }

    /// `copiedAt` 是 Unix 毫秒（前端 relativeTime 按毫秒折算），不能被写成秒
    #[test]
    fn now_is_epoch_millis() {
        // 2020-01-01 的毫秒值：秒级时间戳会远小于它
        assert!(now_ms() > 1_577_836_800_000);
    }

    /// 去空格复制：半角 / 全角空格、NBSP、制表、换行都要删掉，正常字符原样保留
    #[test]
    fn strip_all_whitespace_removes_spaces_breaks_and_full_width_blank() {
        assert_eq!(strip_all_whitespace(" a b\tc\r\nd "), "abcd");
        assert_eq!(
            strip_all_whitespace("中文 内容\u{3000}下一行\n"),
            "中文内容下一行"
        );
        assert_eq!(strip_all_whitespace("a\u{00a0}b"), "ab");
        assert_eq!(strip_all_whitespace(" \t\r\n\u{3000}"), "");
        assert_eq!(strip_all_whitespace("abc"), "abc");
    }

    /// 锁中毒不得瘫痪监听线程：这是 [`lock`] 不用 `unwrap()` 的直接理由。
    #[test]
    fn lock_survives_poisoning() {
        // 别的测试可能先中毒过锁，所以这里只要求「至少有一次中毒」，不假设起点
        let _ = std::thread::spawn(|| {
            let _guard = state().lock().expect("首次取锁应当成功");
            panic!("故意让锁中毒");
        })
        .join();

        assert!(
            state().lock().is_err(),
            "前提：有线程 panic 过之后锁应当处于中毒状态"
        );
        // 关键断言：中毒之后仍然拿得到锁（拿不到就等于后台监听永久失效）
        drop(lock());
    }

    // ---------- 起停 / 重启判定（AppHandle 造不出来，只测这一半纯逻辑） ----------

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    /// 幂等性：已经在跑且黑名单一个字都没变 → 什么都不做
    /// （写错这一条就是起第二个监听线程，而平台层只支持单实例）
    #[test]
    fn identical_blacklist_keeps_the_running_watcher() {
        let list = names(&["keepass.exe"]);
        assert_eq!(plan(true, true, &list, &list), Plan::Keep);
        // 默认配置两边都是空表，同样算「没变」
        assert_eq!(plan(true, true, &[], &[]), Plan::Keep);
    }

    /// 黑名单变了必须重启：平台层把黑名单拷进 thread_local，没有热更新通道
    #[test]
    fn changed_blacklist_restarts_the_watcher() {
        assert_eq!(
            plan(true, true, &[], &names(&["keepass.exe"])),
            Plan::Restart
        );
        assert_eq!(
            plan(true, true, &names(&["keepass.exe"]), &[]),
            Plan::Restart
        );
        assert_eq!(
            plan(true, true, &names(&["keepass"]), &names(&["keepass.exe"])),
            Plan::Restart,
            "字面不同就重启；\".exe 可省\"的等价折叠是平台层匹配的事，不在这里猜"
        );
    }

    /// 关掉功能立刻停；本来就没跑则无事可做（不留后台线程，也不看黑名单）
    #[test]
    fn disabled_feature_never_starts_a_watcher() {
        assert_eq!(plan(false, false, &[], &[]), Plan::Keep);
        assert_eq!(plan(false, true, &[], &[]), Plan::Stop);
        assert_eq!(
            plan(false, true, &names(&["keepass"]), &names(&["chrome"])),
            Plan::Stop,
            "禁用优先：配置变了也不重启，直接停"
        );
    }

    /// 开着但没在跑（首次启动 / 上次启动失败）→ 起一个，与黑名单内容无关
    #[test]
    fn enabled_without_watcher_starts_one() {
        assert_eq!(plan(true, false, &[], &names(&["keepass"])), Plan::Start);
        assert_eq!(plan(true, false, &names(&["keepass"]), &[]), Plan::Start);
    }
}
