use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::dap;
use crate::log::{spawn_text_reader, LogBuffer, SharedLogBuffer};
use crate::process::OwnedProcess;
use crate::sdk::{environment_for_sdk, resolve_sdk};

mod devtools;
mod network;
mod source_watch;

use devtools::DevToolsRuntime;
use network::NetworkRuntime;
use source_watch::{config_auto_hot_reload, watch_sources};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionConfig {
    pub project_path: String,
    #[serde(default)]
    pub sdk_path: Option<String>,
    pub device_id: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub environment_name: Option<String>,
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub program_args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub no_debug: Option<bool>,
    #[serde(default)]
    pub stop_on_entry: bool,
    #[serde(default)]
    pub run_via_flutter: Option<bool>,
    #[serde(default)]
    pub custom_tool: Option<String>,
    #[serde(default)]
    pub auto_hot_reload: bool,
    #[serde(default)]
    pub attach_uri: Option<String>,
}

fn default_mode() -> String {
    "debug".into()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub session_id: String,
    pub project_path: String,
    pub sdk_path: String,
    pub sdk_source: String,
    pub sdk_version: String,
    pub device_id: String,
    pub mode: String,
    pub environment_name: Option<String>,
    pub state: String,
    pub operation: Option<String>,
    pub error: Option<String>,
    pub exit_code: Option<i32>,
    pub started_ms: u64,
    pub elapsed_ms: u64,
    pub service_uri: Option<String>,
    pub capabilities: Value,
    pub threads: Vec<Value>,
    pub attached: bool,
    pub auto_hot_reload: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPage {
    pub snapshot: SessionSnapshot,
    pub lines: Vec<crate::log::LogLine>,
    pub next_cursor: u64,
    pub dropped_before: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevToolsInfo {
    pub url: String,
    pub port: u16,
}

struct RuntimeState {
    state: String,
    operation: Option<String>,
    error: Option<String>,
    exit_code: Option<i32>,
    capabilities: Value,
    threads: Vec<Value>,
    service_uri: Option<String>,
}

pub struct Session {
    id: String,
    config: SessionConfig,
    sdk_root: PathBuf,
    sdk_path: String,
    sdk_source: String,
    sdk_version: String,
    started_ms: u64,
    runtime: Mutex<RuntimeState>,
    logs: SharedLogBuffer,
    writer: Mutex<Option<std::process::ChildStdin>>,
    process: Mutex<Option<OwnedProcess>>,
    devtools: Mutex<Option<DevToolsRuntime>>,
    network: Mutex<NetworkRuntime>,
    pending: Mutex<HashMap<u64, SyncSender<Result<Value, String>>>>,
    next_seq: AtomicU64,
    initialized_tx: Mutex<Option<SyncSender<()>>>,
}

pub struct SessionManager {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

type BeginRequest = (
    u64,
    String,
    std::sync::mpsc::Receiver<Result<Value, String>>,
);

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn start(&self, config: SessionConfig) -> Result<SessionSnapshot, String> {
        let project = crate::sdk::clean_windows_path(PathBuf::from(&config.project_path));
        if !project.is_dir() {
            return Err(format!("项目目录不存在：{}", project.display()));
        }
        if !project.join("pubspec.yaml").is_file() {
            return Err("项目目录缺少 pubspec.yaml".into());
        }
        let sdk = resolve_sdk(&project, config.sdk_path.as_deref())?;
        let program = resolve_program(&project, config.program.as_deref())?;
        let id = format!("session-{}", now_ms());

        let mut command = sdk.command()?;
        command
            .args(["debug-adapter", "--dds-port=0"])
            .current_dir(&project)
            .envs(environment_for_sdk(&sdk)?);
        let mut process = OwnedProcess::spawn_command(command)?;
        let stdout = process.take_stdout().ok_or("无法读取 DAP stdout")?;
        let stderr = process.take_stderr().ok_or("无法读取 DAP stderr")?;
        let stdin = process.take_stdin().ok_or("无法写入 DAP stdin")?;
        let logs = Arc::new(Mutex::new(LogBuffer::new(10_000, 4 * 1024 * 1024)));
        let (initialized_tx, initialized_rx) = sync_channel(1);
        let session = Arc::new(Session {
            id: id.clone(),
            config: SessionConfig {
                project_path: project.to_string_lossy().into_owned(),
                program: Some(program.to_string_lossy().into_owned()),
                ..config
            },
            sdk_root: sdk.root.clone(),
            sdk_path: sdk.project_path(),
            sdk_source: sdk.source,
            sdk_version: sdk.version,
            started_ms: now_ms(),
            runtime: Mutex::new(RuntimeState {
                state: "preparing".into(),
                operation: None,
                error: None,
                exit_code: None,
                capabilities: Value::Object(Default::default()),
                threads: Vec::new(),
                service_uri: None,
            }),
            logs: Arc::clone(&logs),
            writer: Mutex::new(Some(stdin)),
            process: Mutex::new(Some(process)),
            devtools: Mutex::new(None),
            network: Mutex::new(NetworkRuntime {
                isolate_id: None,
                logging_enabled: false,
            }),
            pending: Mutex::new(HashMap::new()),
            next_seq: AtomicU64::new(1),
            initialized_tx: Mutex::new(Some(initialized_tx)),
        });

        let reader_session = Arc::clone(&session);
        thread::spawn(move || {
            if let Err(error) =
                dap::read_messages(stdout, |message| handle_message(&reader_session, message))
            {
                set_failed(&reader_session, error);
            }
        });
        let stderr_logs = Arc::clone(&logs);
        spawn_text_reader(stderr, "stderr", move |_, text| {
            if let Ok(mut logs) = stderr_logs.lock() {
                logs.push("stderr", text);
            }
        });

        let controller = Arc::clone(&session);
        thread::spawn(move || {
            if let Err(error) = run_controller(&controller, initialized_rx) {
                set_failed(&controller, error);
            }
        });

        let waiter = Arc::clone(&session);
        thread::spawn(move || wait_for_exit(&waiter));
        if config_auto_hot_reload(&session) {
            let watcher = Arc::clone(&session);
            thread::spawn(move || watch_sources(&watcher));
        }

        let snapshot = session.snapshot();
        self.sessions
            .lock()
            .map_err(|_| "会话表锁已中毒")?
            .insert(id, session);
        Ok(snapshot)
    }

    pub fn list(&self) -> Result<Vec<SessionSnapshot>, String> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| "会话表锁已中毒")?
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let mut snapshots = sessions
            .iter()
            .map(|session| session.snapshot())
            .collect::<Vec<_>>();
        snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.started_ms));
        Ok(snapshots)
    }

    pub fn get(&self, id: &str) -> Result<Arc<Session>, String> {
        self.sessions
            .lock()
            .map_err(|_| "会话表锁已中毒")?
            .get(id)
            .cloned()
            .ok_or_else(|| format!("未知会话：{id}"))
    }

    pub fn remove(&self, id: &str) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(id);
        }
    }

    pub fn shutdown(&self) {
        let sessions = self
            .sessions
            .lock()
            .map(|mut sessions| sessions.drain().map(|(_, value)| value).collect::<Vec<_>>())
            .unwrap_or_default();
        for session in sessions {
            session.stop();
        }
    }
}

