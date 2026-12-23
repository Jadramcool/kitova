mod lan;
mod media;
mod monitor;
mod providers;
mod weather;

use lan::LanController;
use media::MediaTracker;
use monitor::HardwareSampler;
use providers::{detect_antigravity, AppSettings, ProviderManager};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use weather::WeatherManager;

struct App {
    plugin_dir: PathBuf,
    monitor: HardwareSampler,
    media: MediaTracker,
    weather: WeatherManager,
    providers: Arc<Mutex<ProviderManager>>,
    lan: LanController,
}

impl App {
    fn new(plugin_dir: PathBuf) -> Result<Self, String> {
        Ok(Self {
            plugin_dir,
            monitor: HardwareSampler::start()?,
            media: MediaTracker::start(),
            weather: WeatherManager::new(),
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
                self.weather.configure(settings.weather.clone());
                let response = self
                    .providers
                    .lock()
                    .map_err(|_| "AI 配置锁失败".to_string())?
                    .configure(settings);
                let _ = self.weather.snapshot(true);
                Ok(serde_json::to_value(response).map_err(|error| error.to_string())?)
            }
            "monitor_snapshot" => {
                let snapshot = self.monitor.snapshot()?;
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            "companion_snapshot" => {
                let refresh_weather = params
                    .get("refreshWeather")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let weather = self.weather.snapshot(refresh_weather);
                let media = self.media.snapshot();
                Ok(json!({
                    "weather": weather,
                    "media": media,
                }))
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
                let token = params
                    .get("token")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let snapshot = self.lan.start(
                    &self.plugin_dir,
                    port,
                    token,
                    self.monitor.clone(),
                    self.media.clone(),
                    self.weather.clone(),
                    Arc::clone(&self.providers),
                )?;
                Ok(serde_json::to_value(snapshot).map_err(|error| error.to_string())?)
            }
            "lan_rotate_token" => {
                let snapshot = self.lan.rotate_token(
                    &self.plugin_dir,
                    self.monitor.clone(),
                    self.media.clone(),
                    self.weather.clone(),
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
            "background_status" => {
                let keep_alive_on_close = self
                    .providers
                    .lock()
                    .map(|manager| manager.keep_alive_on_close())
                    .unwrap_or(true);
                let lan_running = self.lan.is_running();
                Ok(json!({
                    "keepAlive": lan_running && keep_alive_on_close,
                    "lanRunning": lan_running,
                }))
            }
            "background_start" => {
                let Some(storage) = params.get("storage").filter(|value| !value.is_null()) else {
                    return Ok(json!({ "keepAlive": false }));
                };
                let Ok(settings) = serde_json::from_value::<AppSettings>(storage.clone()) else {
                    return Ok(json!({ "keepAlive": false }));
                };
                self.weather.configure(settings.weather.clone());
                let auto_start = settings.lan.auto_start;
                let port = if (1024..=65535).contains(&settings.lan_port) {
                    settings.lan_port
                } else {
                    19288
                };
                let preferred_token = settings
                    .lan
                    .remember_token
                    .then(|| settings.lan.saved_token.trim().to_string())
                    .filter(|value| !value.is_empty());
                self.providers
                    .lock()
                    .map_err(|_| "AI 配置锁失败".to_string())?
                    .configure(settings);
                let _ = self.weather.snapshot(false);

                if !auto_start {
                    return Ok(json!({ "keepAlive": false }));
                }
                match self.lan.start(
                    &self.plugin_dir,
                    port,
                    preferred_token.as_deref(),
                    self.monitor.clone(),
                    self.media.clone(),
                    self.weather.clone(),
                    Arc::clone(&self.providers),
                ) {
                    Ok(snapshot) => Ok(json!({
                        "keepAlive": true,
                        "port": snapshot.port,
                    })),
                    Err(error) => {
                        eprintln!("[sys-ai-sidecar] 后台自启局域网失败: {error}");
                        Ok(json!({
                            "keepAlive": false,
                            "error": error,
                        }))
                    }
                }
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
