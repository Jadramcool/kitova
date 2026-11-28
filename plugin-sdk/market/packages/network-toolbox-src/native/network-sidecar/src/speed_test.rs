//! 有界下载 / 上传测速任务。
//!
//! 前端通过 start / poll / cancel 三个短请求驱动一次后台传输。
//! 下载支持 1 / 4 / 8 个并发连接；上传固定单连接。所有响应体都只进入内存，
//! 不会落盘。测速期间按 100 ms 采样，提供最近 5 秒速度和末段稳定速度。

use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::blocking::{Body, Client};
use reqwest::header;
use serde_json::{json, Value};

const DEFAULT_DURATION_SECONDS: u64 = 30;
const ALLOWED_DURATIONS: [u64; 3] = [10, 20, 30];
const ALLOWED_THREADS: [usize; 3] = [1, 4, 8];
const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const ROLLING_WINDOW_MS: u64 = 5_000;
const LONG_STABLE_WINDOW_SECONDS: u64 = 15;
const DOWNLOAD_BATCH_BYTES: u64 = 64 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
const UPLOAD_CHUNK_BYTES: usize = 64 * 1024;
const MAX_URL_LENGTH: usize = 2048;

const TUNA_URL: &str = "https://mirrors.tuna.tsinghua.edu.cn/ubuntu-releases/24.04/ubuntu-24.04.3-live-server-amd64.iso";
const CLOUDFLARE_DOWNLOAD_URL: &str = "https://speed.cloudflare.com/__down?bytes=67108864";
const CLOUDFLARE_UPLOAD_URL: &str = "https://speed.cloudflare.com/__up";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpeedMode {
    Download,
    Upload,
}

impl SpeedMode {
    fn parse(value: Option<&str>) -> Result<Self, String> {
        match value
            .unwrap_or("download")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "download" => Ok(Self::Download),
            "upload" => Ok(Self::Upload),
            _ => Err("未知的测速方向".into()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Upload => "upload",
        }
    }
}

#[derive(Clone)]
struct SpeedTarget {
    job_id: u64,
    mode: SpeedMode,
    provider: String,
    url: String,
    duration_seconds: u64,
    threads: usize,
}

#[derive(Clone, Default)]
struct JobState {
    job_id: u64,
    mode: String,
    duration_seconds: u64,
    threads: usize,
    status: String,
    provider: String,
    requested_url: String,
    final_url: String,
    status_code: Option<u16>,
    ttfb_ms: Option<u64>,
    elapsed_ms: u64,
    transferred_bytes: u64,
    content_length_bytes: Option<u64>,
    transfer_mbps: f64,
    instant_mbps: f64,
    average_mbps: f64,
    stable_mbps: f64,
    stable_window_seconds: u64,
    failed_threads: usize,
    stop_reason: String,
    error: String,
    started_at_ms: u64,
    finished_at_ms: Option<u64>,
    cancel: Option<Arc<AtomicBool>>,
}

#[derive(Clone, Copy)]
struct SpeedSample {
    elapsed_ms: u64,
    bytes: u64,
}

static SPEED_JOB: OnceLock<Mutex<Option<JobState>>> = OnceLock::new();
static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);

fn speed_job() -> &'static Mutex<Option<JobState>> {
    SPEED_JOB.get_or_init(|| Mutex::new(None))
}

fn http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent("Kitova-NetworkToolbox/1.4 (speed-test)")
            .build()
            .unwrap_or_else(|_| Client::new())
    })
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

fn parse_duration(value: Option<u64>) -> Result<u64, String> {
    let duration = value.unwrap_or(DEFAULT_DURATION_SECONDS);
    if ALLOWED_DURATIONS.contains(&duration) {
        Ok(duration)
    } else {
        Err("测速时长只支持 10、20 或 30 秒".into())
    }
}

fn parse_threads(value: Option<u64>) -> Result<usize, String> {
    let threads = value.unwrap_or(1) as usize;
    if ALLOWED_THREADS.contains(&threads) {
        Ok(threads)
    } else {
        Err("下载线程数只支持 1、4 或 8".into())
    }
}

