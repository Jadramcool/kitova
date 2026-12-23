use crate::{
    media::MediaTracker, monitor::HardwareSampler, providers::ProviderManager,
    weather::WeatherManager,
};
use base64::Engine;
use if_addrs::get_if_addrs;
use qrcode::{render::svg, QrCode};
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TOKEN_COOKIE: &str = "kitova_sysai_token";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSnapshot {
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub url: Option<String>,
    pub local_ips: Vec<String>,
    pub qr_data_url: Option<String>,
    pub started_at_ms: Option<u64>,
    pub request_count: u64,
    pub last_access_at_ms: Option<u64>,
    pub error: Option<String>,
}

struct LanMetrics {
    started_at_ms: u64,
    request_count: AtomicU64,
    last_access_at_ms: AtomicU64,
}

struct LanRuntime {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    status: LanSnapshot,
    metrics: Arc<LanMetrics>,
}

pub struct LanController {
    runtime: Option<LanRuntime>,
}

impl LanController {
    pub fn new() -> Self {
        Self { runtime: None }
    }

    pub fn is_running(&self) -> bool {
        self.runtime.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        plugin_dir: &Path,
        port: u16,
        preferred_token: Option<&str>,
        monitor: HardwareSampler,
        media: MediaTracker,
        weather: WeatherManager,
        providers: Arc<Mutex<ProviderManager>>,
    ) -> Result<LanSnapshot, String> {
        if let Some(runtime) = self.runtime.as_ref() {
            return Ok(snapshot_from_runtime(runtime));
        }
        if !(1024..=65535).contains(&port) {
            return Err("端口需在 1024–65535 之间".into());
        }
        let mobile_index = plugin_dir.join("mobile").join("index.html");
        if !mobile_index.is_file() {
            return Err("缺少手机端页面资源，请重新构建或安装插件包".into());
        }

        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
            .map_err(|error| format!("无法监听端口 {port}: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("配置局域网监听失败: {error}"))?;
        let local_ips = local_ipv4_addresses();
        let address = local_ips
            .first()
            .cloned()
            .unwrap_or_else(|| "127.0.0.1".into());
        let token = match preferred_token.map(str::trim).filter(|t| is_valid_token(t)) {
            Some(saved) => saved.to_string(),
            None => random_token()?,
        };
        let url = format!("http://{address}:{port}/?token={token}");
        let qr_data_url = qr_data_url(&url)?;
        let started_at_ms = unix_timestamp_ms();
        let stop = Arc::new(AtomicBool::new(false));
        let metrics = Arc::new(LanMetrics {
            started_at_ms,
            request_count: AtomicU64::new(0),
            last_access_at_ms: AtomicU64::new(0),
        });

        let server_stop = Arc::clone(&stop);
        let server_metrics = Arc::clone(&metrics);
        let server_token = token.clone();
        let server_dir = plugin_dir.to_path_buf();
        let server_monitor = monitor;
        let server_media = media;
        let server_weather = weather.clone();
        let server_providers = Arc::clone(&providers);
        let join = thread::spawn(move || {
            serve_loop(
                listener,
                server_stop,
                server_token,
                server_dir,
                server_monitor,
                server_media,
                server_weather,
                server_providers,
                server_metrics,
            );
        });

        let _ = weather.snapshot(false);
        let _ = ProviderManager::snapshot_cached_or_background(&providers, Duration::from_secs(60));

        let status = LanSnapshot {
            running: true,
            port,
            token,
            url: Some(url),
            local_ips,
            qr_data_url: Some(qr_data_url),
            started_at_ms: Some(started_at_ms),
            request_count: 0,
            last_access_at_ms: None,
            error: None,
        };
        self.runtime = Some(LanRuntime {
            stop,
            join: Some(join),
            status: status.clone(),
            metrics,
        });
        Ok(status)
    }

    pub fn stop(&mut self) -> LanSnapshot {
        let Some(mut runtime) = self.runtime.take() else {
            return stopped_snapshot(19288);
        };
        runtime.stop.store(true, Ordering::SeqCst);
        if let Some(join) = runtime.join.take() {
            let _ = join.join();
        }
        let mut status = stopped_snapshot(runtime.status.port);
        status.local_ips = runtime.status.local_ips;
        status.request_count = runtime.metrics.request_count.load(Ordering::Relaxed);
        let last = runtime.metrics.last_access_at_ms.load(Ordering::Relaxed);
        status.last_access_at_ms = (last > 0).then_some(last);
        status
    }

    pub fn rotate_token(
        &mut self,
        plugin_dir: &Path,
        monitor: HardwareSampler,
        media: MediaTracker,
        weather: WeatherManager,
        providers: Arc<Mutex<ProviderManager>>,
    ) -> Result<LanSnapshot, String> {
        let Some(runtime) = self.runtime.as_ref() else {
            return Err("局域网服务未运行".into());
        };
        let port = runtime.status.port;
        self.stop();
        self.start(plugin_dir, port, None, monitor, media, weather, providers)
    }

    pub fn status(&self) -> LanSnapshot {
        self.runtime
            .as_ref()
            .map(snapshot_from_runtime)
            .unwrap_or_else(|| stopped_snapshot(19288))
    }
}

impl Drop for LanController {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.stop.store(true, Ordering::SeqCst);
            if let Some(join) = runtime.join.take() {
                let _ = join.join();
            }
        }
    }
}