impl Session {
    pub fn snapshot(&self) -> SessionSnapshot {
        let runtime = self.runtime.lock().unwrap();
        SessionSnapshot {
            session_id: self.id.clone(),
            project_path: self.config.project_path.clone(),
            sdk_path: self.sdk_path.clone(),
            sdk_source: self.sdk_source.clone(),
            sdk_version: self.sdk_version.clone(),
            device_id: self.config.device_id.clone(),
            mode: self.config.mode.clone(),
            environment_name: self.config.environment_name.clone(),
            state: runtime.state.clone(),
            operation: runtime.operation.clone(),
            error: runtime.error.clone(),
            exit_code: runtime.exit_code,
            started_ms: self.started_ms,
            elapsed_ms: now_ms().saturating_sub(self.started_ms),
            service_uri: runtime.service_uri.clone(),
            capabilities: runtime.capabilities.clone(),
            threads: runtime.threads.clone(),
            attached: self.config.attach_uri.is_some(),
            auto_hot_reload: self.config.auto_hot_reload,
        }
    }

    pub fn page(&self, cursor: u64, limit: usize) -> SessionPage {
        let page = self.logs.lock().unwrap().query(cursor, limit);
        SessionPage {
            snapshot: self.snapshot(),
            lines: page.lines,
            next_cursor: page.next_cursor,
            dropped_before: page.dropped_before,
        }
    }

    pub fn request(
        &self,
        command: &str,
        arguments: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let (seq, command, rx) = self.begin_request(command, arguments)?;
        self.finish_request(seq, &command, rx, timeout)
    }