fn byte_limit(mode: SpeedMode, duration_seconds: u64) -> u64 {
    let mib = 1024 * 1024;
    match (mode, duration_seconds) {
        (SpeedMode::Download, 10) => 1024 * mib,
        (SpeedMode::Download, 20) => 2048 * mib,
        (SpeedMode::Download, _) => 4096 * mib,
        (SpeedMode::Upload, 10) => 256 * mib,
        (SpeedMode::Upload, 20) => 512 * mib,
        (SpeedMode::Upload, _) => 1024 * mib,
    }
}

fn stable_window_seconds(duration_seconds: u64) -> u64 {
    duration_seconds.min(LONG_STABLE_WINDOW_SECONDS)
}

fn window_speed(
    samples: &VecDeque<SpeedSample>,
    window_ms: u64,
    current_elapsed_ms: u64,
    current_bytes: u64,
) -> f64 {
    let Some(first) = samples
        .iter()
        .find(|sample| sample.elapsed_ms >= current_elapsed_ms.saturating_sub(window_ms))
    else {
        return 0.0;
    };
    let elapsed_ms = current_elapsed_ms.saturating_sub(first.elapsed_ms);
    let bytes = current_bytes.saturating_sub(first.bytes);
    if bytes == 0 || elapsed_ms < 100 {
        return 0.0;
    }
    round_mbps(bytes, elapsed_ms as f64 / 1000.0)
}

