use qrcode::{Color as QrColor, EcLevel, QrCode};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub(crate) struct AdbTool {
    pub(crate) path: PathBuf,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdbDevice {
    pub(crate) serial: String,
    pub(crate) state: String,
    pub(crate) model: Option<String>,
    pub(crate) product: Option<String>,
    pub(crate) device: Option<String>,
    pub(crate) transport_id: Option<String>,
    pub(crate) network: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdbMdnsService {
    name: String,
    service_type: String,
    kind: String,
    address: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdbStatus {
    available: bool,
    adb_path: Option<String>,
    version: Option<String>,
    devices: Vec<AdbDevice>,
    mdns_services: Vec<AdbMdnsService>,
    error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdbActionResponse {
    message: String,
    output: String,
    status: AdbStatus,
}

const QR_SESSION_TTL: Duration = Duration::from_secs(120);
const QR_PASSWORD_CHARSET: &[u8] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

static QR_SESSIONS: OnceLock<Mutex<HashMap<String, QrPairingSession>>> = OnceLock::new();

#[derive(Clone)]
struct QrPairingSession {
    service_name: String,
    password: String,
    expires_at: Instant,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdbQrSessionResponse {
    session_id: String,
    service_name: String,
    qr_svg: String,
    expires_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdbQrPollResponse {
    state: String,
    service: Option<AdbMdnsService>,
}

pub fn status(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let status = status_for_project(&project);
    serde_json::to_value(status).map_err(|error| format!("序列化 ADB 状态失败：{error}"))
}

pub fn pair(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let host = required_value(&params, "host")?;
    let port = required_port(&params, "pairingPort")?;
    let code = required_value(&params, "pairingCode")?;
    validate_pairing_code(&code)?;
    let endpoint = compose_endpoint(&host, port);
    validate_endpoint(&endpoint)?;

    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    probe_pairing_endpoint(&endpoint)?;
    let result = run_pair(&adb, &endpoint, &code)?;
    let output = action_output("ADB 配对", &result)?;
    thread::sleep(Duration::from_millis(350));
    let status = query_status(&adb);
    to_action_value("配对成功，正在确认无线调试连接端口", output, status)
}

pub fn connect(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let address = validated_address(&params)?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    let result = run_adb(&adb, &["connect", &address])?;
    let output = action_output("ADB 连接", &result)?;
    thread::sleep(Duration::from_millis(180));
    let status = query_status(&adb);
    to_action_value(&format!("已连接 {address}"), output, status)
}

pub fn disconnect(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let address = validated_address(&params)?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    let result = run_adb(&adb, &["disconnect", &address])?;
    let output = action_output("ADB 断开连接", &result)?;
    thread::sleep(Duration::from_millis(120));
    let status = query_status(&adb);
    to_action_value(&format!("已断开 {address}"), output, status)
}

pub fn restart(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    let kill = run_adb(&adb, &["kill-server"])?;
    let start = run_adb(&adb, &["start-server"])?;
    let start_output = action_output("启动 ADB 服务", &start)?;
    let output = [output_text(&kill), start_output]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let status = query_status(&adb);
    if let Some(error) = status.error.clone() {
        return Err(format!("ADB 服务重启后仍有错误：{error}"));
    }
    to_action_value("ADB 服务已重启", output, status)
}

pub fn tcpip(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let serial = required_value(&params, "serial")?;
    validate_device_serial(&serial)?;
    let port = required_port(&params, "port")?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    let port = port.to_string();
    let result = run_adb(&adb, &["-s", &serial, "tcpip", &port])?;
    let output = action_output("启用 ADB TCP/IP", &result)?;
    let status = query_status(&adb);
    to_action_value(
        &format!("已让 USB 设备 {serial} 监听 TCP {port}，请按手机 IP 连接"),
        output,
        status,
    )
}

pub fn qr_start(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    check_mdns_support(&adb)?;
    cleanup_qr_sessions();

    let session_id = random_hex(8)?;
    let service_name = format!("studio-{}", random_hex(5)?);
    let password = random_string(12, QR_PASSWORD_CHARSET)?;
    let payload = qr_pairing_payload(&service_name, &password);
    let qr_svg = render_qr_svg(&payload)?;
    let expires_at = Instant::now() + QR_SESSION_TTL;
    let expires_at_ms = now_ms() + QR_SESSION_TTL.as_millis() as u64;

    qr_sessions()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(
            session_id.clone(),
            QrPairingSession {
                service_name: service_name.clone(),
                password,
                expires_at,
            },
        );

    serde_json::to_value(AdbQrSessionResponse {
        session_id,
        service_name,
        qr_svg,
        expires_at_ms,
    })
    .map_err(|error| format!("序列化二维码配对会话失败：{error}"))
}

pub fn qr_poll(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let session_id = required_value(&params, "sessionId")?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;
    let service_name = {
        let mut sessions = qr_sessions()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(session) = sessions.get(&session_id) else {
            return Err("二维码配对会话已失效，请重新生成".into());
        };
        if session.expires_at <= Instant::now() {
            sessions.remove(&session_id);
            return serde_json::to_value(AdbQrPollResponse {
                state: "expired".into(),
                service: None,
            })
            .map_err(|error| format!("序列化二维码配对状态失败：{error}"));
        }
        session.service_name.clone()
    };

    let service = query_mdns_services(&adb)?
        .into_iter()
        .find(|service| service.kind == "pairing" && service.name == service_name);
    let state = if service.is_some() {
        "found"
    } else {
        "waiting"
    };
    serde_json::to_value(AdbQrPollResponse {
        state: state.into(),
        service,
    })
    .map_err(|error| format!("序列化二维码配对状态失败：{error}"))
}

pub fn qr_pair(params: Value) -> Result<Value, String> {
    let project = project_path(&params)?;
    let session_id = required_value(&params, "sessionId")?;
    let address = validated_address(&params)?;
    let adb = resolve_adb(&project).ok_or_else(adb_not_found_message)?;

    let session = {
        let sessions = qr_sessions()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        sessions
            .get(&session_id)
            .cloned()
            .ok_or_else(|| "二维码配对会话已失效，请重新生成".to_string())?
    };
    if session.expires_at <= Instant::now() {
        qr_sessions()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&session_id);
        return Err("二维码已过期，请重新生成".into());
    }

    let matching_service = query_mdns_services(&adb)?.into_iter().find(|service| {
        service.kind == "pairing"
            && service.name == session.service_name
            && service.address == address
    });
    if matching_service.is_none() {
        return Err("手机配对服务已变化，请重新扫描最新二维码".into());
    }

    qr_sessions()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&session_id);

    probe_pairing_endpoint(&address)?;
    let result = run_pair(&adb, &address, &session.password)?;
    let output = action_output("ADB 扫码配对", &result)?;
    thread::sleep(Duration::from_millis(350));
    let status = query_status(&adb);
    to_action_value("扫码配对成功，正在确认无线调试连接端口", output, status)
}

pub fn qr_cancel(params: Value) -> Result<Value, String> {
    let session_id = required_value(&params, "sessionId")?;
    let removed = qr_sessions()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&session_id)
        .is_some();
    Ok(json!({ "cancelled": removed }))
}

fn status_for_project(project: &Path) -> AdbStatus {
    let Some(adb) = resolve_adb(project) else {
        return AdbStatus {
            available: false,
            adb_path: None,
            version: None,
            devices: Vec::new(),
            mdns_services: Vec::new(),
            error: Some(adb_not_found_message()),
        };
    };
    query_status(&adb)
}

fn project_path(params: &Value) -> Result<PathBuf, String> {
    let path = PathBuf::from(required_value(params, "projectPath")?);
    if !path.is_dir() {
        return Err(format!("工程目录不存在：{}", path.display()));
    }
    Ok(path)
}

fn required_value(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("缺少 {key}"))
}

fn required_port(params: &Value, key: &str) -> Result<u16, String> {
    let port = params
        .get(key)
        .and_then(|value| {
            value
                .as_u64()
                .and_then(|value| u16::try_from(value).ok())
                .or_else(|| value.as_str()?.trim().parse::<u16>().ok())
        })
        .ok_or_else(|| format!("{key} 不是有效端口"))?;
    if port == 0 {
        return Err(format!("{key} 必须在 1-65535 之间"));
    }
    Ok(port)
}

fn validated_address(params: &Value) -> Result<String, String> {
    let address = required_value(params, "address")?;
    validate_endpoint(&address)?;
    Ok(address)
}

fn adb_not_found_message() -> String {
    "未找到 adb。请安装 Android SDK Platform-Tools，并设置 ANDROID_HOME / ANDROID_SDK_ROOT，或在工程 android/local.properties 中配置 sdk.dir。".into()
}

fn to_action_value(message: &str, output: String, status: AdbStatus) -> Result<Value, String> {
    serde_json::to_value(AdbActionResponse {
        message: message.to_string(),
        output,
        status,
    })
    .map_err(|error| format!("序列化 ADB 操作结果失败：{error}"))
}

fn qr_sessions() -> &'static Mutex<HashMap<String, QrPairingSession>> {
    QR_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cleanup_qr_sessions() {
    let now = Instant::now();
    qr_sessions()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .retain(|_, session| session.expires_at > now);
}

fn check_mdns_support(adb: &AdbTool) -> Result<(), String> {
    let output = run_adb(adb, &["mdns", "check"])?;
    let text = output_text(&output);
    let lower = text.to_lowercase();
    if !output.status.success() || lower.contains("unknown command") {
        return Err(format!(
            "当前 adb 不支持无线调试 mDNS：{}",
            if text.is_empty() {
                format!("exit code {}", output.status.code().unwrap_or(-1))
            } else {
                text
            }
        ));
    }
    if lower.contains("mdns discovery disabled") {
        return Err("ADB mDNS 服务已禁用，无法使用扫码配对".into());
    }
    Ok(())
}

fn query_mdns_services(adb: &AdbTool) -> Result<Vec<AdbMdnsService>, String> {
    let output = run_adb(adb, &["mdns", "services"])?;
    if !output.status.success() {
        return Err(format!("读取 ADB mDNS 服务失败：{}", output_text(&output)));
    }
    Ok(parse_mdns_services(&output_text(&output)))
}

fn qr_pairing_payload(service_name: &str, password: &str) -> String {
    format!("WIFI:T:ADB;S:{service_name};P:{password};;")
}

fn render_qr_svg(contents: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(contents.as_bytes(), EcLevel::M)
        .map_err(|error| format!("生成 ADB 配对二维码失败：{error}"))?;
    let width = code.width();
    let border = 4usize;
    let size = width + border * 2;
    let mut path = String::new();
    for (index, color) in code.to_colors().into_iter().enumerate() {
        if color != QrColor::Dark {
            continue;
        }
        let x = index % width + border;
        let y = index / width + border;
        path.push_str(&format!("M{x} {y}h1v1h-1z"));
    }
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" shape-rendering="crispEdges"><rect width="{size}" height="{size}" fill="#ffffff"/><path d="{path}" fill="#000000"/></svg>"##
    ))
}

