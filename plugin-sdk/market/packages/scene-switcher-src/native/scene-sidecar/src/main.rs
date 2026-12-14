//! 场景切换插件原生 sidecar。
//!
//! 职责：列出运行中的进程、按配置启动 / 关闭应用。安全边界：
//! - 系统关键进程与宿主自身在底层硬编码保护，不接受任意命令执行；
//! - 关闭采用两阶段：先向进程窗口发送 `WM_CLOSE`，等待宽限期后仅在显式
//!   `force` 时才强制结束；
//! - 启动使用脱离进程树的标志，避免关闭插件窗口时把用户刚启动的软件连带杀掉；
//! - 关闭前记录可执行路径与参数，支持一键恢复最近关闭的进程。

use std::collections::HashSet;
use std::io::{self, BufRead, Read, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sysinfo::{Pid, ProcessesToUpdate, System};

const PROTECTED_NAMES: &[&str] = &[
    "system",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "winlogon.exe",
    "dwm.exe",
    "svchost.exe",
    "explorer.exe",
    "registry",
    "kitova.exe",
    "scene-sidecar.exe",
    "scene-sidecar",
];

#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--launch-helper") {
        if let Err(error) = launch_helper() {
            eprintln!("[scene-sidecar] 启动助手失败: {error}");
            std::process::exit(1);
        }
        return;
    }
    serve();
}

/// 短命启动助手：由主 sidecar 拉起，负责创建真正要启动的进程后立即退出。
///
/// 这样目标进程的父进程是即将退出的助手，而不是长期存活的 sidecar；
/// 宿主回收 sidecar 时执行 `taskkill /T` 不会再顺着进程树把用户软件一起杀掉。
fn launch_helper() -> Result<(), String> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| format!("读取启动参数失败: {error}"))?;
    let payload: Value =
        serde_json::from_str(&input).map_err(|error| format!("解析启动参数失败: {error}"))?;
    let path = payload
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if path.is_empty() {
        return Err("缺少程序路径".to_string());
    }
    let args = string_array(payload.get("args"));
    let cwd = payload.get("cwd").and_then(Value::as_str);
    let child = spawn_target(path, &args, cwd)?;
    let _ = writeln!(io::stdout(), "{}", child.id());
    Ok(())
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn spawn_target(
    path: &str,
    args: &[String],
    cwd: Option<&str>,
) -> Result<std::process::Child, String> {
    let build = || {
        let mut command = Command::new(path);
        command.args(args);
        if let Some(dir) = cwd {
            if !dir.trim().is_empty() {
                command.current_dir(dir);
            }
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = build();
        command.creation_flags(
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB,
        );
        match command.spawn() {
            Ok(child) => Ok(child),
            Err(_) => {
                let mut retry = build();
                retry.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
                retry.spawn().map_err(|error| format!("启动失败: {error}"))
            }
        }
    }
    #[cfg(not(windows))]
    {
        build()
            .spawn()
            .map_err(|error| format!("启动失败: {error}"))
    }
}

fn spawn_detached(path: &str, args: &[String], cwd: Option<&str>) -> Result<u32, String> {
    let payload = serde_json::to_vec(&json!({
        "path": path,
        "args": args,
        "cwd": cwd,
    }))
    .map_err(|error| format!("序列化启动参数失败: {error}"))?;
    let current = std::env::current_exe().map_err(|error| format!("定位 sidecar 失败: {error}"))?;
    let mut command = Command::new(current);
    command
        .arg("--launch-helper")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut helper = command
        .spawn()
        .map_err(|error| format!("启动助手失败: {error}"))?;
    if let Some(mut stdin) = helper.stdin.take() {
        stdin
            .write_all(&payload)
            .map_err(|error| format!("写入启动参数失败: {error}"))?;
    }
    let output = helper
        .wait_with_output()
        .map_err(|error| format!("等待启动助手失败: {error}"))?;
    if !output.status.success() {
        return Err("启动助手异常退出".to_string());
    }
    let pid = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap_or(0);
    if pid == 0 {
        return Err("启动助手没有返回进程 ID".to_string());
    }
    Ok(pid)
}

fn serve() {
    eprintln!("[scene-sidecar] 已启动，等待 JSON-RPC 请求…");
    let stdin = io::stdin();
    let stdout = Arc::new(Mutex::new(io::stdout()));
    let mut workers = Vec::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let stdout = Arc::clone(&stdout);
        workers.push(std::thread::spawn(move || {
            let Some(response) = handle_line(&line) else {
                return;
            };
            let mut out = stdout
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = writeln!(out, "{response}");
            let _ = out.flush();
        }));
    }
    for worker in workers {
        let _ = worker.join();
    }
}

fn handle_line(line: &str) -> Option<String> {
    let request: Value = serde_json::from_str(line).ok()?;
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let response = match dispatch(method, params) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": message }
        }),
    };
    Some(response.to_string())
}

