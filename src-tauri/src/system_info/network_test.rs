//! 目标站点下载测速。
//!
//! 这里测的是“当前网络访问目标站点的下载能力”，不是运营商标称带宽：
//! - 使用 Windows 默认路由和系统代理配置；
//! - 单连接、禁用内容压缩，最多读取 16 MiB 或 8 秒；
//! - 同时记录首字节延迟，便于区分线路慢和目标站点响应慢。

use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::Serialize;

const MAX_DOWNLOAD_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TRANSFER_TIME: Duration = Duration::from_secs(8);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_URL_LENGTH: usize = 2048;

const BAIDU_URL: &str = "https://www.baidu.com/";
const GITHUB_URL: &str = "https://github.com/";
const YOUTUBE_URL: &str = "https://www.youtube.com/";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSpeedTestResult {
    pub provider: String,
    pub requested_url: String,
    pub final_url: String,
    pub status_code: u16,
    pub ttfb_ms: u64,
    pub elapsed_ms: u64,
    pub downloaded_bytes: u64,
    pub content_length_bytes: Option<u64>,
    pub download_mbps: f64,
    /// `completed` / `sizeLimit` / `timeLimit`
    pub stop_reason: String,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
}

fn http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent("Kitova/0.1 (network-speed-test)")
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn resolve_target(provider: &str, custom_url: Option<&str>) -> Result<(String, String), String> {
    let provider = provider.trim().to_ascii_lowercase();
    let (provider, url) = match provider.as_str() {
        "baidu" => ("baidu".to_string(), BAIDU_URL.to_string()),
        "github" => ("github".to_string(), GITHUB_URL.to_string()),
        "youtube" => ("youtube".to_string(), YOUTUBE_URL.to_string()),
        "custom" => {
            let value = custom_url.unwrap_or("").trim();
            if value.is_empty() {
                return Err("请输入要测速的网址".into());
            }
            if value.len() > MAX_URL_LENGTH {
                return Err(format!("网址不能超过 {MAX_URL_LENGTH} 个字符"));
            }
            let parsed = reqwest::Url::parse(value).map_err(|e| format!("网址格式不正确：{e}"))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err("只支持 http:// 或 https:// 网址".into());
            }
            if parsed.host_str().is_none() {
                return Err("网址缺少有效域名或 IP 地址".into());
            }
            if !parsed.username().is_empty() || parsed.password().is_some() {
                return Err("测速网址不能包含用户名或密码".into());
            }
            ("custom".to_string(), parsed.to_string())
        }
        _ => return Err("未知的测速目标".into()),
    };
    Ok((provider, url))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn round_mbps(bytes: u64, duration_secs: f64) -> f64 {
    let seconds = duration_secs.max(0.001);
    ((bytes as f64 * 8.0 / seconds / 1_000_000.0) * 100.0).round() / 100.0
}

async fn run_speed_test(
    provider: &str,
    custom_url: Option<&str>,
) -> Result<NetworkSpeedTestResult, String> {
    let (provider, requested_url) = resolve_target(provider, custom_url)?;
    let started_at_ms = now_ms();
    let request_started = Instant::now();

    let mut response = http()
        .get(&requested_url)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .header(reqwest::header::PRAGMA, "no-cache")
        .send()
        .await
        .map_err(|e| format!("连接目标失败：{e}"))?;
    let ttfb_ms = request_started.elapsed().as_millis() as u64;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("目标返回 HTTP {status}"));
    }

    let final_url = response.url().to_string();
    let content_length_bytes = response.content_length();
    let body_started = Instant::now();
    let mut downloaded_bytes = 0u64;
    let mut stop_reason = "completed";

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("读取响应失败：{e}"))?
    {
        downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
        if downloaded_bytes >= MAX_DOWNLOAD_BYTES {
            stop_reason = "sizeLimit";
            break;
        }
        if body_started.elapsed() >= MAX_TRANSFER_TIME {
            stop_reason = "timeLimit";
            break;
        }
    }

    if downloaded_bytes == 0 {
        return Err("目标返回了空响应，无法测速".into());
    }
    let elapsed = body_started.elapsed();
    let download_mbps = round_mbps(downloaded_bytes, elapsed.as_secs_f64());
    let finished_at_ms = now_ms();

    Ok(NetworkSpeedTestResult {
        provider,
        requested_url,
        final_url,
        status_code: status.as_u16(),
        ttfb_ms,
        elapsed_ms: elapsed.as_millis() as u64,
        downloaded_bytes,
        content_length_bytes,
        download_mbps,
        stop_reason: stop_reason.to_string(),
        started_at_ms,
        finished_at_ms,
    })
}

/// 对预设站点或临时网址做一次单连接下载测速。
#[tauri::command]
pub async fn network_speed_test(
    provider: String,
    url: Option<String>,
) -> Result<NetworkSpeedTestResult, String> {
    run_speed_test(&provider, url.as_deref()).await
}

#[cfg(test)]
mod tests {
    use super::{resolve_target, round_mbps, run_speed_test};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn resolves_presets_and_validates_custom_urls() {
        assert_eq!(
            resolve_target("baidu", None).unwrap().1,
            "https://www.baidu.com/"
        );
        assert_eq!(
            resolve_target("github", None).unwrap().1,
            "https://github.com/"
        );
        assert_eq!(
            resolve_target("youtube", None).unwrap().1,
            "https://www.youtube.com/"
        );
        assert!(
            resolve_target("custom", Some("https://example.com/file.bin"))
                .unwrap()
                .1
                .starts_with("https://example.com/file.bin")
        );
        assert!(resolve_target("custom", Some("ftp://example.com/file")).is_err());
        assert!(resolve_target("custom", Some("https://user:pass@example.com")).is_err());
        assert!(resolve_target("custom", Some("")).is_err());
        assert!(resolve_target("unknown", None).is_err());
    }

    #[test]
    fn converts_bytes_and_duration_to_mbps() {
        assert_eq!(round_mbps(1_000_000, 2.0), 4.0);
        assert_eq!(round_mbps(1_000_000, 0.0), 8_000.0);
    }

    #[test]
    fn performs_a_streaming_download_against_a_local_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let body = vec![b'x'; 512 * 1024];
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        });

        let result = tauri::async_runtime::block_on(run_speed_test(
            "custom",
            Some(&format!("http://{address}/payload")),
        ))
        .expect("本地测速不应失败");
        server.join().unwrap();

        assert_eq!(result.downloaded_bytes, 512 * 1024);
        assert_eq!(result.status_code, 200);
        assert!(result.download_mbps > 0.0);
        assert_eq!(result.stop_reason, "completed");
    }

    #[test]
    #[ignore = "requires live internet access"]
    fn live_github_preset_smoke_test() {
        let result = tauri::async_runtime::block_on(run_speed_test("github", None))
            .expect("GitHub 预设应能完成测速");
        assert!(result.downloaded_bytes > 0);
        assert!(result.download_mbps > 0.0);
    }
}