fn probe_pairing_endpoint(endpoint: &str) -> Result<(), String> {
    let addresses = endpoint
        .to_socket_addrs()
        .map_err(|error| format!("解析配对地址失败：{error}"))?;
    let mut last_error = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(2)) {
            Ok(_) => return Ok(()),
            Err(error) => last_error = Some(error),
        }
    }
    Err(format!(
        "无法连接配对端口 {endpoint}。请确认手机仍停留在“配对设备”页面，并填写该页面显示的 Wi-Fi 配对端口。{}",
        last_error
            .map(|error| format!("（{error}）"))
            .unwrap_or_default()
    ))
}

fn pairing_stdin_payload(code: &str) -> String {
    format!("{code}{}", if cfg!(windows) { "\r\n" } else { "\n" })
}

fn random_string(length: usize, charset: &[u8]) -> Result<String, String> {
    if length == 0 || charset.is_empty() {
        return Err("随机字符串参数无效".into());
    }
    let limit = 256usize - (256usize % charset.len());
    let mut output = String::with_capacity(length);
    let mut buffer = [0u8; 32];
    while output.len() < length {
        getrandom::fill(&mut buffer).map_err(|error| format!("生成安全随机数失败：{error}"))?;
        for byte in buffer {
            if usize::from(byte) >= limit {
                continue;
            }
            output.push(char::from(charset[usize::from(byte) % charset.len()]));
            if output.len() == length {
                break;
            }
        }
    }
    Ok(output)
}