    fn begin_request(&self, command: &str, arguments: Value) -> Result<BeginRequest, String> {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = sync_channel(1);
        self.pending
            .lock()
            .map_err(|_| "DAP pending 锁已中毒")?
            .insert(seq, tx);
        let message = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        {
            let mut writer = self.writer.lock().map_err(|_| "DAP writer 锁已中毒")?;
            let stream = writer.as_mut().ok_or("DAP 会话已经结束")?;
            if let Err(error) = dap::write_message(stream, &message) {
                let _ = self.pending.lock().map(|mut pending| pending.remove(&seq));
                return Err(error);
            }
        }
        Ok((seq, command.to_owned(), rx))
    }

    fn finish_request(
        &self,
        seq: u64,
        command: &str,
        rx: std::sync::mpsc::Receiver<Result<Value, String>>,
        timeout: Duration,
    ) -> Result<Value, String> {
        match rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(_) => {
                let _ = self.pending.lock().map(|mut pending| pending.remove(&seq));
                Err(format!("DAP 请求超时（{}s）：{command}", timeout.as_secs()))
            }
        }
    }

    pub fn action(&self, action: &str, thread_id: Option<i64>) -> Result<Value, String> {
        let mut thread_id = thread_id.or_else(|| {
            self.runtime
                .lock()
                .ok()
                .and_then(|runtime| runtime.threads.first().cloned())
                .and_then(|value| value.get("id").and_then(Value::as_i64))
        });
        if thread_id.is_none() {
            if let Ok(response) = self.request("threads", json!({}), Duration::from_secs(10)) {
                if let Some(threads) = response
                    .get("body")
                    .and_then(|body| body.get("threads"))
                    .and_then(Value::as_array)
                    .cloned()
                {
                    thread_id = threads
                        .first()
                        .and_then(|thread| thread.get("id"))
                        .and_then(Value::as_i64);
                    self.runtime.lock().unwrap().threads = threads;
                }
            }
        }
        match action {
            "hotReload" => self.request(
                "hotReload",
                json!({"reason":"manual"}),
                Duration::from_secs(90),
            ),
            "hotRestart" => {
                let result = self.request(
                    "hotRestart",
                    json!({"reason":"manual"}),
                    Duration::from_secs(90),
                );
                self.reset_network_isolate();
                result
            }
            "pause" => self.request(
                "pause",
                json!({"threadId": thread_id.ok_or("当前没有可暂停的线程")?}),
                Duration::from_secs(10),
            ),
            "continue" | "next" | "stepIn" | "stepOut" => {
                let command = match action {
                    "continue" => "continue",
                    "next" => "next",
                    "stepIn" => "stepIn",
                    _ => "stepOut",
                };
                self.request(
                    command,
                    json!({"threadId": thread_id.ok_or("当前没有可操作的线程")?}),
                    Duration::from_secs(10),
                )
            }
            "stop" => {
                self.stop();
                Ok(json!({"stopped": true}))
            }
            other => Err(format!("不支持的会话操作：{other}")),
        }
    }

    pub fn stop(&self) {
        set_state(self, "stopping", None);
        let _ = self.request(
            "disconnect",
            json!({"terminateDebuggee": self.config.attach_uri.is_none()}),
            Duration::from_secs(5),
        );
        if let Ok(mut process) = self.process.lock() {
            if let Some(process) = process.as_mut() {
                let _ = process.terminate(Duration::from_secs(2));
            }
        }
        if let Ok(mut writer) = self.writer.lock() {
            *writer = None;
        }
        if let Ok(mut devtools) = self.devtools.lock() {
            if let Some(mut runtime) = devtools.take() {
                let _ = runtime.process.terminate(Duration::from_millis(300));
            }
        }
        if let Ok(mut network) = self.network.lock() {
            network.isolate_id = None;
            network.logging_enabled = false;
        }
        set_state(self, "ended", None);
    }
}