fn resolve_custom_url(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("请输入要测速的网址".into());
    }
    if value.len() > MAX_URL_LENGTH {
        return Err(format!("网址不能超过 {MAX_URL_LENGTH} 个字符"));
    }
    let parsed = reqwest::Url::parse(value).map_err(|error| format!("网址格式不正确：{error}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("只支持 http:// 或 https:// 网址".into());
    }
    if parsed.host_str().is_none() {
        return Err("网址缺少有效域名或 IP 地址".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("测速网址不能包含用户名或密码".into());
    }
    Ok(parsed.to_string())
}

fn resolve_target(
    mode: SpeedMode,
    provider: &str,
    custom_url: Option<&str>,
    duration_seconds: u64,
    threads: usize,
) -> Result<SpeedTarget, String> {
    let provider = provider.trim().to_ascii_lowercase();
    match mode {
        SpeedMode::Download => {
            let (provider, url) = match provider.as_str() {
                "tuna" | "tsinghua" => ("tuna".to_string(), TUNA_URL.to_string()),
                "cloudflare" => (
                    "cloudflare".to_string(),
                    CLOUDFLARE_DOWNLOAD_URL.to_string(),
                ),
                "custom" => (
                    "custom".to_string(),
                    resolve_custom_url(custom_url.unwrap_or(""))?,
                ),
                _ => return Err("未知的下载测速目标".into()),
            };
            Ok(SpeedTarget {
                job_id: 0,
                mode,
                provider,
                url,
                duration_seconds,
                threads,
            })
        }
        SpeedMode::Upload => match provider.as_str() {
            "cloudflare" => Ok(SpeedTarget {
                job_id: 0,
                mode,
                provider: "cloudflare".into(),
                url: CLOUDFLARE_UPLOAD_URL.into(),
                duration_seconds,
                threads: 1,
            }),
            _ => Err("上传测速目前只支持 Cloudflare 节点".into()),
        },
    }
}

fn is_running(status: &str) -> bool {
    matches!(
        status,
        "connecting" | "downloading" | "uploading" | "cancelling"
    )
}

fn state_byte_limit(state: &JobState) -> u64 {
    let mode = if state.mode == SpeedMode::Upload.as_str() {
        SpeedMode::Upload
    } else {
        SpeedMode::Download
    };
    byte_limit(mode, state.duration_seconds)
}

fn progress_percent(value: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    ((value as f64 / total as f64) * 1000.0).round() / 10.0
}

fn snapshot(state: Option<&JobState>) -> Value {
    let Some(state) = state else {
        return json!({
            "mode": null,
            "durationSeconds": DEFAULT_DURATION_SECONDS,
            "threads": 1,
            "status": "idle",
            "provider": null,
            "requestedUrl": null,
            "finalUrl": null,
            "statusCode": null,
            "ttfbMs": null,
            "elapsedMs": 0,
            "transferredBytes": 0,
            "contentLengthBytes": null,
            "transferMbps": 0.0,
            "instantMbps": 0.0,
            "averageMbps": 0.0,
            "stableMbps": 0.0,
            "stableWindowSeconds": stable_window_seconds(DEFAULT_DURATION_SECONDS),
            "failedThreads": 0,
            "stopReason": null,
            "error": null,
            "startedAtMs": null,
            "finishedAtMs": null,
            "byteLimitBytes": byte_limit(SpeedMode::Download, DEFAULT_DURATION_SECONDS),
            "timeLimitMs": DEFAULT_DURATION_SECONDS * 1000,
            "timeProgressPercent": 0.0,
            "flowProgressPercent": 0.0,
        });
    };
    let byte_limit = state_byte_limit(state);
    let time_limit_ms = state.duration_seconds.saturating_mul(1000);
    json!({
        "mode": state.mode,
        "durationSeconds": state.duration_seconds,
        "threads": state.threads,
        "status": state.status,
        "provider": state.provider,
        "requestedUrl": state.requested_url,
        "finalUrl": state.final_url,
        "statusCode": state.status_code,
        "ttfbMs": state.ttfb_ms,
        "elapsedMs": state.elapsed_ms,
        "transferredBytes": state.transferred_bytes,
        "contentLengthBytes": state.content_length_bytes,
        "transferMbps": state.transfer_mbps,
        "instantMbps": state.instant_mbps,
        "averageMbps": state.average_mbps,
        "stableMbps": state.stable_mbps,
        "stableWindowSeconds": state.stable_window_seconds,
        "failedThreads": state.failed_threads,
        "stopReason": if state.stop_reason.is_empty() { None } else { Some(&state.stop_reason) },
        "error": if state.error.is_empty() { None } else { Some(&state.error) },
        "startedAtMs": state.started_at_ms,
        "finishedAtMs": state.finished_at_ms,
        "byteLimitBytes": byte_limit,
        "timeLimitMs": time_limit_ms,
        "timeProgressPercent": progress_percent(state.elapsed_ms.min(time_limit_ms), time_limit_ms),
        "flowProgressPercent": progress_percent(state.transferred_bytes.min(byte_limit), byte_limit),
    })
}

fn update_job_state(job_id: u64, update: impl FnOnce(&mut JobState)) {
    let mut guard = speed_job()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(state) = guard.as_mut() {
        if state.job_id == job_id {
            update(state);
        }
    }
}

pub fn start(params: Value) -> Result<Value, String> {
    let mode = SpeedMode::parse(params.get("mode").and_then(Value::as_str))?;
    let duration_seconds = parse_duration(params.get("durationSeconds").and_then(Value::as_u64))?;
    let threads = parse_threads(params.get("threads").and_then(Value::as_u64))?;
    let provider = params
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let custom_url = params.get("url").and_then(Value::as_str);
    let mut target = resolve_target(mode, provider, custom_url, duration_seconds, threads)?;
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    target.job_id = job_id;

    let mut guard = speed_job()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard
        .as_ref()
        .is_some_and(|state| is_running(&state.status))
    {
        return Err("已有测速任务正在进行".into());
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let state = JobState {
        job_id,
        mode: target.mode.as_str().into(),
        duration_seconds: target.duration_seconds,
        threads: target.threads,
        status: "connecting".into(),
        provider: target.provider.clone(),
        requested_url: target.url.clone(),
        stable_window_seconds: stable_window_seconds(target.duration_seconds),
        started_at_ms: now_ms(),
        cancel: Some(Arc::clone(&cancel)),
        ..JobState::default()
    };
    let initial = snapshot(Some(&state));
    *guard = Some(state);
    drop(guard);

    thread::spawn(move || match target.mode {
        SpeedMode::Download => run_download(target, cancel),
        SpeedMode::Upload => run_upload(target, cancel),
    });
    Ok(initial)
}

pub fn poll() -> Result<Value, String> {
    let guard = speed_job()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(snapshot(guard.as_ref()))
}

pub fn cancel() -> Result<Value, String> {
    let mut guard = speed_job()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(state) = guard.as_mut() {
        if is_running(&state.status) {
            if let Some(cancel) = &state.cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            state.status = "cancelling".into();
        }
    }
    Ok(snapshot(guard.as_ref()))
}

fn fail_job(job_id: u64, message: String) {
    update_job_state(job_id, |state| {
        state.status = "failed".into();
        state.error = message;
        state.finished_at_ms = Some(now_ms());
        state.cancel = None;
    });
}

struct TransferShared {
    total_bytes: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    active_workers: Arc<AtomicUsize>,
    failed_workers: Arc<AtomicUsize>,
    last_error: Arc<Mutex<Option<String>>>,
    cap: u64,
    deadline: Instant,
}

impl TransferShared {
    fn new(cap: u64, threads: usize, duration: Duration) -> Arc<Self> {
        Arc::new(Self {
            total_bytes: Arc::new(AtomicU64::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            active_workers: Arc::new(AtomicUsize::new(threads)),
            failed_workers: Arc::new(AtomicUsize::new(0)),
            last_error: Arc::new(Mutex::new(None)),
            cap,
            deadline: Instant::now() + duration,
        })
    }

    fn should_stop(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || Instant::now() >= self.deadline
            || self.total_bytes.load(Ordering::Relaxed) >= self.cap
    }
}

struct WorkerGuard {
    active_workers: Arc<AtomicUsize>,
}

impl WorkerGuard {
    fn new(active_workers: Arc<AtomicUsize>) -> Self {
        Self { active_workers }
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        self.active_workers.fetch_sub(1, Ordering::Relaxed);
    }
}

fn record_worker_error(shared: &TransferShared, message: String) {
    shared.failed_workers.fetch_add(1, Ordering::Relaxed);
    let mut error = shared
        .last_error
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if error.is_none() {
        *error = Some(message);
    }
}

fn reserve_upload_bytes(shared: &TransferShared, requested: usize) -> usize {
    if shared.should_stop() {
        return 0;
    }
    loop {
        let current = shared.total_bytes.load(Ordering::Relaxed);
        if current >= shared.cap {
            return 0;
        }
        let available = shared.cap - current;
        let reserved = (requested as u64).min(available) as usize;
        if reserved == 0 {
            return 0;
        }
        if shared
            .total_bytes
            .compare_exchange(
                current,
                current + reserved as u64,
                Ordering::Relaxed,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            return reserved;
        }
    }
}

fn download_worker(target: SpeedTarget, shared: Arc<TransferShared>, worker_index: usize) {
    let _active = WorkerGuard::new(Arc::clone(&shared.active_workers));
    let mut round = 0usize;
    loop {
        if shared.should_stop() {
            break;
        }

        let mut request = http()
            .get(&target.url)
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::CACHE_CONTROL, "no-cache")
            .header(header::PRAGMA, "no-cache");
        if target.provider != "cloudflare" {
            let batch_index = (round * target.threads + worker_index) as u64;
            let start = batch_index.saturating_mul(DOWNLOAD_BATCH_BYTES);
            if start >= shared.cap {
                break;
            }
            let end = start
                .saturating_add(DOWNLOAD_BATCH_BYTES.saturating_sub(1))
                .min(shared.cap.saturating_sub(1));
            request = request.header(header::RANGE, format!("bytes={start}-{end}"));
        }

        let request_started = Instant::now();
        let mut response = match request.send() {
            Ok(response) => response,
            Err(error) => {
                if !shared.should_stop() {
                    record_worker_error(&shared, format!("连接测速线程失败：{error}"));
                }
                break;
            }
        };
        let status = response.status();
        if !status.is_success() {
            if !shared.should_stop() {
                record_worker_error(&shared, format!("测速线程返回 HTTP {status}"));
            }
            break;
        }

        let ttfb_ms = request_started.elapsed().as_millis() as u64;
        let final_url = response.url().to_string();
        update_job_state(target.job_id, |state| {
            if state.ttfb_ms.is_none() {
                state.ttfb_ms = Some(ttfb_ms);
            }
            state.final_url = final_url;
            state.status_code = Some(status.as_u16());
        });

        let mut response_bytes = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            if shared.should_stop() {
                break;
            }
            let read = match response.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) => {
                    if !shared.should_stop() {
                        record_worker_error(&shared, format!("读取测速线程失败：{error}"));
                    }
                    return;
                }
            };
            response_bytes = response_bytes.saturating_add(read as u64);
            shared.total_bytes.fetch_add(read as u64, Ordering::Relaxed);
        }

        if response_bytes == 0 && !shared.should_stop() {
            record_worker_error(&shared, "测速线程收到空响应".into());
            break;
        }
        if shared.should_stop() {
            break;
        }
        round = round.saturating_add(1);
    }
}