fn random_hex(bytes: usize) -> Result<String, String> {
    let mut value = vec![0u8; bytes];
    getrandom::fill(&mut value).map_err(|error| format!("生成安全随机数失败：{error}"))?;
    Ok(value.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn query_status(adb: &AdbTool) -> AdbStatus {
    let mut errors = Vec::new();
    let version = match run_adb(adb, &["version"]) {
        Ok(output) => Some(parse_version(&output_text(&output))),
        Err(error) => {
            errors.push(format!("读取 adb 版本失败：{error}"));
            None
        }
    };

    let devices = match run_adb(adb, &["devices", "-l"]) {
        Ok(output) => {
            if output.status.success() {
                parse_devices(&output_text(&output))
            } else {
                errors.push(format!("读取 ADB 设备失败：{}", output_text(&output)));
                Vec::new()
            }
        }
        Err(error) => {
            errors.push(format!("读取 ADB 设备失败：{error}"));
            Vec::new()
        }
    };

    let mdns_services = match run_adb(adb, &["mdns", "services"]) {
        Ok(output) if output.status.success() => parse_mdns_services(&output_text(&output)),
        Ok(_) => Vec::new(),
        Err(_) => Vec::new(),
    };

    AdbStatus {
        available: true,
        adb_path: Some(display_path(&adb.path)),
        version,
        devices,
        mdns_services,
        error: (!errors.is_empty()).then(|| errors.join("\n")),
    }
}

pub(crate) fn resolve_adb_global() -> Option<AdbTool> {
    if let Some(value) = std::env::var_os("ADB") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return validate_adb_file(path).map(|path| AdbTool { path });
        }
    }

    let mut roots = Vec::<PathBuf>::new();
    for key in ["ANDROID_SDK_ROOT", "ANDROID_HOME"] {
        if let Some(value) = std::env::var_os(key) {
            roots.push(PathBuf::from(value));
        }
    }
    if let Some(path) = default_android_sdk() {
        roots.push(path);
    }

    for root in roots {
        if let Some(path) = adb_under_candidate(&root) {
            return Some(AdbTool { path });
        }
    }

    find_on_path().map(|path| AdbTool { path })
}