fn dispatch(method: &str, params: Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!("pong")),
        "scene_list_processes" => list_processes(),
        "scene_execute_plan" => execute_plan(params),
        "scene_restore_processes" => restore_processes(params),
        other => Err(format!("method not found: {other}")),
    }
}

fn normalize_path(value: &str) -> String {
    let trimmed = value
        .trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    trimmed
}

fn target_is_path(target_norm: &str) -> bool {
    target_norm.contains('\\') || target_norm.contains(':')
}

fn file_name_lower(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

fn is_protected_process(name: &str, pid: u32, self_pid: u32, parent_pid: Option<u32>) -> bool {
    if pid == self_pid || Some(pid) == parent_pid {
        return true;
    }
    let lower = name.to_lowercase();
    PROTECTED_NAMES.contains(&lower.as_str())
}

#[derive(Debug, Clone)]
struct ProcessMatch {
    pid: u32,
    name: String,
    exe: String,
    args: Vec<String>,
}

fn snapshot_system() -> Result<System, String> {
    let mut system = System::new().map_err(|error| format!("初始化进程列表失败: {error}"))?;
    system.refresh_processes(ProcessesToUpdate::All, true);
    Ok(system)
}

fn current_process_relation(system: &System) -> (u32, Option<u32>) {
    let self_pid = std::process::id();
    let parent = system
        .process(Pid::from_u32(self_pid))
        .and_then(|process| process.parent())
        .map(|pid| pid.as_u32());
    (self_pid, parent)
}

fn find_matches(system: &System, target: &str) -> Vec<ProcessMatch> {
    let target_norm = normalize_path(target);
    if target_norm.is_empty() {
        return Vec::new();
    }
    let target_by_path = target_is_path(&target_norm);
    let mut matches = Vec::new();
    for (pid, process) in system.processes() {
        let exe = process
            .exe()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        let matched = if target_by_path {
            !exe.is_empty() && normalize_path(&exe) == target_norm
        } else {
            file_name_lower(&process.name().to_string_lossy()) == target_norm
        };
        if !matched {
            continue;
        }
        let mut args: Vec<String> = process
            .cmd()
            .iter()
            .skip(1)
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        if args.is_empty() {
            args = Vec::new();
        }
        matches.push(ProcessMatch {
            pid: pid.as_u32(),
            name: process.name().to_string_lossy().to_string(),
            exe,
            args,
        });
    }
    matches
}

fn process_alive(system: &System, pid: u32) -> bool {
    system.process(Pid::from_u32(pid)).is_some()
}

fn list_processes() -> Result<Value, String> {
    let system = snapshot_system()?;
    let (self_pid, parent_pid) = current_process_relation(&system);
    let mut items: Vec<Value> = system
        .processes()
        .iter()
        .map(|(pid, process)| {
            let name = process.name().to_string_lossy().to_string();
            let exe = process
                .exe()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default();
            let pid = pid.as_u32();
            json!({
                "pid": pid,
                "name": name,
                "path": exe,
                "protected": is_protected_process(&name, pid, self_pid, parent_pid),
            })
        })
        .collect();
    items.sort_by(|left, right| {
        let left_name = left["name"].as_str().unwrap_or_default().to_lowercase();
        let right_name = right["name"].as_str().unwrap_or_default().to_lowercase();
        left_name
            .cmp(&right_name)
            .then_with(|| left["pid"].as_u64().cmp(&right["pid"].as_u64()))
    });
    items.truncate(800);
    Ok(json!({ "processes": items }))
}

#[cfg(windows)]
fn send_close_to_pid(pid: u32) -> usize {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    struct Context {
        pid: u32,
        sent: usize,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> i32 {
        let context = &mut *(lparam as *mut Context);
        let mut window_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut window_pid);
            if window_pid == context.pid {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                context.sent += 1;
            }
        }
        1
    }

    let mut context = Context { pid, sent: 0 };
    unsafe {
        EnumWindows(Some(callback), &mut context as *mut Context as LPARAM);
    }
    context.sent
}

#[cfg(not(windows))]
fn send_close_to_pid(_pid: u32) -> usize {
    0
}