struct UploadReader {
    shared: Arc<TransferShared>,
}

impl UploadReader {
    fn new(shared: Arc<TransferShared>) -> Self {
        Self { shared }
    }
}

impl Read for UploadReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.shared.should_stop() {
            return Ok(0);
        }
        let requested = buffer.len().min(UPLOAD_CHUNK_BYTES);
        let reserved = reserve_upload_bytes(&self.shared, requested);
        if reserved == 0 {
            return Ok(0);
        }
        buffer[..reserved].fill(0);
        Ok(reserved)
    }
}

fn upload_worker(target: SpeedTarget, shared: Arc<TransferShared>) {
    let _active = WorkerGuard::new(Arc::clone(&shared.active_workers));
    let reader = UploadReader::new(Arc::clone(&shared));
    let request_started = Instant::now();
    let response = http()
        .post(&target.url)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::new(reader))
        .send();

    let response = match response {
        Ok(response) => response,
        Err(error) => {
            if !shared.should_stop() {
                record_worker_error(&shared, format!("上传测速线程失败：{error}"));
            }
            return;
        }
    };
    let status = response.status();
    if !status.is_success() {
        if !shared.should_stop() {
            record_worker_error(&shared, format!("上传测速返回 HTTP {status}"));
        }
        return;
    }
    let ttfb_ms = request_started.elapsed().as_millis() as u64;
    update_job_state(target.job_id, |state| {
        if state.ttfb_ms.is_none() {
            state.ttfb_ms = Some(ttfb_ms);
        }
        state.final_url = response.url().to_string();
        state.status_code = Some(status.as_u16());
    });
}