pub(crate) fn resolve_adb(project: &Path) -> Option<AdbTool> {
    if let Some(value) = std::env::var_os("ADB") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return validate_adb_file(path).map(|path| AdbTool { path });
        }
    }

    let mut roots = Vec::<PathBuf>::new();
    if let Some(sdk) = local_properties_sdk(project) {
        roots.push(sdk);
    }
    for key in ["ANDROID_SDK_ROOT", "ANDROID_HOME"] {
        if let Some(value) = std::env::var_os(key) {
            roots.push(PathBuf::from(value));
        }
    }
    if let Some(path) = default_android_sdk() {
        roots.push(path);
    }

    for root in roots {
        if let Some(path) = adb_under_candidate(&root) {
            return Some(AdbTool { path });
        }
    }

    find_on_path().map(|path| AdbTool { path })
}

pub(crate) fn display_path(path: &Path) -> String {
    let value = path.to_string_lossy().into_owned();
    #[cfg(target_os = "windows")]
    {
        if let Some(value) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{value}");
        }
        if let Some(value) = value.strip_prefix(r"\\?\") {
            return value.to_string();
        }
    }
    value
}

fn validate_adb_file(path: PathBuf) -> Option<PathBuf> {
    let canonical = path.canonicalize().ok()?;
    canonical.is_file().then_some(canonical)
}

fn adb_under_candidate(candidate: &Path) -> Option<PathBuf> {
    let file_name = if cfg!(windows) { "adb.exe" } else { "adb" };
    let direct_file = candidate.join(file_name);
    if direct_file.is_file() {
        return validate_adb_file(direct_file);
    }
    let platform_tools = candidate.join("platform-tools").join(file_name);
    if platform_tools.is_file() {
        return validate_adb_file(platform_tools);
    }
    None
}

