//! 脚本执行工具：Python / Node.js / PowerShell。
//!
//! 安全边界：
//! - 只执行用户在当前窗口里明确提交的代码，不自动运行磁盘上的未知脚本；
//! - 每次运行的脚本写入临时目录，完成后清理；
//! - 输出与错误各自最多保留 256 KiB，避免恶意/失控脚本撑爆 WebView；
//! - 默认超时 30 秒，可手动停止；Windows 下停止时连同派生进程一起结束。

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::process::{EofHandler, LineHandler, OutputStream, TaskManager};

const TASK_NAME: &str = "script-runner";
const MAX_CODE_BYTES: usize = 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 256 * 1024;
const MIN_TIMEOUT_MS: u64 = 5_000;
const MAX_TIMEOUT_MS: u64 = 5 * 60 * 1000;
const EOF_WAIT: Duration = Duration::from_secs(2);
const RUNTIME_PROBE_TIMEOUT: Duration = Duration::from_secs(3);

static RUN_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Language {
    Python,
    Node,
    PowerShell,
}

impl Language {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "python" => Ok(Self::Python),
            "node" => Ok(Self::Node),
            "powershell" => Ok(Self::PowerShell),
            other => Err(format!("不支持的脚本语言：{other}")),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::Node => "node",
            Self::PowerShell => "powershell",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::Node => "Node.js",
            Self::PowerShell => "PowerShell",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Python => "py",
            Self::Node => "js",
            Self::PowerShell => "ps1",
        }
    }
}

#[derive(Debug, Clone)]
struct Launcher {
    program: String,
    prefix: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub version: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptRunResult {
    pub language: String,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
    pub timed_out: bool,
    pub cancelled: bool,
    pub truncated: bool,
    pub incomplete_output: bool,
}

#[derive(Clone, Default)]
struct Captured {
    stdout: String,
    stderr: String,
    truncated: bool,
}

#[derive(Default)]
struct RunState {
    running: bool,
    cancelled: bool,
    timed_out: bool,
    started_at: Option<Instant>,
    outcome: Option<Result<ScriptRunResult, String>>,
}

#[derive(Default)]
pub struct ScriptRunner {
    tasks: TaskManager,
    state: Mutex<RunState>,
}

impl ScriptRunner {
    /// 宿主退出时回收脚本及派生进程。
    pub fn shutdown(&self) {
        self.tasks.kill_all();
        if let Ok(mut state) = self.state.lock() {
            state.running = false;
        }
    }
}

fn launcher_candidates(language: Language) -> Vec<Launcher> {
    match language {
        Language::Python => vec![
            Launcher {
                program: "python".into(),
                prefix: Vec::new(),
            },
            Launcher {
                program: "py".into(),
                prefix: vec!["-3".into()],
            },
        ],
        Language::Node => vec![Launcher {
            program: "node".into(),
            prefix: Vec::new(),
        }],
        Language::PowerShell => vec![
            Launcher {
                program: "powershell.exe".into(),
                prefix: Vec::new(),
            },
            Launcher {
                program: "pwsh.exe".into(),
                prefix: Vec::new(),
            },
        ],
    }
}

fn run_args(language: Language, launcher: &Launcher, script: &Path) -> Vec<String> {
    let path = script.to_string_lossy().to_string();
    match language {
        Language::Python => {
            let mut args = launcher.prefix.clone();
            args.push("-u".into());
            args.push(path);
            args
        }
        Language::Node => vec![path],
        Language::PowerShell => vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-ExecutionPolicy".into(),
            "Bypass".into(),
            "-File".into(),
            path,
        ],
    }
}

fn version_args(language: Language, launcher: &Launcher) -> Vec<String> {
    match language {
        Language::Python | Language::Node => {
            let mut args = launcher.prefix.clone();
            args.push("--version".into());
            args
        }
        Language::PowerShell => vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            "$PSVersionTable.PSVersion.ToString()".into(),
        ],
    }
}

fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn probe_output(program: &str, args: &[String]) -> Result<Output, String> {
    let mut child = hidden_command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动 {program}: {e}"))?;
    let deadline = Instant::now() + RUNTIME_PROBE_TIMEOUT;
    loop {
        match child
            .try_wait()
            .map_err(|e| format!("无法查询 {program} 状态: {e}"))?
        {
            Some(_) => {
                return child
                    .wait_with_output()
                    .map_err(|e| format!("无法读取 {program} 输出: {e}"));
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} 探测超时（{} 秒）",
                    program,
                    RUNTIME_PROBE_TIMEOUT.as_secs()
                ));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn first_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

fn probe_version(language: Language, launcher: &Launcher) -> Result<String, String> {
    let args = version_args(language, launcher);
    let output = probe_output(&launcher.program, &args)?;
    if !output.status.success() {
        let error = first_line(&output.stderr);
        return Err(if error.is_empty() {
            format!("{} --version 执行失败", launcher.program)
        } else {
            error
        });
    }
    let version = first_line(&output.stdout);
    Ok(if version.is_empty() {
        "可用".into()
    } else {
        version
    })
}

fn find_launcher(language: Language) -> Result<(Launcher, String), String> {
    let candidates = launcher_candidates(language);
    let results = std::thread::scope(|scope| {
        let handles = candidates
            .iter()
            .cloned()
            .map(|launcher| scope.spawn(move || probe_version(language, &launcher)))
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("运行时探测线程异常退出".into()))
            })
            .collect::<Vec<_>>()
    });
    let mut errors = Vec::new();
    for (launcher, result) in candidates.into_iter().zip(results) {
        match result {
            Ok(version) => return Ok((launcher, version)),
            Err(error) => errors.push(format!("{}: {error}", launcher.program)),
        }
    }
    Err(format!(
        "未找到可用的 {}。请安装后确认命令在 PATH 中。{}",
        language.label(),
        if errors.is_empty() {
            String::new()
        } else {
            format!("（{}）", errors.join("；"))
        }
    ))
}

fn cached_launchers() -> &'static Mutex<std::collections::HashMap<Language, Launcher>> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<Language, Launcher>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn resolve_launcher(language: Language) -> Result<Launcher, String> {
    if let Some(hit) = cached_launchers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&language)
        .cloned()
    {
        return Ok(hit);
    }
    let (launcher, _) = find_launcher(language)?;
    cached_launchers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(language, launcher.clone());
    Ok(launcher)
}

fn invalidate_launcher(language: Language) {
    cached_launchers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&language);
}

fn runtime_info(language: Language) -> RuntimeInfo {
    match find_launcher(language) {
        Ok((launcher, version)) => {
            cached_launchers()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(language, launcher);
            RuntimeInfo {
                id: language.id().into(),
                label: language.label().into(),
                available: true,
                version,
                error: String::new(),
            }
        }
        Err(error) => RuntimeInfo {
            id: language.id().into(),
            label: language.label().into(),
            available: false,
            version: String::new(),
            error,
        },
    }
}

fn temp_script_dir(run_id: u64) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    std::env::temp_dir()
        .join("kitova-scripts")
        .join(format!("{}-{run_id}-{stamp}", std::process::id()))
}

fn script_contents(language: Language, code: &str) -> String {
    if language != Language::PowerShell {
        return code.to_string();
    }
    format!(
        "[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false\n$OutputEncoding = [Console]::OutputEncoding\n{code}"
    )
}

fn write_script(path: &Path, language: Language, code: &str) -> Result<(), String> {
    let content = script_contents(language, code);
    let mut bytes = content.into_bytes();
    // Windows PowerShell 5.1 按 BOM 识别 UTF-8 脚本，否则中文注释和字符串容易乱码。
    if language == Language::PowerShell {
        bytes.splice(0..0, [0xEF, 0xBB, 0xBF]);
    }
    std::fs::write(path, bytes).map_err(|e| format!("写入临时脚本失败：{e}"))
}