fn monitor_transfer(target: &SpeedTarget, cancel: Arc<AtomicBool>, shared: Arc<TransferShared>) {
    let started = Instant::now();
    let duration = Duration::from_secs(target.duration_seconds);
    let stable_seconds = stable_window_seconds(target.duration_seconds);
    let mut samples = VecDeque::from([SpeedSample {
        elapsed_ms: 0,
        bytes: 0,
    }]);
    let stop_reason;

    loop {
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let bytes = shared.total_bytes.load(Ordering::Relaxed).min(shared.cap);
        if samples
            .back()
            .is_none_or(|sample| elapsed_ms.saturating_sub(sample.elapsed_ms) >= 50)
        {
            samples.push_back(SpeedSample { elapsed_ms, bytes });
        }
        let cutoff = elapsed_ms.saturating_sub(20_000);
        while samples.len() > 2
            && samples
                .front()
                .is_some_and(|sample| sample.elapsed_ms < cutoff)
        {
            samples.pop_front();
        }

        let instant_mbps = window_speed(&samples, ROLLING_WINDOW_MS, elapsed_ms, bytes);
        let average_mbps = if elapsed_ms >= 100 {
            round_mbps(bytes, elapsed_ms as f64 / 1000.0)
        } else {
            0.0
        };
        update_job_state(target.job_id, |state| {
            state.elapsed_ms = elapsed_ms;
            state.transferred_bytes = bytes;
            state.content_length_bytes = Some(shared.cap);
            state.instant_mbps = instant_mbps;
            state.average_mbps = average_mbps;
            state.transfer_mbps = instant_mbps;
        });

        if cancel.load(Ordering::Relaxed) {
            stop_reason = "cancelled";
            break;
        }
        if started.elapsed() >= duration {
            stop_reason = "timeLimit";
            break;
        }
        if bytes >= shared.cap {
            stop_reason = "sizeLimit";
            break;
        }
        if shared.active_workers.load(Ordering::Relaxed) == 0 {
            stop_reason = "completed";
            break;
        }
        thread::sleep(SAMPLE_INTERVAL);
    }

    shared.stop.store(true, Ordering::Relaxed);
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let final_bytes = shared.total_bytes.load(Ordering::Relaxed).min(shared.cap);
    let wait_until = Instant::now() + Duration::from_millis(500);
    while shared.active_workers.load(Ordering::Relaxed) > 0 && Instant::now() < wait_until {
        thread::sleep(Duration::from_millis(25));
    }
    samples.push_back(SpeedSample {
        elapsed_ms,
        bytes: final_bytes,
    });
    let instant_mbps = window_speed(&samples, ROLLING_WINDOW_MS, elapsed_ms, final_bytes);
    let average_mbps = if elapsed_ms >= 100 {
        round_mbps(final_bytes, elapsed_ms as f64 / 1000.0)
    } else {
        0.0
    };
    let stable_mbps = window_speed(
        &samples,
        stable_seconds.saturating_mul(1000),
        elapsed_ms,
        final_bytes,
    );
    let failed_threads = shared.failed_workers.load(Ordering::Relaxed);

    if final_bytes == 0 && stop_reason != "cancelled" {
        let detail = shared
            .last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .unwrap_or_else(|| "没有收到任何测速数据".into());
        fail_job(target.job_id, detail);
        return;
    }

    let final_speed = if stable_mbps > 0.0 {
        stable_mbps
    } else {
        instant_mbps.max(average_mbps)
    };
    update_job_state(target.job_id, |state| {
        state.status = if stop_reason == "cancelled" {
            "cancelled".into()
        } else {
            "completed".into()
        };
        state.elapsed_ms = elapsed_ms;
        state.transferred_bytes = final_bytes;
        state.content_length_bytes = Some(shared.cap);
        state.transfer_mbps = final_speed;
        state.instant_mbps = instant_mbps;
        state.average_mbps = average_mbps;
        state.stable_mbps = final_speed;
        state.stable_window_seconds = stable_seconds;
        state.failed_threads = failed_threads;
        state.stop_reason = stop_reason.into();
        state.finished_at_ms = Some(now_ms());
        state.cancel = None;
    });
}