fn find_on_path() -> Option<PathBuf> {
    let executable = if cfg!(windows) { "adb.exe" } else { "adb" };
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|root| root.join(executable))
            .find_map(validate_adb_file)
    })
}

fn default_android_sdk() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        return std::env::var_os("LOCALAPPDATA")
            .map(|root| PathBuf::from(root).join("Android/Sdk"));
    }
    #[cfg(target_os = "macos")]
    {
        return std::env::var_os("HOME")
            .map(|root| PathBuf::from(root).join("Library/Android/sdk"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return std::env::var_os("HOME").map(|root| PathBuf::from(root).join("Android/Sdk"));
    }
    #[allow(unreachable_code)]
    None
}

fn local_properties_sdk(project: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(project.join("android/local.properties")).ok()?;
    let value = text.lines().find_map(|line| {
        let line = line.trim();
        line.strip_prefix("sdk.dir=")
            .or_else(|| line.strip_prefix("sdk.dir ="))
    })?;
    let value = unescape_property_value(value);
    (!value.trim().is_empty()).then(|| PathBuf::from(value.trim()))
}

fn unescape_property_value(value: &str) -> String {
    value
        .trim()
        .trim_matches(['"', '\''])
        .replace("\\\\", "\\")
        .replace("\\:", ":")
        .replace("\\ ", " ")
}

pub(crate) fn run_adb(adb: &AdbTool, args: &[&str]) -> Result<Output, String> {
    let mut command = Command::new(&adb.path);
    command.args(args);
    configure_hidden(&mut command);
    command
        .output()
        .map_err(|error| format!("执行 adb {} 失败：{error}", args.join(" ")))
}

pub(crate) fn run_adb_timeout(
    adb: &AdbTool,
    args: &[&str],
    timeout: Duration,
) -> Result<Output, String> {
    let mut command = Command::new(&adb.path);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_hidden(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("执行 adb {} 失败：{error}", args.join(" ")))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut out) = stdout_pipe {
            let _ = std::io::Read::read_to_end(out, &mut buf);
        }
        buf
    });
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut err) = stderr_pipe {
            let _ = std::io::Read::read_to_end(err, &mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_thread.join();
                    let _ = stderr_thread.join();
                    return Err(format!(
                        "执行 adb {} 超时（{} 秒）",
                        args.join(" "),
                        timeout.as_secs()
                    ));
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_thread.join();
                let _ = stderr_thread.join();
                return Err(format!("等待 adb {} 结束失败：{error}", args.join(" ")));
            }
        }
    };

    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn run_pair(adb: &AdbTool, endpoint: &str, code: &str) -> Result<Output, String> {
    let mut command = Command::new(&adb.path);
    command
        .args(["pair", endpoint])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_hidden(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("启动 adb pair 失败：{error}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法向 adb pair 写入配对码".to_string())?;
    let payload = pairing_stdin_payload(code);
    write!(stdin, "{payload}").map_err(|error| format!("写入配对码失败：{error}"))?;
    drop(stdin);
    child
        .wait_with_output()
        .map_err(|error| format!("等待 adb pair 结束失败：{error}"))
}

fn configure_hidden(command: &mut Command) {
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
}

pub(crate) fn action_output(operation: &str, output: &Output) -> Result<String, String> {
    let text = output_text(output);
    let lower = text.to_lowercase();
    let failed = !output.status.success()
        || lower.contains("failed to ")
        || lower.contains("cannot connect")
        || lower.contains("unable to ")
        || lower.contains("error:");
    if failed {
        let detail = if text.is_empty() {
            format!("exit code {}", output.status.code().unwrap_or(-1))
        } else {
            text
        };
        return Err(format!("{operation}失败：{detail}"));
    }
    Ok(text)
}

pub(crate) fn output_text(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    match (stdout.is_empty(), stderr.is_empty()) {
        (false, false) => format!("{stdout}\n{stderr}"),
        (false, true) => stdout,
        (true, false) => stderr,
        (true, true) => String::new(),
    }
}

fn parse_version(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("Version "))
        .map(|line| line.trim_start_matches("Version ").to_string())
        .or_else(|| {
            output
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_default()
}

pub(crate) fn parse_devices(output: &str) -> Vec<AdbDevice> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty()
                || line.starts_with("List of devices")
                || line.starts_with('*')
                || line.starts_with("adb ")
            {
                return None;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                return None;
            }
            let serial = parts[0].to_string();
            let state_end = if parts.get(1) == Some(&"no") && parts.get(2) == Some(&"permissions") {
                3
            } else {
                2
            };
            if parts.len() < state_end {
                return None;
            }
            let state = parts[1..state_end].join(" ");
            let mut model = None;
            let mut product = None;
            let mut device = None;
            let mut transport_id = None;
            for part in &parts[state_end..] {
                let Some((key, value)) = part.split_once(':') else {
                    continue;
                };
                match key {
                    "model" => model = Some(value.to_string()),
                    "product" => product = Some(value.to_string()),
                    "device" => device = Some(value.to_string()),
                    "transport_id" => transport_id = Some(value.to_string()),
                    _ => {}
                }
            }
            Some(AdbDevice {
                network: is_network_serial(&serial),
                serial,
                state,
                model,
                product,
                device,
                transport_id,
            })
        })
        .collect()
}

