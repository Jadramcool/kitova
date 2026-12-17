//! 计时器：番茄钟 / 倒计时 / 秒表。
//!
//! 倒计时与番茄钟的“到点提醒”不能交给隐藏后的 WebView 定时器：Chromium 会节流，
//! 窗口销毁后还会直接丢失。因此页面只负责展示，真正到期判断放在宿主后台线程，
//! 到点后发 Windows 通知并广播 `timer://finished`。
//!
//! 秒表不需要系统提醒，完全在前端计时；本模块只持久化一个即将到期的倒计时，
//! 宿主重启后仍能恢复提醒。

use serde::{Deserialize, Serialize};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;

use crate::store::atomic;

pub const EVENT_FINISHED: &str = "timer://finished";
pub const WINDOW_LABEL: &str = "timer";
const WINDOW_TITLE: &str = "计时器";
const WINDOW_WIDTH: f64 = 860.0;
const WINDOW_HEIGHT: f64 = 620.0;
const WINDOW_MIN_WIDTH: f64 = 640.0;
const WINDOW_MIN_HEIGHT: f64 = 480.0;
const STORE_VERSION: u32 = 1;
const MAX_DURATION_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_TITLE_CHARS: usize = 80;
const MAX_BODY_CHARS: usize = 240;

const KIND_POMODORO_WORK: &str = "pomodoro-work";
const KIND_POMODORO_SHORT: &str = "pomodoro-short-break";
const KIND_POMODORO_LONG: &str = "pomodoro-long-break";
const KIND_COUNTDOWN: &str = "countdown";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerSchedule {
    pub revision: u64,
    pub kind: String,
    pub duration_ms: u64,
    pub total_duration_ms: u64,
    pub due_at_ms: u64,
    pub title: String,
    pub body: String,
    #[serde(default = "notify_default")]
    pub notify: bool,
    #[serde(default)]
    pub cycle: Option<PomodoroCycle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PomodoroCycle {
    work_minutes: u32,
    short_break_minutes: u32,
    long_break_minutes: u32,
    long_break_interval: u32,
    completed: u32,
}

impl TimerSchedule {
    fn following_phase(&self, now: u64) -> Option<Self> {
        let mut cycle = self.cycle.clone()?;
        let (kind, minutes, title, body) = match self.kind.as_str() {
            KIND_POMODORO_WORK => {
                cycle.completed = cycle.completed.saturating_add(1);
                if cycle
                    .completed
                    .is_multiple_of(cycle.long_break_interval.clamp(2, 12))
                {
                    (
                        KIND_POMODORO_LONG,
                        cycle.long_break_minutes.clamp(1, 120),
                        "长休息结束",
                        "长休息结束，准备进入新的番茄周期。",
                    )
                } else {
                    (
                        KIND_POMODORO_SHORT,
                        cycle.short_break_minutes.clamp(1, 60),
                        "短休息结束",
                        "短休息结束，可以开始下一轮专注了。",
                    )
                }
            }
            KIND_POMODORO_SHORT | KIND_POMODORO_LONG => (
                KIND_POMODORO_WORK,
                cycle.work_minutes.clamp(1, 180),
                "番茄钟 · 专注结束",
                "这一轮专注完成了，起来活动一下。",
            ),
            _ => return None,
        };
        let duration_ms = u64::from(minutes) * 60_000;
        Some(Self {
            revision: next_revision(self.revision),
            kind: kind.into(),
            duration_ms,
            total_duration_ms: duration_ms,
            due_at_ms: now.saturating_add(duration_ms),
            title: title.into(),
            body: body.into(),
            notify: self.notify,
            cycle: Some(cycle),
        })
    }
}

fn notify_default() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerFinished {
    pub revision: u64,
    pub kind: String,
    pub due_at_ms: u64,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Default)]
struct TimerRuntime {
    revision: u64,
    active: Option<TimerSchedule>,
    stopped: bool,
}