fn run_download(target: SpeedTarget, cancel: Arc<AtomicBool>) {
    let cap = byte_limit(SpeedMode::Download, target.duration_seconds);
    let shared = TransferShared::new(
        cap,
        target.threads,
        Duration::from_secs(target.duration_seconds),
    );
    update_job_state(target.job_id, |state| {
        state.status = "downloading".into();
        state.content_length_bytes = Some(cap);
    });

    for worker_index in 0..target.threads {
        let worker_target = target.clone();
        let worker_shared = Arc::clone(&shared);
        thread::spawn(move || download_worker(worker_target, worker_shared, worker_index));
    }
    monitor_transfer(&target, cancel, shared);
}

fn run_upload(target: SpeedTarget, cancel: Arc<AtomicBool>) {
    let cap = byte_limit(SpeedMode::Upload, target.duration_seconds);
    let shared = TransferShared::new(cap, 1, Duration::from_secs(target.duration_seconds));
    update_job_state(target.job_id, |state| {
        state.status = "uploading".into();
        state.content_length_bytes = Some(cap);
    });

    let worker_target = target.clone();
    let worker_shared = Arc::clone(&shared);
    thread::spawn(move || upload_worker(worker_target, worker_shared));
    monitor_transfer(&target, cancel, shared);
}