fn parse_mdns_services(output: &str) -> Vec<AdbMdnsService> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with("List of discovered") {
                return None;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                return None;
            }
            let address = parts.last()?.trim().to_string();
            if validate_endpoint(&address).is_err() {
                return None;
            }
            let service_type = parts[1].trim_end_matches('.').to_string();
            let kind = if service_type.contains("_adb-tls-connect._tcp") {
                "connect"
            } else if service_type.contains("_adb-tls-pairing._tcp") {
                "pairing"
            } else {
                "other"
            };
            Some(AdbMdnsService {
                name: parts[0].to_string(),
                service_type,
                kind: kind.to_string(),
                address,
            })
        })
        .collect()
}

fn compose_endpoint(host: &str, port: u16) -> String {
    let host = host.trim();
    if host.contains(':') && !host.starts_with('[') && host.matches(':').count() > 1 {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

pub(crate) fn validate_endpoint(endpoint: &str) -> Result<(), String> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() || endpoint.starts_with('-') || endpoint.chars().any(char::is_whitespace)
    {
        return Err("ADB 地址无效。".into());
    }
    let (host, port) = endpoint
        .rsplit_once(':')
        .ok_or_else(|| "ADB 地址必须包含 IP 和端口，例如 192.168.1.32:40283。".to_string())?;
    if host.trim_matches(['[', ']']).is_empty() {
        return Err("ADB 地址缺少 IP 或主机名。".into());
    }
    if host
        .chars()
        .any(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | ':' | '[' | ']')))
    {
        return Err("ADB 地址只支持 IP、主机名和端口。".into());
    }
    let port = port
        .parse::<u16>()
        .map_err(|_| "ADB 地址中的端口无效。".to_string())?;
    if port == 0 {
        return Err("ADB 地址中的端口必须在 1-65535 之间。".into());
    }
    Ok(())
}

fn validate_pairing_code(code: &str) -> Result<(), String> {
    if code.len() == 6 && code.chars().all(|ch| ch.is_ascii_digit()) {
        Ok(())
    } else {
        Err("配对码应为手机无线调试页面显示的 6 位数字。".into())
    }
}

pub(crate) fn validate_device_serial(serial: &str) -> Result<(), String> {
    if serial.is_empty()
        || serial.starts_with('-')
        || serial.chars().any(|ch| {
            !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | ':' | '[' | ']'))
        })
    {
        return Err("ADB 设备序列号无效。".into());
    }
    Ok(())
}