fn run_controller(
    session: &Arc<Session>,
    initialized_rx: std::sync::mpsc::Receiver<()>,
) -> Result<(), String> {
    set_state(session, "starting", None);
    let initialize = session.request(
        "initialize",
        json!({
            "clientID": "kitova-flutter",
            "clientName": "Kitova Flutter Workbench",
            "adapterID": "dart",
            "linesStartAt1": true,
            "columnsStartAt1": true,
            "pathFormat": "path",
            "supportsRunInTerminalRequest": false,
            "supportsStartDebuggingRequest": true,
        }),
        Duration::from_secs(20),
    )?;
    if let Some(capabilities) = initialize.get("body") {
        session.runtime.lock().unwrap().capabilities = capabilities.clone();
    }
    initialized_rx
        .recv_timeout(Duration::from_secs(20))
        .map_err(|_| "等待 DAP initialized 事件超时".to_string())?;

    let launch_arguments = launch_arguments(session)?;
    let command = if session.config.attach_uri.is_some() {
        "attach"
    } else {
        "launch"
    };
    let (launch_seq, command_name, launch_rx) = session.begin_request(command, launch_arguments)?;
    let _ = session.request("configurationDone", json!({}), Duration::from_secs(20));
    session.finish_request(
        launch_seq,
        &command_name,
        launch_rx,
        Duration::from_secs(180),
    )?;
    if let Ok(response) = session.request("threads", json!({}), Duration::from_secs(10)) {
        if let Some(threads) = response
            .get("body")
            .and_then(|body| body.get("threads"))
            .and_then(Value::as_array)
            .cloned()
        {
            session.runtime.lock().unwrap().threads = threads;
        }
    }
    let state = session.runtime.lock().unwrap().state.clone();
    if matches!(state.as_str(), "starting" | "preparing") {
        set_state(session, "running", None);
    }
    Ok(())
}

fn is_non_android_device(device_id: &str) -> bool {
    matches!(
        device_id.trim().to_ascii_lowercase().as_str(),
        "windows" | "macos" | "linux" | "chrome" | "edge" | "web-server"
    )
}