/// Tauri 管理的计时器状态。`Condvar` 让新建 / 取消计划能立刻唤醒后台线程，
/// 不必用短轮询占 CPU。
#[derive(Debug, Default)]
pub struct TimerService {
    runtime: Mutex<TimerRuntime>,
    changed: Condvar,
    write: Mutex<()>,
}

impl TimerService {
    fn persist(&self, path: &std::path::Path) -> Result<(), String> {
        let _write_guard = self.write.lock().unwrap_or_else(|error| error.into_inner());
        let active = {
            let runtime = self
                .runtime
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            runtime.active.clone()
        };
        save_to(path, active.as_ref())
    }

    pub fn shutdown(&self) {
        let mut runtime = self
            .runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        runtime.stopped = true;
        self.changed.notify_all();
    }
}

fn next_revision(current: u64) -> u64 {
    current.wrapping_add(1).max(1)
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct TimerFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    active: Option<TimerSchedule>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn timer_file<R: Runtime>(app: &AppHandle<R>) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("timer-schedule.json"))
}

fn validate_schedule(mut schedule: TimerSchedule) -> Result<TimerSchedule, String> {
    const KINDS: [&str; 4] = [
        KIND_POMODORO_WORK,
        KIND_POMODORO_SHORT,
        KIND_POMODORO_LONG,
        KIND_COUNTDOWN,
    ];
    if !KINDS.contains(&schedule.kind.as_str()) {
        return Err(format!("未知的计时器类型：{}", schedule.kind));
    }
    if schedule.duration_ms == 0 || schedule.duration_ms > MAX_DURATION_MS {
        return Err("计时时长必须在 1 秒到 24 小时之间".into());
    }
    if schedule.total_duration_ms == 0
        || schedule.total_duration_ms > MAX_DURATION_MS
        || schedule.total_duration_ms < schedule.duration_ms
    {
        return Err("计时器总时长无效".into());
    }
    if schedule.due_at_ms == 0 {
        return Err("计时器到期时间无效".into());
    }
    if schedule.title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!("计时器标题不能超过 {MAX_TITLE_CHARS} 个字符"));
    }
    if schedule.body.chars().count() > MAX_BODY_CHARS {
        return Err(format!("计时器提醒内容不能超过 {MAX_BODY_CHARS} 个字符"));
    }
    schedule.title = schedule.title.trim().to_string();
    schedule.body = schedule.body.trim().to_string();
    if schedule.title.is_empty() {
        schedule.title = WINDOW_TITLE.into();
    }
    Ok(schedule)
}

fn load_from(path: &std::path::Path) -> Option<TimerSchedule> {
    let text = std::fs::read_to_string(path).ok()?;
    let file = serde_json::from_str::<TimerFile>(&text).ok()?;
    if file.version != 0 && file.version != STORE_VERSION {
        return None;
    }
    file.active.and_then(|s| validate_schedule(s).ok())
}

fn save_to(path: &std::path::Path, active: Option<&TimerSchedule>) -> Result<(), String> {
    let file = TimerFile {
        version: STORE_VERSION,
        active: active.cloned(),
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    atomic::write(path, text).map_err(|e| format!("保存计时器状态失败：{e}"))
}

fn read_active<R: Runtime>(app: &AppHandle<R>) -> Option<TimerSchedule> {
    let service = app.state::<TimerService>();
    let runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
    runtime.active.clone()
}

#[tauri::command]
pub fn timer_get_schedule(app: AppHandle) -> Option<TimerSchedule> {
    read_active(&app)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn timer_schedule(
    app: AppHandle,
    kind: String,
    duration_ms: u64,
    total_duration_ms: u64,
    title: String,
    body: String,
    notify: bool,
    cycle: Option<PomodoroCycle>,
) -> Result<TimerSchedule, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<TimerService>();
        let path = timer_file(&app)?;
        let (schedule, prev_revision, prev_active) = {
            let mut runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let prev_revision = runtime.revision;
            let prev_active = runtime.active.clone();
            let revision = next_revision(runtime.revision);
            let schedule = validate_schedule(TimerSchedule {
                revision,
                kind,
                duration_ms,
                total_duration_ms,
                due_at_ms: now_ms().saturating_add(duration_ms),
                title,
                body,
                notify,
                cycle,
            })?;
            runtime.revision = revision;
            runtime.active = Some(schedule.clone());
            (schedule, prev_revision, prev_active)
        };
        if let Err(error) = service.persist(&path) {
            let mut runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
            if runtime.revision == schedule.revision {
                runtime.revision = prev_revision;
                runtime.active = prev_active;
            }
            return Err(error);
        }
        service.changed.notify_all();
        Ok(schedule)
    })
    .await
    .map_err(|error| format!("保存计时器计划任务失败：{error}"))?
}

