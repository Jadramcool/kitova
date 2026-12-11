mod lan;
mod monitor;
mod providers;

use lan::LanController;
use monitor::HardwareSampler;
use providers::{detect_antigravity, AppSettings, ProviderManager};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct App {
    plugin_dir: PathBuf,
    monitor: HardwareSampler,
    providers: Arc<Mutex<ProviderManager>>,
    lan: LanController,
}

impl App {
    fn new(plugin_dir: PathBuf) -> Result<Self, String> {
        Ok(Self {
            plugin_dir,
            monitor: HardwareSampler::start()?,
            providers: Arc::new(Mutex::new(ProviderManager::new())),
            lan: LanController::new(),
        })
    }

    fn handle(&mut self, method: &str, params: Value) -> Result<Value, String> {
        match method {
            "ping" => Ok(json!("pong")),
            "configure" => {
                let settings: AppSettings = serde_json::from_value(
                    params
                        .get("settings")
                        .cloned()
                        .ok_or_else(|| "缺少 settings 参数".to_string())?,
                )
                .map_err(|error| format!("配置解析失败: {error}"))?;
                let response = self
                    .providers
                    .lock()
                    .map_err(|_| "AI 配置锁失败".to_string())?
                    .configure(settings);
                Ok(serde_json::to_value(response).map_err(|error| error.to_string())?)
            }
            "monitor_snapshot" => {
                let snapshot = self.monitor.snapshot()?;
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            "ai_snapshot" => {
                let force = params
                    .get("refresh")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let snapshot = self
                    .providers
                    .lock()
                    .map_err(|_| "AI 状态缓存锁失败".to_string())?
                    .snapshot(force, Duration::from_secs(30));
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            "antigravity_detect" => {
                let command = params
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let response = detect_antigravity(command);
                Ok(serde_json::to_value(response).map_err(|error| error.to_string())?)
            }
            "lan_start" => {
                let port = params
                    .get("port")
                    .and_then(Value::as_u64)
                    .and_then(|value| u16::try_from(value).ok())
                    .unwrap_or(19288);
                let snapshot = self.lan.start(
                    &self.plugin_dir,
                    port,
                    self.monitor.clone(),
                    Arc::clone(&self.providers),
                )?;
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            "lan_stop" => {
                let snapshot = self.lan.stop();
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            "lan_status" => {
                let snapshot = self.lan.status();
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            other => Err(format!("未知方法: {other}")),
        }
    }
}

fn main() {
    eprintln!("[sys-ai-sidecar] 已启动，等待 JSON-RPC 请求…");
    let plugin_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut app = match App::new(plugin_dir) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("[sys-ai-sidecar] 启动失败: {error}");
            return;
        }
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
        let response = match app.handle(&method, params) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32000, "message": error, "atMs": unix_timestamp_ms() }
            }),
        };
        let mut output = stdout.lock();
        if writeln!(output, "{response}").is_err() {
            break;
        }
        let _ = output.flush();
    }

    let _ = app.lan.stop();
    eprintln!("[sys-ai-sidecar] stdin 已关闭，进程退出");
}

fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}