fn launch_arguments(session: &Session) -> Result<Value, String> {
    let mut tool_args = vec!["-d".to_string(), session.config.device_id.clone()];
    tool_args.push(match session.config.mode.as_str() {
        "profile" => "--profile".into(),
        "release" => "--release".into(),
        _ => "--debug".into(),
    });
    tool_args.extend(session.config.args.clone());
    if session.config.attach_uri.is_none()
        && session.config.run_via_flutter.unwrap_or(true)
        && session.config.custom_tool.is_none()
        && !is_non_android_device(&session.config.device_id)
    {
        let sdk = crate::sdk::SdkInfo {
            root: session.sdk_root.clone(),
            source: session.sdk_source.clone(),
            version: session.sdk_version.clone(),
        };
        let added = crate::android_compat::append_android_compat_args(
            &mut tool_args,
            &sdk,
            Path::new(&session.config.project_path),
        );
        if !added.is_empty() {
            let _ = push_output(
                session,
                "system",
                &format!(
                    "[android-compat] 已自动附加 Android 兼容参数：{}",
                    added.join(" ")
                ),
            );
        }
    }
    let mut args = json!({
        "name": Path::new(&session.config.project_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Flutter App"),
        "cwd": session.config.project_path,
        "toolArgs": tool_args,
        "args": session.config.program_args,
        "noDebug": session
            .config
            .no_debug
            .unwrap_or(session.config.mode != "debug"),
        "stopOnEntry": session.config.stop_on_entry,
        "runViaFlutter": session.config.run_via_flutter.unwrap_or(true),
        "sendLogsToClient": true,
        "allowAnsiColorOutput": false,
        "env": session.config.env,
    });
    if let Some(program) = &session.config.program {
        args["program"] = Value::String(program.clone());
    }
    if let Some(uri) = &session.config.attach_uri {
        args["vmServiceUri"] = Value::String(uri.clone());
    }
    if let Some(custom_tool) = &session.config.custom_tool {
        args["customTool"] = Value::String(custom_tool.clone());
    }
    Ok(args)
}

fn handle_message(session: &Arc<Session>, message: Value) -> Result<(), String> {
    match message.get("type").and_then(Value::as_str) {
        Some("response") => {
            let Some(request_seq) = message.get("request_seq").and_then(Value::as_u64) else {
                return Ok(());
            };
            if let Some(tx) = session
                .pending
                .lock()
                .map_err(|_| "DAP pending 锁已中毒")?
                .remove(&request_seq)
            {
                if message.get("success").and_then(Value::as_bool) == Some(false) {
                    let error = message
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("DAP 请求失败");
                    let _ = tx.send(Err(error.to_owned()));
                } else {
                    let _ = tx.send(Ok(message));
                }
            }
        }
        Some("event") => {
            let event = message
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let body = message.get("body").cloned().unwrap_or(Value::Null);
            match event {
                "initialized" => {
                    if let Some(tx) = session
                        .initialized_tx
                        .lock()
                        .map_err(|_| "DAP initialized 锁已中毒")?
                        .take()
                    {
                        let _ = tx.send(());
                    }
                }
                "output" => {
                    let text = body
                        .get("output")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let category = body
                        .get("category")
                        .and_then(Value::as_str)
                        .unwrap_or("stdout");
                    push_output(session, category, text)?;
                }
                "stopped" => {
                    let thread_id = body.get("threadId").cloned();
                    let mut runtime = session.runtime.lock().unwrap();
                    runtime.state = "paused".into();
                    runtime.operation = None;
                    if let Some(thread_id) = thread_id {
                        if !runtime.threads.iter().any(|thread| {
                            thread.get("id").and_then(Value::as_i64) == thread_id.as_i64()
                        }) {
                            runtime
                                .threads
                                .push(json!({"id": thread_id, "name": "Main"}));
                        }
                    }
                }
                "continued" => set_state(session, "running", None),
                "exited" => {
                    let code = body
                        .get("exitCode")
                        .and_then(Value::as_i64)
                        .map(|v| v as i32);
                    session.runtime.lock().unwrap().exit_code = code;
                    set_state(session, "ended", None);
                }
                "terminated" => set_state(session, "ended", None),
                "dart.debuggerUris" => {
                    if let Some(uri) = body
                        .get("vmServiceUri")
                        .or_else(|| body.get("wsUri"))
                        .and_then(Value::as_str)
                    {
                        session.runtime.lock().unwrap().service_uri = Some(uri.to_owned());
                    }
                    set_state(session, "running", None);
                }
                "flutter.appStart" | "flutter.appStarted" => set_state(session, "running", None),
                "thread" => {
                    if let Some(thread_id) = body.get("threadId").and_then(Value::as_i64) {
                        let mut runtime = session.runtime.lock().unwrap();
                        if !runtime.threads.iter().any(|thread| {
                            thread.get("id").and_then(Value::as_i64) == Some(thread_id)
                        }) {
                            runtime
                                .threads
                                .push(json!({"id": thread_id, "name": "Main"}));
                        }
                    }
                }
                "progressStart" | "progressUpdate" | "progressEnd" => {
                    if let Some(message) = body.get("message").and_then(Value::as_str) {
                        session
                            .logs
                            .lock()
                            .map_err(|_| "日志锁已中毒")?
                            .push("system", message.to_owned());
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
    Ok(())
}

fn wait_for_exit(session: &Arc<Session>) {
    loop {
        let status = {
            let Ok(mut process) = session.process.lock() else {
                return;
            };
            match process.as_mut() {
                Some(process) => process.try_wait().unwrap_or_default(),
                None => return,
            }
        };
        if let Some(status) = status {
            session.runtime.lock().unwrap().exit_code = status.code();
            if let Ok(mut writer) = session.writer.lock() {
                *writer = None;
            }
            if let Ok(mut pending) = session.pending.lock() {
                for (_, tx) in pending.drain() {
                    let _ = tx.send(Err("Flutter 调试进程已退出".into()));
                }
            }
            let state = session.runtime.lock().unwrap().state.clone();
            if !matches!(state.as_str(), "ended" | "failed" | "stopping") {
                let next = if status.success() { "ended" } else { "failed" };
                set_state(session, next, None);
            }
            return;
        }
        thread::sleep(Duration::from_millis(120));
    }
}

fn set_state(session: &Session, state: &str, error: Option<String>) {
    let mut runtime = session.runtime.lock().unwrap();
    if matches!(runtime.state.as_str(), "ended" | "failed") && !matches!(state, "ended" | "failed")
    {
        return;
    }
    runtime.state = state.into();
    runtime.error = error;
    if matches!(state, "ended" | "failed" | "stopping") {
        runtime.operation = None;
    }
}

fn set_failed(session: &Session, error: String) {
    set_state(session, "failed", Some(error));
}

fn push_output(session: &Session, category: &str, text: &str) -> Result<(), String> {
    let normalized = text.trim_end_matches(['\r', '\n']);
    if normalized.is_empty() {
        return Ok(());
    }
    let mut logs = session.logs.lock().map_err(|_| "日志锁已中毒")?;
    for line in normalized.split('\n') {
        logs.push(category, line.trim_end_matches('\r').to_owned());
    }
    Ok(())
}

fn resolve_program(project: &Path, requested: Option<&str>) -> Result<PathBuf, String> {
    let path = requested
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| project.join("lib/main.dart"));
    let absolute = if path.is_absolute() {
        path
    } else {
        project.join(path)
    };
    if !absolute.is_file() {
        return Err(format!("运行入口不存在：{}", absolute.display()));
    }
    absolute
        .canonicalize()
        .map(crate::sdk::clean_windows_path)
        .map_err(|error| format!("运行入口无效：{error}"))
}

pub fn manager() -> &'static SessionManager {
    static MANAGER: OnceLock<SessionManager> = OnceLock::new();
    MANAGER.get_or_init(SessionManager::new)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn start_session(params: Value) -> Result<Value, String> {
    let config: SessionConfig =
        serde_json::from_value(params).map_err(|error| format!("会话配置无效：{error}"))?;
    let snapshot = manager().start(config)?;
    Ok(json!(snapshot))
}

pub fn poll_session(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    let cursor = params.get("cursor").and_then(Value::as_u64).unwrap_or(0);
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(5_000) as usize;
    Ok(json!(manager().get(id)?.page(cursor, limit)))
}

pub fn session_action(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    let action = params
        .get("action")
        .and_then(Value::as_str)
        .ok_or("缺少 action")?;
    let thread_id = params.get("threadId").and_then(Value::as_i64);
    Ok(json!({
        "result": manager().get(id)?.action(action, thread_id)?,
        "snapshot": manager().get(id)?.snapshot(),
    }))
}

pub fn session_request(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    let command = params
        .get("command")
        .and_then(Value::as_str)
        .ok_or("缺少 command")?;
    let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
    let session = manager().get(id)?;
    let response = session.request(command, arguments, Duration::from_secs(30))?;
    if command == "threads" {
        if let Some(threads) = response
            .get("body")
            .and_then(|body| body.get("threads"))
            .and_then(Value::as_array)
            .cloned()
        {
            session.runtime.lock().unwrap().threads = threads;
        }
    }
    Ok(json!({
        "response": response,
        "snapshot": session.snapshot(),
    }))
}

pub fn list_sessions() -> Result<Value, String> {
    Ok(json!({"sessions": manager().list()?}))
}

pub fn remove_session(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    if let Ok(session) = manager().get(id) {
        if !matches!(session.snapshot().state.as_str(), "ended" | "failed") {
            session.stop();
        }
    }
    manager().remove(id);
    Ok(json!({"removed": true}))
}

pub fn open_devtools(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    Ok(json!(manager().get(id)?.ensure_devtools()?))
}

pub fn open_devtools_external(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    Ok(json!(manager().get(id)?.open_devtools_external()?))
}

pub fn network_profile(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    let updated_since = params.get("updatedSince").and_then(Value::as_u64);
    manager().get(id)?.network_profile(updated_since)
}

pub fn network_request_detail(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    let request_id = params
        .get("requestId")
        .and_then(Value::as_str)
        .ok_or("缺少 requestId")?;
    manager().get(id)?.network_request_detail(request_id)
}

pub fn clear_network_profile(params: Value) -> Result<Value, String> {
    let id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("缺少 sessionId")?;
    manager().get(id)?.clear_network_profile()
}

pub fn cleanup() {
    manager().shutdown();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_non_android_devices() {
        for id in [
            "windows",
            "Windows",
            "macos",
            "linux",
            "chrome",
            "edge",
            "web-server",
        ] {
            assert!(is_non_android_device(id), "expected non-android: {id}");
        }
        for id in [
            "PJZ110",
            "emulator-5554",
            "192.168.1.20:5555",
            "adb-abc._adb-tls-connect._tcp",
        ] {
            assert!(!is_non_android_device(id), "expected android-capable: {id}");
        }
    }

    #[test]
    fn resolve_program_strips_windows_verbatim_prefix() {
        let root = std::env::temp_dir().join(format!(
            "kitova-session-program-test-{}",
            std::process::id()
        ));
        let main_dart = root.join("lib/main.dart");
        std::fs::create_dir_all(main_dart.parent().unwrap()).unwrap();
        std::fs::write(&main_dart, "void main() {}\n").unwrap();
        let resolved = resolve_program(&root, None).unwrap();
        assert!(!resolved.to_string_lossy().starts_with(r"\\?\"));
        let _ = std::fs::remove_dir_all(root);
    }
}