#[tauri::command]
pub async fn timer_cancel(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<TimerService>();
        let path = timer_file(&app)?;
        let (had_active, new_revision, prev_revision, prev_active) = {
            let mut runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let prev_revision = runtime.revision;
            let prev_active = runtime.active.clone();
            let had_active = prev_active.is_some();
            let new_revision = next_revision(runtime.revision);
            runtime.revision = new_revision;
            runtime.active = None;
            (had_active, new_revision, prev_revision, prev_active)
        };
        if let Err(error) = service.persist(&path) {
            let mut runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
            if runtime.revision == new_revision {
                runtime.revision = prev_revision;
                runtime.active = prev_active;
            }
            return Err(error);
        }
        service.changed.notify_all();
        Ok(had_active)
    })
    .await
    .map_err(|error| format!("取消计时器任务失败：{error}"))?
}

fn notify_finished<R: Runtime>(app: &AppHandle<R>, schedule: &TimerSchedule) {
    if schedule.notify {
        if let Err(e) = app
            .notification()
            .builder()
            .title(&schedule.title)
            .body(&schedule.body)
            .show()
        {
            eprintln!("[Kitova] 计时器系统通知发送失败: {e}");
        }
    }
    crate::bus::emit(
        app,
        EVENT_FINISHED,
        TimerFinished {
            revision: schedule.revision,
            kind: schedule.kind.clone(),
            due_at_ms: schedule.due_at_ms,
            title: schedule.title.clone(),
            body: schedule.body.clone(),
        },
    );
}

/// 在 setup 中启动。先恢复磁盘上的计划：未到期继续等待，已到期则立即补发通知。
pub fn start<R: Runtime>(app: AppHandle<R>) {
    let restored = timer_file(&app).ok().and_then(|path| load_from(&path));
    {
        let service = app.state::<TimerService>();
        let mut runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(schedule) = restored {
            runtime.revision = runtime.revision.max(schedule.revision);
            runtime.active = Some(schedule);
        }
    }

    std::thread::spawn(move || loop {
        if crate::shutdown::is_shutting_down() {
            return;
        }

        let service = app.state::<TimerService>();
        let finished = {
            let mut runtime = service.runtime.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if runtime.stopped || crate::shutdown::is_shutting_down() {
                    return;
                }
                let Some(active) = runtime.active.as_ref() else {
                    runtime = service
                        .changed
                        .wait(runtime)
                        .unwrap_or_else(|e| e.into_inner());
                    continue;
                };
                let remaining = active.due_at_ms.saturating_sub(now_ms());
                if remaining == 0 {
                    let finished = runtime.active.take().expect("active checked above");
                    runtime.active = finished.following_phase(now_ms());
                    if let Some(next) = &runtime.active {
                        runtime.revision = next.revision;
                    }
                    break Some(finished);
                }
                let wait = Duration::from_millis(remaining.min(5_000));
                let (next, _) = service
                    .changed
                    .wait_timeout(runtime, wait)
                    .unwrap_or_else(|e| e.into_inner());
                runtime = next;
            }
        };

        if let Some(schedule) = finished {
            if let Ok(path) = timer_file(&app) {
                if let Err(e) = service.persist(&path) {
                    eprintln!("[Kitova] 保存到期后的计时器状态失败: {e}");
                }
            }
            notify_finished(&app, &schedule);
        }
    });
}