fn snapshot_from_runtime(runtime: &LanRuntime) -> LanSnapshot {
    let mut status = runtime.status.clone();
    status.request_count = runtime.metrics.request_count.load(Ordering::Relaxed);
    let last = runtime.metrics.last_access_at_ms.load(Ordering::Relaxed);
    status.last_access_at_ms = (last > 0).then_some(last);
    status
}

fn stopped_snapshot(port: u16) -> LanSnapshot {
    LanSnapshot {
        running: false,
        port,
        token: String::new(),
        url: None,
        local_ips: Vec::new(),
        qr_data_url: None,
        started_at_ms: None,
        request_count: 0,
        last_access_at_ms: None,
        error: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn serve_loop(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    token: String,
    plugin_dir: PathBuf,
    monitor: HardwareSampler,
    media: MediaTracker,
    weather: WeatherManager,
    providers: Arc<Mutex<ProviderManager>>,
    metrics: Arc<LanMetrics>,
) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let connection_token = token.clone();
                let connection_dir = plugin_dir.clone();
                let connection_monitor = monitor.clone();
                let connection_media = media.clone();
                let connection_weather = weather.clone();
                let connection_providers = Arc::clone(&providers);
                let connection_metrics = Arc::clone(&metrics);
                thread::spawn(move || {
                    let _ = handle_connection(
                        stream,
                        &connection_token,
                        &connection_dir,
                        &connection_monitor,
                        &connection_media,
                        &connection_weather,
                        &connection_providers,
                        &connection_metrics,
                    );
                });
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(75));
            }
            Err(_) => break,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    plugin_dir: &Path,
    monitor: &HardwareSampler,
    media: &MediaTracker,
    weather: &WeatherManager,
    providers: &Arc<Mutex<ProviderManager>>,
    metrics: &LanMetrics,
) -> Result<(), String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|error| error.to_string())?);
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .map_err(|error| error.to_string())?;
    let mut cookie_header = String::new();
    loop {
        let mut header_line = String::new();
        let read = reader
            .read_line(&mut header_line)
            .map_err(|error| error.to_string())?;
        if read == 0 || header_line == "\r\n" || header_line == "\n" {
            break;
        }
        if let Some((name, value)) = header_line.split_once(':') {
            if name.eq_ignore_ascii_case("cookie") {
                cookie_header = value.trim().to_string();
            }
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    if method != "GET" {
        return write_response(
            &mut stream,
            405,
            "text/plain; charset=utf-8",
            b"Method Not Allowed",
            false,
            None,
        );
    }
    let (path, token) = split_target(target);
    let cookie_token = token_from_cookie(&cookie_header).unwrap_or("");
    if !request_authorized(expected_token, token, cookie_token) {
        return write_response(
            &mut stream,
            401,
            "text/html; charset=utf-8",
            "<!doctype html><meta charset=utf-8><title>401</title><h1>访问令牌无效</h1><p>请重新扫描桌面端二维码。</p>".as_bytes(),
            false,
            None,
        );
    }

    if path == "/api/snapshot" {
        metrics.request_count.fetch_add(1, Ordering::Relaxed);
        metrics
            .last_access_at_ms
            .store(unix_timestamp_ms(), Ordering::Relaxed);
        let hardware = monitor.snapshot()?;
        let ai =
            ProviderManager::snapshot_cached_or_background(providers, Duration::from_secs(60))?;
        let display = providers
            .lock()
            .map_err(|_| "配置锁失败".to_string())?
            .mobile_settings();
        let weather_snapshot = if display.show_weather {
            Some(weather.snapshot(false))
        } else {
            None
        };
        let media_snapshot = if display.show_media {
            Some(media.snapshot())
        } else {
            None
        };
        let payload = json!({
            "hardware": hardware,
            "ai": ai,
            "weather": weather_snapshot,
            "media": media_snapshot,
            "display": display,
            "lan": {
                "running": true,
                "requestCount": metrics.request_count.load(Ordering::Relaxed),
                "startedAtMs": metrics.started_at_ms,
                "lastAccessAtMs": metrics.last_access_at_ms.load(Ordering::Relaxed),
            },
            "generatedAtMs": unix_timestamp_ms(),
        });
        let body = serde_json::to_vec(&payload).map_err(|error| error.to_string())?;
        return write_response(
            &mut stream,
            200,
            "application/json; charset=utf-8",
            &body,
            false,
            None,
        );
    }

    let relative = match path {
        "/" | "/index.html" => Some("index.html"),
        "/styles.css" => Some("styles.css"),
        "/app.js" => Some("app.js"),
        "/favicon.svg" => Some("favicon.svg"),
        _ => None,
    };
    let Some(relative) = relative else {
        return write_response(
            &mut stream,
            404,
            "text/plain; charset=utf-8",
            b"Not Found",
            false,
            None,
        );
    };
    let file_path = plugin_dir.join("mobile").join(relative);
    let body = match fs::read(&file_path) {
        Ok(body) => body,
        Err(_) => {
            return write_response(
                &mut stream,
                404,
                "text/plain; charset=utf-8",
                b"Not Found",
                false,
                None,
            )
        }
    };
    write_response(
        &mut stream,
        200,
        content_type(relative),
        &body,
        relative == "index.html",
        (relative == "index.html").then_some(expected_token),
    )
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    html_page: bool,
    set_cookie: Option<&str>,
) -> Result<(), String> {
    let reason = match status {
        200 => "OK",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let csp = if html_page {
        "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'"
    } else {
        "default-src 'none'"
    };
    let cookie = set_cookie
        .map(|token| {
            format!(
                "Set-Cookie: {TOKEN_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=28800\r\n"
            )
        })
        .unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: {csp}\r\n{cookie}Connection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|error| error.to_string())
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn token_from_cookie(cookie_header: &str) -> Option<&str> {
    cookie_header.split(';').find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == TOKEN_COOKIE && !value.is_empty()).then_some(value)
    })
}