fn wait_for_exit(pids: &[u32], grace_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(grace_ms);
    loop {
        let Ok(system) = snapshot_system() else {
            return false;
        };
        if pids.iter().all(|pid| !process_alive(&system, *pid)) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn terminate_pids(pids: &[u32]) -> usize {
    let Ok(system) = snapshot_system() else {
        return 0;
    };
    let mut killed = 0;
    for pid in pids {
        if let Some(process) = system.process(Pid::from_u32(*pid)) {
            if process.kill() {
                killed += 1;
            }
        }
    }
    killed
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn execute_plan(params: Value) -> Result<Value, String> {
    let grace_ms = params
        .get("graceMs")
        .and_then(Value::as_u64)
        .unwrap_or(3000)
        .clamp(500, 15000);
    let system = snapshot_system()?;
    let (self_pid, parent_pid) = current_process_relation(&system);

    let mut closed_report: Vec<Value> = Vec::new();
    let mut restorable: Vec<Value> = Vec::new();

    for item in params
        .get("close")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let force = item.get("force").and_then(Value::as_bool).unwrap_or(false);
        if path.is_empty() {
            closed_report
                .push(json!({ "path": path, "status": "failed", "message": "缺少进程路径" }));
            continue;
        }

        let matches = find_matches(&system, &path);
        if matches.is_empty() {
            closed_report.push(json!({ "path": path, "status": "not-running" }));
            continue;
        }
        if matches
            .iter()
            .any(|entry| is_protected_process(&entry.name, entry.pid, self_pid, parent_pid))
        {
            closed_report.push(json!({
                "path": path,
                "status": "protected",
                "message": "该进程受系统或宿主保护，已跳过",
            }));
            continue;
        }

        let pids: Vec<u32> = matches.iter().map(|entry| entry.pid).collect();
        let mut close_messages = 0usize;
        for pid in &pids {
            close_messages += send_close_to_pid(*pid);
        }
        let mut exited = wait_for_exit(&pids, grace_ms);
        let mut status = if exited { "closed" } else { "still-running" };
        if !exited && force {
            let _ = terminate_pids(&pids);
            exited = wait_for_exit(&pids, 1000);
            status = if exited { "terminated" } else { "failed" };
        }
        let mut restorable_entries = Vec::new();
        for entry in &matches {
            if entry.exe.is_empty() {
                continue;
            }
            restorable_entries.push(json!({ "path": entry.exe, "args": entry.args }));
            restorable.push(json!({ "path": entry.exe, "args": entry.args }));
        }
        closed_report.push(json!({
            "path": path,
            "status": status,
            "pids": pids,
            "windowsNotified": close_messages,
            "restorable": restorable_entries,
        }));
    }

    let mut launched_report: Vec<Value> = Vec::new();
    let mut seen_launch: HashSet<String> = HashSet::new();
    for item in params
        .get("launch")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if path.is_empty() {
            launched_report
                .push(json!({ "path": path, "status": "failed", "message": "缺少程序路径" }));
            continue;
        }
        let key = normalize_path(&path);
        if !seen_launch.insert(key.clone()) {
            launched_report
                .push(json!({ "path": path, "status": "skipped", "message": "计划中重复" }));
            continue;
        }
        let args = string_array(item.get("args"));
        let cwd = item.get("cwd").and_then(Value::as_str);
        let delay_ms = item
            .get("delayMs")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(10_000);
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        let running = find_matches(&snapshot_system()?, &path);
        if !running.is_empty() {
            launched_report
                .push(json!({ "path": path, "status": "skipped", "message": "已在运行" }));
            continue;
        }
        match spawn_detached(&path, &args, cwd) {
            Ok(pid) => {
                launched_report.push(json!({ "path": path, "pid": pid, "status": "started" }))
            }
            Err(message) => launched_report
                .push(json!({ "path": path, "status": "failed", "message": message })),
        }
    }

    let ok = closed_report
        .iter()
        .all(|entry| !matches!(entry["status"].as_str(), Some("failed") | Some("protected")))
        && launched_report
            .iter()
            .all(|entry| entry["status"].as_str() != Some("failed"));

    Ok(json!({
        "ok": ok,
        "closed": closed_report,
        "launched": launched_report,
        "restorable": restorable,
    }))
}

fn restore_processes(params: Value) -> Result<Value, String> {
    let mut restored: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for item in params
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if path.is_empty() {
            continue;
        }
        let key = normalize_path(&path);
        if !seen.insert(key) {
            continue;
        }
        let running = find_matches(&snapshot_system()?, &path);
        if !running.is_empty() {
            skipped.push(json!({ "path": path, "reason": "已在运行" }));
            continue;
        }
        let args = string_array(item.get("args"));
        match spawn_detached(&path, &args, None) {
            Ok(pid) => restored.push(json!({ "path": path, "pid": pid })),
            Err(message) => skipped.push(json!({ "path": path, "reason": message })),
        }
    }
    Ok(json!({ "ok": true, "restored": restored, "skipped": skipped }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_processes_are_rejected() {
        assert!(is_protected_process("explorer.exe", 123, 999, Some(1)));
        assert!(is_protected_process("anything", 999, 999, Some(1)));
        assert!(is_protected_process("anything", 77, 999, Some(77)));
        assert!(!is_protected_process("notepad.exe", 123, 999, Some(1)));
    }

    #[test]
    fn path_matching_is_case_and_separator_insensitive() {
        assert_eq!(
            normalize_path(r" C:/Program Files/App.EXE "),
            r"c:\program files\app.exe"
        );
        assert!(target_is_path(r"c:\a\b.exe"));
        assert!(!target_is_path("notepad.exe"));
        assert_eq!(file_name_lower(r"C:\Windows\notepad.exe"), "notepad.exe");
    }
}