fn is_network_serial(serial: &str) -> bool {
    serial.contains(':') || serial.contains("_adb-tls-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn builds_android_qr_pairing_payload() {
        assert_eq!(
            qr_pairing_payload("kitova-abc123", "secret"),
            "WIFI:T:ADB;S:kitova-abc123;P:secret;;"
        );
    }

    #[test]
    fn renders_qr_svg_without_exposing_text_elements() {
        let svg = render_qr_svg("WIFI:T:ADB;S:kitova-abc123;P:secret;;").unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("fill=\"#ffffff\""));
        assert!(svg.contains("<path"));
        assert!(!svg.contains("<text"));
    }

    #[test]
    fn pairing_input_matches_platform_line_ending() {
        let expected = if cfg!(windows) {
            "123456\r\n"
        } else {
            "123456\n"
        };
        assert_eq!(pairing_stdin_payload("123456"), expected);
    }

    #[test]
    fn qr_password_matches_official_length_and_charset() {
        let password = random_string(12, QR_PASSWORD_CHARSET).unwrap();
        assert_eq!(password.len(), 12);
        assert!(password
            .chars()
            .all(|character| character.is_ascii_alphanumeric()));
    }

    #[test]
    fn pairing_endpoint_probe_accepts_an_open_local_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        assert!(probe_pairing_endpoint(&address.to_string()).is_ok());
    }

    #[test]
    fn secure_random_hex_has_expected_length() {
        assert_eq!(random_hex(8).unwrap().len(), 16);
        assert_eq!(random_hex(12).unwrap().len(), 24);
    }

    #[test]
    fn parses_usb_and_network_devices() {
        let devices = parse_devices(
            "List of devices attached\n\
             R58M123456 device product:beyond1 model:SM_G9730 device:beyond1 transport_id:7\n\
             192.168.1.32:40283 device product:PJZ110 model:PJZ110 device:OP5D0DL1 transport_id:2\n\
             192.168.1.40:5555 offline transport_id:4\n",
        );
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].serial, "R58M123456");
        assert!(!devices[0].network);
        assert_eq!(devices[0].model.as_deref(), Some("SM_G9730"));
        assert_eq!(devices[1].model.as_deref(), Some("PJZ110"));
        assert!(devices[1].network);
        assert_eq!(devices[2].state, "offline");
    }

    #[test]
    fn parses_mdns_connect_and_pairing_services() {
        let services = parse_mdns_services(
            "List of discovered mdns services\n\
             adb-43011FDH2002J5-Xyz _adb-tls-pairing._tcp. 192.168.1.32:37741\n\
             adb-43011FDH2002J5-Abc _adb-tls-connect._tcp. 192.168.1.32:40283\n",
        );
        assert_eq!(services.len(), 2);
        assert_eq!(services[0].kind, "pairing");
        assert_eq!(services[1].kind, "connect");
        assert_eq!(services[1].address, "192.168.1.32:40283");
    }

    #[test]
    fn validates_endpoints_and_pairing_codes() {
        assert!(validate_endpoint("192.168.1.32:40283").is_ok());
        assert!(validate_endpoint("pixel.local:39001").is_ok());
        assert!(validate_endpoint("192.168.1.32").is_err());
        assert!(validate_endpoint("--help").is_err());
        assert!(validate_endpoint("192.168.1.32:0").is_err());
        assert!(validate_endpoint("192.168.1.32:70000").is_err());
        assert!(validate_pairing_code("189541").is_ok());
        assert!(validate_pairing_code("18954").is_err());
        assert!(validate_pairing_code("18954x").is_err());
    }

    #[test]
    fn unescapes_gradle_sdk_path() {
        assert_eq!(
            unescape_property_value(r"C\:\\Users\\jdm\\AppData\\Local\\Android\\Sdk"),
            r"C:\Users\jdm\AppData\Local\Android\Sdk"
        );
    }

    #[test]
    fn removes_windows_verbatim_prefix_from_display_path() {
        #[cfg(target_os = "windows")]
        assert_eq!(
            display_path(Path::new(r"\\?\C:\Android\platform-tools\adb.exe")),
            r"C:\Android\platform-tools\adb.exe"
        );
    }

    #[test]
    fn reads_adb_version_from_modern_output() {
        assert_eq!(
            parse_version(
                "Android Debug Bridge version 1.0.41\nVersion 36.0.0-13206524\nInstalled as C:\\Android\\adb.exe"
            ),
            "36.0.0-13206524"
        );
    }
}