fn append_capped(target: &mut String, line: &str, truncated: &mut bool) {
    if *truncated {
        return;
    }
    let needed = line.len().saturating_add(1);
    if target.len().saturating_add(needed) <= MAX_OUTPUT_BYTES {
        target.push_str(line);
        target.push('\n');
        return;
    }
    *truncated = true;
    let remaining = MAX_OUTPUT_BYTES.saturating_sub(target.len());
    if remaining == 0 {
        return;
    }
    let mut end = remaining.min(line.len());
    while end > 0 && !line.is_char_boundary(end) {
        end -= 1;
    }
    target.push_str(&line[..end]);
    if target.len() < MAX_OUTPUT_BYTES {
        target.push('\n');
    }
}

fn capture_callbacks(
    captured: Arc<Mutex<Captured>>,
    eof_tx: mpsc::Sender<OutputStream>,
) -> (LineHandler, EofHandler) {
    let on_line: LineHandler = Box::new(move |stream, line| {
        let Ok(mut captured) = captured.lock() else {
            return;
        };
        let mut truncated = captured.truncated;
        match stream {
            OutputStream::Stdout => append_capped(&mut captured.stdout, line, &mut truncated),
            OutputStream::Stderr => append_capped(&mut captured.stderr, line, &mut truncated),
        }
        captured.truncated = truncated;
    });
    let on_eof: EofHandler = Box::new(move |stream| {
        let _ = eof_tx.send(stream);
    });
    (on_line, on_eof)
}

fn kill_task(runner: &ScriptRunner) {
    if let Some(process) = runner.tasks.get(TASK_NAME) {
        process.kill_tree();
    }
}

fn run_blocking(
    app: AppHandle,
    language_id: String,
    code: String,
    timeout_ms: u64,
) -> Result<ScriptRunResult, String> {
    let language = Language::parse(&language_id)?;
    if code.trim().is_empty() {
        return Err("脚本内容不能为空".into());
    }
    if code.len() > MAX_CODE_BYTES {
        return Err("脚本内容不能超过 1 MB".into());
    }
    let timeout_ms = timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
    let runner = app.state::<ScriptRunner>();
    {
        let mut state = runner.state.lock().map_err(|_| "脚本状态锁已中毒")?;
        if state.running {
            return Err("已有脚本正在运行，请先停止或等待完成".into());
        }
        state.running = true;
        state.started_at = Some(Instant::now());
        state.outcome = None;
        state.cancelled = false;
        state.timed_out = false;
    }

    let outcome = run_blocking_inner(&runner, language, &code, timeout_ms);
    if let Ok(mut state) = runner.state.lock() {
        state.running = false;
        state.started_at = None;
        state.outcome = Some(outcome.clone());
    }
    let _ = app.emit_to(TASK_NAME, "script-runner-finished", ());
    outcome
}