fn request_authorized(expected: &str, query_token: &str, cookie_token: &str) -> bool {
    token_matches(expected, query_token) || token_matches(expected, cookie_token)
}

fn split_target(target: &str) -> (&str, &str) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let token = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
        .unwrap_or("");
    (path, token)
}

fn token_matches(expected: &str, supplied: &str) -> bool {
    if expected.len() != supplied.len() || expected.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in expected.bytes().zip(supplied.bytes()) {
        diff |= left ^ right;
    }
    diff == 0
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 18];
    getrandom::fill(&mut bytes).map_err(|error| format!("生成访问令牌失败: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn qr_data_url(url: &str) -> Result<String, String> {
    let code = QrCode::new(url.as_bytes()).map_err(|error| format!("生成二维码失败: {error}"))?;
    let image = code
        .render::<svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(svg::Color("#111827"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(format!(
        "data:image/svg+xml;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(image.as_bytes())
    ))
}

fn local_ipv4_addresses() -> Vec<String> {
    let mut addresses = get_if_addrs()
        .unwrap_or_else(|_| Vec::new())
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_link_local() => Some(ip),
            _ => None,
        })
        .collect::<Vec<Ipv4Addr>>();
    addresses.sort_by_key(|ip| ip_rank(*ip));
    addresses.dedup();
    addresses.into_iter().map(|ip| ip.to_string()).collect()
}

fn ip_rank(ip: Ipv4Addr) -> u8 {
    let octets = ip.octets();
    if octets[0] == 192 && octets[1] == 168 {
        0
    } else if octets[0] == 10 {
        1
    } else if octets[0] == 172 && (16..=31).contains(&octets[1]) {
        2
    } else {
        3
    }
}

fn is_valid_token(token: &str) -> bool {
    (16..=64).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_path_and_token() {
        assert_eq!(split_target("/?token=abc"), ("/", "abc"));
        assert_eq!(
            split_target("/api/snapshot?x=1&token=def"),
            ("/api/snapshot", "def")
        );
    }

    #[test]
    fn token_comparison_rejects_empty_and_mismatch() {
        assert!(token_matches("secret", "secret"));
        assert!(!token_matches("secret", "secrez"));
        assert!(!token_matches("", ""));
    }

    #[test]
    fn cookie_token_is_extracted_and_authorizes_subresources() {
        let cookie = "other=1; kitova_sysai_token=secret; theme=dark";
        assert_eq!(token_from_cookie(cookie), Some("secret"));
        assert!(request_authorized("secret", "", "secret"));
        assert!(request_authorized("secret", "secret", ""));
        assert!(!request_authorized("secret", "", "wrong"));
    }

    #[test]
    fn private_addresses_are_ranked_before_public_addresses() {
        assert!(ip_rank(Ipv4Addr::new(192, 168, 1, 10)) < ip_rank(Ipv4Addr::new(8, 8, 8, 8)));
        assert!(ip_rank(Ipv4Addr::new(10, 0, 0, 8)) < ip_rank(Ipv4Addr::new(172, 32, 0, 1)));
    }

    #[test]
    fn validates_remembered_lan_tokens() {
        assert!(is_valid_token("0123456789abcdef0123456789abcdef"));
        assert!(!is_valid_token("short"));
        assert!(!is_valid_token("0123456789abcdef-invalid-symbol"));
    }
}