fn window_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn ensure_window<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let _guard = window_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        if window.is_minimized().unwrap_or(false) {
            window.unminimize().map_err(|e| e.to_string())?;
        }
        window.show().map_err(|e| e.to_string())?;
        let _ = window.set_focus();
        return Ok(());
    }

    let window = tauri::WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/timer".into()),
    )
    .title(WINDOW_TITLE)
    .inner_size(WINDOW_WIDTH, WINDOW_HEIGHT)
    .min_inner_size(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT)
    .resizable(true)
    .center()
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| format!("创建计时器窗口失败：{e}"))?;

    window.show().map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    Ok(())
}

pub fn open<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    ensure_window(app)?;
    Ok("已打开「计时器」".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(kind: &str, duration_ms: u64) -> TimerSchedule {
        TimerSchedule {
            revision: 7,
            kind: kind.into(),
            duration_ms,
            total_duration_ms: duration_ms,
            due_at_ms: now_ms() + duration_ms,
            title: "提醒".into(),
            body: "完成".into(),
            notify: true,
            cycle: None,
        }
    }

    #[test]
    fn pomodoro_continues_without_a_window() {
        let mut work = sample(KIND_POMODORO_WORK, 1000);
        assert!(work.following_phase(100).is_none());
        work.cycle = Some(PomodoroCycle {
            work_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            long_break_interval: 4,
            completed: 3,
        });
        let rest = work.following_phase(100).unwrap();
        assert_eq!(rest.kind, KIND_POMODORO_LONG);
        assert_eq!(rest.due_at_ms, 900_100);
        assert_eq!(rest.revision, 8);
        let next = rest.following_phase(rest.due_at_ms).unwrap();
        assert_eq!(next.kind, KIND_POMODORO_WORK);
        assert_eq!(next.cycle.as_ref().unwrap().completed, 4);
        assert_eq!(
            next.following_phase(next.due_at_ms).unwrap().kind,
            KIND_POMODORO_SHORT
        );
    }

    #[test]
    fn schedule_validation_accepts_supported_kinds_and_bounds() {
        assert!(validate_schedule(sample(KIND_COUNTDOWN, 1_000)).is_ok());
        assert!(validate_schedule(sample(KIND_POMODORO_WORK, MAX_DURATION_MS)).is_ok());
        assert!(validate_schedule(sample("unknown", 1_000)).is_err());
        assert!(validate_schedule(sample(KIND_COUNTDOWN, 0)).is_err());
        assert!(validate_schedule(sample(KIND_COUNTDOWN, MAX_DURATION_MS + 1)).is_err());
    }

    #[test]
    fn schedule_roundtrip_preserves_notification_intent() {
        let dir = std::env::temp_dir().join("kitova-test-timer");
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("timer-schedule.json");
        let schedule = sample(KIND_POMODORO_SHORT, 5_000);
        save_to(&file, Some(&schedule)).unwrap();
        let loaded = load_from(&file).expect("should load");
        assert_eq!(loaded.kind, KIND_POMODORO_SHORT);
        assert_eq!(loaded.duration_ms, 5_000);
        assert!(loaded.notify);
        save_to(&file, None).unwrap();
        assert!(load_from(&file).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_title_falls_back_to_window_title() {
        let mut schedule = sample(KIND_COUNTDOWN, 1_000);
        schedule.title = "   ".into();
        assert_eq!(validate_schedule(schedule).unwrap().title, WINDOW_TITLE);
    }

    #[test]
    fn revisions_wrap_to_one_instead_of_zero() {
        assert_eq!(next_revision(u64::MAX), 1);
        assert_eq!(next_revision(0), 1);
        assert_eq!(next_revision(41), 42);
    }
}