fn run_blocking_inner(
    runner: &ScriptRunner,
    language: Language,
    code: &str,
    timeout_ms: u64,
) -> Result<ScriptRunResult, String> {
    let mut launcher = resolve_launcher(language)?;
    if runner
        .state
        .lock()
        .map(|state| state.cancelled)
        .unwrap_or(false)
    {
        return Ok(ScriptRunResult {
            language: language.id().into(),
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 0,
            timed_out: false,
            cancelled: true,
            truncated: false,
            incomplete_output: false,
        });
    }
    let run_id = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = temp_script_dir(run_id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let script_path = dir.join(format!("main.{}", language.extension()));

    if let Err(error) = write_script(&script_path, language, code) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(error);
    }

    let captured = Arc::new(Mutex::new(Captured::default()));
    let (eof_tx, eof_rx) = mpsc::channel();
    let (on_line, on_eof) = capture_callbacks(Arc::clone(&captured), eof_tx.clone());
    let mut args = run_args(language, &launcher, &script_path);
    let envs: &[(&str, &str)] = match language {
        Language::Python => &[("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")],
        Language::Node | Language::PowerShell => &[("NO_COLOR", "1")],
    };
    let started = Instant::now();
    if let Err(error) = runner.tasks.start_with_env(
        TASK_NAME,
        Path::new(&launcher.program),
        &args,
        &dir,
        envs,
        on_line,
        on_eof,
    ) {
        invalidate_launcher(language);
        if let Ok(fresh) = resolve_launcher(language) {
            launcher = fresh;
            args = run_args(language, &launcher, &script_path);
            let (on_line2, on_eof2) = capture_callbacks(Arc::clone(&captured), eof_tx.clone());
            if let Err(retry_err) = runner.tasks.start_with_env(
                TASK_NAME,
                Path::new(&launcher.program),
                &args,
                &dir,
                envs,
                on_line2,
                on_eof2,
            ) {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(retry_err);
            }
        } else {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
    }
    drop(eof_tx);
    let process = runner
        .tasks
        .get(TASK_NAME)
        .ok_or_else(|| "脚本进程启动后未登记".to_string())?;
    process.close_stdin();

    let exit_status;
    let mut kill_requested = false;
    loop {
        let (cancelled, timed_out) = {
            let state = runner.state.lock().map_err(|_| "脚本状态锁已中毒")?;
            (state.cancelled, state.timed_out)
        };
        if let Some(status) = process.try_wait()? {
            exit_status = Some(status);
            break;
        }
        if cancelled || timed_out {
            if !kill_requested {
                kill_task(runner);
                kill_requested = true;
            }
        } else if started.elapsed() >= Duration::from_millis(timeout_ms) {
            if let Ok(mut state) = runner.state.lock() {
                state.timed_out = true;
            }
            if !kill_requested {
                kill_task(runner);
                kill_requested = true;
            }
        }
        std::thread::sleep(Duration::from_millis(35));
    }

    runner.tasks.stop(TASK_NAME);
    let eof_deadline = Instant::now() + EOF_WAIT;
    let mut eof_count = 0usize;
    while eof_count < 2 {
        let Some(remaining) = eof_deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        match eof_rx.recv_timeout(remaining) {
            Ok(_) => eof_count += 1,
            Err(_) => break,
        }
    }

    let snapshot = captured
        .lock()
        .map(|captured| captured.clone())
        .unwrap_or_default();
    let (cancelled, timed_out) = runner
        .state
        .lock()
        .map(|state| (state.cancelled, state.timed_out))
        .unwrap_or((false, false));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(ScriptRunResult {
        language: language.id().into(),
        exit_code: exit_status.and_then(|status| status.code()),
        stdout: snapshot.stdout,
        stderr: snapshot.stderr,
        duration_ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        timed_out,
        cancelled,
        truncated: snapshot.truncated,
        incomplete_output: eof_count < 2,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSession {
    running: bool,
    elapsed_ms: u64,
    result: Option<ScriptRunResult>,
    error: Option<String>,
}

#[tauri::command]
pub fn script_session(app: AppHandle) -> Result<ScriptSession, String> {
    let runner = app.state::<ScriptRunner>();
    let state = runner.state.lock().map_err(|_| "脚本状态锁已中毒")?;
    let (result, error) = match state.outcome.as_ref() {
        Some(Ok(result)) => (Some(result.clone()), None),
        Some(Err(error)) => (None, Some(error.clone())),
        None => (None, None),
    };
    Ok(ScriptSession {
        running: state.running,
        elapsed_ms: state
            .started_at
            .map_or(0, |at| at.elapsed().as_millis() as u64),
        result,
        error,
    })
}

#[tauri::command]
pub async fn script_runtime_status() -> Vec<RuntimeInfo> {
    tauri::async_runtime::spawn_blocking(|| {
        std::thread::scope(|scope| {
            let handles = [Language::Python, Language::Node, Language::PowerShell]
                .into_iter()
                .map(|language| (language, scope.spawn(move || runtime_info(language))))
                .collect::<Vec<_>>();
            handles
                .into_iter()
                .map(|(language, handle)| {
                    handle.join().unwrap_or_else(|_| RuntimeInfo {
                        id: language.id().into(),
                        label: language.label().into(),
                        available: false,
                        version: String::new(),
                        error: "运行时状态探测线程异常退出".into(),
                    })
                })
                .collect()
        })
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn script_run(
    app: AppHandle,
    language: String,
    code: String,
    timeout_ms: u64,
) -> Result<ScriptRunResult, String> {
    tauri::async_runtime::spawn_blocking(move || run_blocking(app, language, code, timeout_ms))
        .await
        .map_err(|e| format!("脚本任务调度失败：{e}"))?
}

#[tauri::command]
pub async fn script_stop(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runner = app.state::<ScriptRunner>();
        let process = {
            let mut state = runner.state.lock().map_err(|_| "脚本状态锁已中毒")?;
            if !state.running {
                return Ok(false);
            }
            state.cancelled = true;
            runner.tasks.get(TASK_NAME)
        };
        if let Some(process) = process {
            process.kill_tree();
        }
        Ok(true)
    })
    .await
    .map_err(|e| format!("停止脚本任务失败：{e}"))?
}

const WINDOW_LABEL: &str = "script-runner";
const WINDOW_TITLE: &str = "脚本运行";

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
        tauri::WebviewUrl::App("index.html#/script-runner".into()),
    )
    .title(WINDOW_TITLE)
    .inner_size(1000.0, 720.0)
    .min_inner_size(760.0, 560.0)
    .resizable(true)
    .center()
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| format!("创建脚本运行窗口失败：{e}"))?;

    window.show().map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    Ok(())
}

pub fn open<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    ensure_window(app)?;
    Ok("已打开「脚本运行」".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Process;

    #[test]
    fn language_parser_accepts_supported_values() {
        assert_eq!(Language::parse("python").unwrap(), Language::Python);
        assert_eq!(Language::parse("node").unwrap(), Language::Node);
        assert_eq!(Language::parse("powershell").unwrap(), Language::PowerShell);
        assert!(Language::parse("bash").is_err());
    }

    #[test]
    fn extensions_match_runtime() {
        assert_eq!(Language::Python.extension(), "py");
        assert_eq!(Language::Node.extension(), "js");
        assert_eq!(Language::PowerShell.extension(), "ps1");
    }

    #[test]
    fn powershell_script_has_utf8_preamble() {
        let script = script_contents(Language::PowerShell, "Write-Output '你好'");
        assert!(script.contains("[Console]::OutputEncoding"));
        assert!(script.ends_with("Write-Output '你好'"));
    }

    #[test]
    fn output_cap_marks_truncated_without_growing() {
        let mut out = String::new();
        let mut truncated = false;
        append_capped(&mut out, &"a".repeat(MAX_OUTPUT_BYTES), &mut truncated);
        assert!(out.len() <= MAX_OUTPUT_BYTES);
        append_capped(&mut out, "tail", &mut truncated);
        assert!(truncated);
        assert!(!out.ends_with("tail"));
    }

    #[cfg(windows)]
    #[test]
    fn powershell_script_runs_and_returns_utf8_output() {
        let (launcher, _) = find_launcher(Language::PowerShell).expect("Windows 应自带 PowerShell");
        let dir = std::env::temp_dir().join(format!(
            "kitova-test-script-runner-ps-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("main.ps1");
        write_script(&script, Language::PowerShell, "Write-Output '你好，Kitova'").unwrap();

        let (line_tx, line_rx) = mpsc::channel::<(OutputStream, String)>();
        let (eof_tx, eof_rx) = mpsc::channel::<OutputStream>();
        let on_line: LineHandler = Box::new(move |stream, line| {
            let _ = line_tx.send((stream, line.to_string()));
        });
        let on_eof: EofHandler = Box::new(move |stream| {
            let _ = eof_tx.send(stream);
        });
        let args = run_args(Language::PowerShell, &launcher, &script);
        let process = Process::spawn(
            "test-script-runner-ps",
            Path::new(&launcher.program),
            &args,
            &dir,
            on_line,
            on_eof,
        )
        .unwrap();
        process.close_stdin();

        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if process.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        process.kill();

        let mut stdout = String::new();
        while let Ok((stream, line)) = line_rx.recv_timeout(Duration::from_secs(2)) {
            if stream == OutputStream::Stdout {
                stdout.push_str(&line);
                stdout.push('\n');
            }
        }
        let _ = eof_rx.recv_timeout(Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(stdout.contains("你好，Kitova"), "实际输出：{stdout:?}");
    }
}
