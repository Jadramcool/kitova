use super::*;

use std::io::{BufRead, BufReader};
use std::process::Command;

pub struct DevToolsRuntime {
    pub(super) process: OwnedProcess,
    source_uri: String,
    info: DevToolsInfo,
}

impl Session {
    pub fn ensure_devtools(&self) -> Result<DevToolsInfo, String> {
        let raw_uri = self
            .runtime
            .lock()
            .map_err(|_| "会话状态锁已中毒")?
            .service_uri
            .clone()
            .ok_or("当前会话还没有 VM Service URI")?;
        let service_uri = devtools_http_service_uri(&raw_uri)?;
        let websocket_uri = devtools_websocket_service_uri(&raw_uri)?;
        let dart = Path::new(&self.sdk_path)
            .join("bin/cache/dart-sdk/bin")
            .join(if cfg!(windows) { "dart.exe" } else { "dart" });

        let mut devtools = self.devtools.lock().map_err(|_| "DevTools 锁已中毒")?;
        let reusable = if let Some(runtime) = devtools.as_mut() {
            if runtime.source_uri == service_uri
                && runtime.process.try_wait().ok().flatten().is_none()
            {
                Some(runtime.info.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(info) = reusable {
            return Ok(info);
        }
        if let Some(mut previous) = devtools.take() {
            let _ = previous.process.terminate(Duration::from_millis(300));
        }

        let mut command = Command::new(dart);
        command
            .args([
                "devtools",
                "--machine",
                "--host=127.0.0.1",
                "--port=0",
                "--no-launch-browser",
                &service_uri,
            ])
            .env("FLUTTER_ROOT", &self.sdk_path);
        let mut process = OwnedProcess::spawn_command(command)?;
        let stdout = process.take_stdout().ok_or("无法读取 DevTools stdout")?;
        if let Some(stderr) = process.take_stderr() {
            let logs = Arc::clone(&self.logs);
            spawn_text_reader(stderr, "stderr", move |_, text| {
                if let Ok(mut logs) = logs.lock() {
                    logs.push("stderr", format!("[DevTools] {text}"));
                }
            });
        }
        let (ready_tx, ready_rx) = sync_channel(1);
        let stdout_logs = Arc::clone(&self.logs);
        thread::spawn(move || {
            read_devtools_output(stdout, stdout_logs, websocket_uri, ready_tx);
        });
        let info = match ready_rx.recv_timeout(Duration::from_secs(20)) {
            Ok(Ok(info)) => info,
            Ok(Err(error)) => {
                let _ = process.terminate(Duration::from_millis(300));
                return Err(error);
            }
            Err(_) => {
                let _ = process.terminate(Duration::from_millis(300));
                return Err("等待 DevTools 服务启动超时（20s）".into());
            }
        };
        *devtools = Some(DevToolsRuntime {
            process,
            source_uri: service_uri,
            info: info.clone(),
        });
        Ok(info)
    }

    pub fn open_devtools_external(&self) -> Result<DevToolsInfo, String> {
        let info = self.ensure_devtools()?;
        open_external_url(&info.url)?;
        Ok(info)
    }
}

fn read_devtools_output(
    stdout: std::process::ChildStdout,
    logs: SharedLogBuffer,
    service_uri: String,
    ready_tx: SyncSender<Result<DevToolsInfo, String>>,
) {
    let mut ready_tx = Some(ready_tx);
    let reader = BufReader::new(stdout);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        if let Ok(mut logs) = logs.lock() {
            logs.push("system", format!("[DevTools] {line}"));
        }
        let Some(info) = devtools_info_from_machine_line(&line, &service_uri) else {
            continue;
        };
        if let Some(tx) = ready_tx.take() {
            let _ = tx.send(Ok(info));
        }
    }
    if let Some(tx) = ready_tx {
        let _ = tx.send(Err("DevTools 服务在就绪前退出".into()));
    }
}

fn devtools_http_service_uri(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("VM Service URI 为空".into());
    }
    let mut normalized = if let Some(rest) = trimmed.strip_prefix("ws://") {
        format!("http://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        return Err(format!("DevTools 不支持 VM Service URI：{trimmed}"));
    };
    if let Some(base) = normalized.strip_suffix("/ws/") {
        normalized = format!("{base}/");
    } else if let Some(base) = normalized.strip_suffix("/ws") {
        normalized = format!("{base}/");
    }
    Ok(normalized)
}

fn devtools_websocket_service_uri(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("VM Service URI 为空".into());
    }
    let normalized = if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        trimmed.to_owned()
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else {
        return Err(format!("DevTools 不支持 VM Service URI：{trimmed}"));
    };
    if normalized.ends_with("/ws") || normalized.ends_with("/ws/") {
        Ok(normalized)
    } else if normalized.ends_with('/') {
        Ok(format!("{normalized}ws"))
    } else {
        Ok(format!("{normalized}/ws"))
    }
}

fn devtools_info_from_machine_line(line: &str, service_uri: &str) -> Option<DevToolsInfo> {
    let event = serde_json::from_str::<Value>(line).ok()?;
    if event.get("event").and_then(Value::as_str) != Some("server.started") {
        return None;
    }
    let params = event.get("params")?;
    let port = u16::try_from(params.get("port")?.as_u64()?).ok()?;
    let host = params
        .get("host")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("127.0.0.1");
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    Some(DevToolsInfo {
        url: format!(
            "http://{host}:{port}/?uri={}",
            encode_url_component(service_uri)
        ),
        port,
    })
}

fn encode_url_component(value: &str) -> String {
    let mut output = String::with_capacity(value.len() * 3);
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte as char);
        } else {
            output.push('%');
            output.push(
                char::from_digit((byte >> 4) as u32, 16)
                    .unwrap()
                    .to_ascii_uppercase(),
            );
            output.push(
                char::from_digit((byte & 0x0f) as u32, 16)
                    .unwrap()
                    .to_ascii_uppercase(),
            );
        }
    }
    output
}

fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| format!("打开外部浏览器失败：{error}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|error| format!("打开外部浏览器失败：{error}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|error| format!("打开外部浏览器失败：{error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_websocket_service_uri_for_devtools() {
        assert_eq!(
            devtools_http_service_uri("ws://127.0.0.1:58064/token/ws").unwrap(),
            "http://127.0.0.1:58064/token/"
        );
        assert_eq!(
            devtools_http_service_uri("wss://example.test/token/ws/").unwrap(),
            "https://example.test/token/"
        );
        assert_eq!(
            devtools_http_service_uri("http://127.0.0.1:58064/token/").unwrap(),
            "http://127.0.0.1:58064/token/"
        );
        assert_eq!(
            devtools_websocket_service_uri("http://127.0.0.1:58064/token/").unwrap(),
            "ws://127.0.0.1:58064/token/ws"
        );
        assert_eq!(
            devtools_websocket_service_uri("wss://example.test/token/ws").unwrap(),
            "wss://example.test/token/ws"
        );
    }

    #[test]
    fn parses_devtools_server_started_event() {
        let info = devtools_info_from_machine_line(
            r#"{"event":"server.started","params":{"host":"127.0.0.1","port":64682}}"#,
            "ws://127.0.0.1:58064/token/ws",
        )
        .unwrap();
        assert_eq!(info.port, 64682);
        assert_eq!(
            info.url,
            "http://127.0.0.1:64682/?uri=ws%3A%2F%2F127.0.0.1%3A58064%2Ftoken%2Fws"
        );
    }

    #[test]
    fn ignores_non_ready_devtools_events() {
        assert!(devtools_info_from_machine_line(
            r#"{"event":"server.dtdStarted","params":{"uri":"ws://127.0.0.1:1/token"}}"#,
            "ws://127.0.0.1:58064/token/ws",
        )
        .is_none());
    }
}