#[cfg(test)]
mod tests {
    use super::{
        byte_limit, parse_duration, parse_threads, resolve_target, round_mbps, run_download,
        run_upload, speed_job, update_job_state, window_speed, JobState, SpeedMode, SpeedSample,
        SpeedTarget, TransferShared, UploadReader,
    };
    use std::collections::VecDeque;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};
    use std::thread;

    static STATE_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn resolve(
        mode: SpeedMode,
        provider: &str,
        custom_url: Option<&str>,
        duration: u64,
        threads: usize,
    ) -> Result<SpeedTarget, String> {
        resolve_target(mode, provider, custom_url, duration, threads)
    }

    #[test]
    fn validates_duration_threads_and_flow_limits() {
        assert_eq!(parse_duration(None).unwrap(), 30);
        assert_eq!(parse_duration(Some(10)).unwrap(), 10);
        assert!(parse_duration(Some(15)).is_err());
        assert_eq!(parse_threads(None).unwrap(), 1);
        assert_eq!(parse_threads(Some(4)).unwrap(), 4);
        assert!(parse_threads(Some(2)).is_err());
        assert_eq!(byte_limit(SpeedMode::Download, 10), 1024 * 1024 * 1024);
        assert_eq!(byte_limit(SpeedMode::Download, 30), 4096 * 1024 * 1024);
        assert_eq!(byte_limit(SpeedMode::Upload, 10), 256 * 1024 * 1024);
        assert_eq!(byte_limit(SpeedMode::Upload, 30), 1024 * 1024 * 1024);
    }

    #[test]
    fn resolves_targets_and_forces_single_upload_thread() {
        let download = resolve(SpeedMode::Download, "cloudflare", None, 30, 4).unwrap();
        assert_eq!(download.threads, 4);
        let upload = resolve(SpeedMode::Upload, "cloudflare", None, 30, 8).unwrap();
        assert_eq!(upload.threads, 1);
        assert!(resolve(SpeedMode::Upload, "custom", None, 30, 1).is_err());
        assert!(resolve(
            SpeedMode::Download,
            "custom",
            Some("ftp://example.com"),
            30,
            1
        )
        .is_err());
    }

    #[test]
    fn stale_workers_cannot_update_a_new_job() {
        let _guard = STATE_TEST_LOCK.lock().unwrap();
        {
            let mut guard = speed_job()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = Some(JobState {
                job_id: 2,
                status: "downloading".into(),
                ..JobState::default()
            });
        }
        update_job_state(1, |state| state.status = "failed".into());
        let guard = speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(guard.as_ref().unwrap().status, "downloading");
        drop(guard);
        *speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    #[test]
    fn calculates_rolling_window_speed() {
        let samples = VecDeque::from([
            SpeedSample {
                elapsed_ms: 0,
                bytes: 0,
            },
            SpeedSample {
                elapsed_ms: 5_000,
                bytes: 5_000_000,
            },
            SpeedSample {
                elapsed_ms: 10_000,
                bytes: 25_000_000,
            },
        ]);
        assert_eq!(window_speed(&samples, 5_000, 10_000, 25_000_000), 32.0);
        assert_eq!(round_mbps(1_000_000, 2.0), 4.0);
    }

    #[test]
    fn performs_a_bounded_local_download() {
        let _guard = STATE_TEST_LOCK.lock().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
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

        {
            let mut guard = speed_job()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = Some(JobState {
                mode: "download".into(),
                duration_seconds: 10,
                threads: 1,
                stable_window_seconds: 10,
                status: "connecting".into(),
                started_at_ms: super::now_ms(),
                ..JobState::default()
            });
        }
        run_download(
            SpeedTarget {
                job_id: 0,
                mode: SpeedMode::Download,
                provider: "custom".into(),
                url: format!("http://{address}/payload"),
                duration_seconds: 10,
                threads: 1,
            },
            Arc::new(AtomicBool::new(false)),
        );
        server.join().unwrap();

        let guard = speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = guard.as_ref().expect("测速状态应存在");
        assert_eq!(state.status, "completed");
        assert_eq!(state.status_code, Some(200));
        assert!(state.transferred_bytes >= 512 * 1024);
        assert!(state.transfer_mbps > 0.0);
        drop(guard);
        *speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    #[test]
    fn performs_a_multi_thread_local_download() {
        let _guard = STATE_TEST_LOCK.lock().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let mut supplied = 0usize;
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let body = vec![b'x'; 256 * 1024];
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(&body).unwrap();
                supplied += body.len();
            }
            supplied
        });

        {
            let mut guard = speed_job()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = Some(JobState {
                mode: "download".into(),
                duration_seconds: 10,
                threads: 4,
                stable_window_seconds: 10,
                status: "connecting".into(),
                started_at_ms: super::now_ms(),
                ..JobState::default()
            });
        }
        run_download(
            SpeedTarget {
                job_id: 0,
                mode: SpeedMode::Download,
                provider: "custom".into(),
                url: format!("http://{address}/payload"),
                duration_seconds: 10,
                threads: 4,
            },
            Arc::new(AtomicBool::new(false)),
        );
        let supplied = server.join().unwrap();

        let guard = speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = guard.as_ref().expect("测速状态应存在");
        assert_eq!(state.threads, 4);
        assert_eq!(state.status, "completed");
        assert!(state.transferred_bytes >= supplied as u64);
        drop(guard);
        *speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    #[test]
    fn upload_reader_respects_the_shared_cap() {
        let shared = TransferShared::new(128 * 1024, 1, std::time::Duration::from_secs(60));
        let mut reader = UploadReader::new(Arc::clone(&shared));
        let mut buffer = vec![0u8; 64 * 1024];
        let mut total = 0usize;
        loop {
            let read = reader.read(&mut buffer).unwrap();
            if read == 0 {
                break;
            }
            total += read;
        }
        assert_eq!(total, 128 * 1024);
        assert_eq!(
            shared
                .total_bytes
                .load(std::sync::atomic::Ordering::Relaxed),
            128 * 1024
        );
    }

    #[test]
    fn performs_a_bounded_local_upload() {
        let _guard = STATE_TEST_LOCK.lock().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
            }

            let mut body_bytes = 0usize;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                let size_text = line.trim().split(';').next().unwrap_or("0");
                let size = usize::from_str_radix(size_text, 16).unwrap();
                if size == 0 {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    break;
                }
                let mut chunk = vec![0u8; size];
                reader.read_exact(&mut chunk).unwrap();
                body_bytes += size;
                line.clear();
                reader.read_line(&mut line).unwrap();
            }

            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            reader.get_mut().flush().unwrap();
            body_bytes
        });

        {
            let mut guard = speed_job()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = Some(JobState {
                mode: "upload".into(),
                duration_seconds: 10,
                threads: 1,
                stable_window_seconds: 10,
                status: "connecting".into(),
                started_at_ms: super::now_ms(),
                ..JobState::default()
            });
        }
        run_upload(
            SpeedTarget {
                job_id: 0,
                mode: SpeedMode::Upload,
                provider: "cloudflare".into(),
                url: format!("http://{address}/upload"),
                duration_seconds: 10,
                threads: 1,
            },
            Arc::new(AtomicBool::new(false)),
        );
        let received = server.join().unwrap();

        let guard = speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = guard.as_ref().expect("测速状态应存在");
        assert_eq!(state.status, "completed");
        assert_eq!(state.status_code, Some(200));
        assert_eq!(state.transferred_bytes, received as u64);
        assert_eq!(received as u64, byte_limit(SpeedMode::Upload, 10));
        drop(guard);
        *speed_job()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}
