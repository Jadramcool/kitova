//! 插件市场：市场清单获取（HTTP/本地文件）+ 插件包下载安装。
//!
//! 安全设计：
//! 1. 包内 plugin.json 的 id 必须与市场条目 id 一致
//! 2. 清单提供 sha256 时强制校验
//! 3. zip 解压防路径穿越（canonicalize + 目录白名单）
//! 4. 安装后插件处于"未授权"状态，需用户在面板中授权才能运行

use crate::core::plugin::{valid_plugin_id, validate_plugin_api, PluginManifest};
use crate::registry::scan::plugins_dir;
use crate::registry::PluginRegistry;
use crate::service::hotkey;
use crate::store::config::{load_config, sanitize_market_sources, MarketSourceConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime, State};

/// 单次下载体积上限（市场清单 / 插件包）。
///
/// reqwest 的 bytes() 会把**整个响应体读进内存**且没有默认上限 ——
/// 指向一个几 GB 的文件就等于让宿主吃掉几 GB 内存。
const MAX_DOWNLOAD_BYTES: u64 = 128 * 1024 * 1024;

/// 压缩包解压后的总字节上限（防 zip bomb 撑爆磁盘）
const MAX_UNPACKED_BYTES: u64 = 256 * 1024 * 1024;

/// 单个压缩包最多允许多少条目
const MAX_ENTRIES: usize = 4096;

/// 内置市场同步的临时文件序号（与安装事务分开，避免命名耦合）。
static NEXT_MARKET_COPY_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// 复用的 HTTP 客户端。
///
/// `reqwest::get()` 每调一次都新建一个 `Client` —— 连带整套连接池与 TLS 配置，
/// 而市场操作是低频的（拉清单 / 下载安装），复用一个就够。
///
/// 顺带补一个总超时：`reqwest` 默认**不设总超时**，网络半死时那个 invoke
/// 会永远不返回，前端只能一直转。60s 足够慢网络传完清单，只是防「永远」。
fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MarketEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    /// 下载地址：http(s) URL / 本地绝对路径 / 相对于清单文件的路径
    pub download: String,
    /// 可选，提供时安装前强制校验
    #[serde(default)]
    pub sha256: Option<String>,
    /// 条目来源。市场聚合后由宿主回填，用于展示和来源筛选。
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub source_name: String,
    #[serde(default)]
    pub source_location: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MarketSourceStatus {
    pub id: String,
    pub name: String,
    pub location: String,
    pub ok: bool,
    pub entry_count: usize,
    pub duplicate_count: usize,
    /// 本次展示的是最近一次成功清单的缓存，而不是刚拉取到的数据。
    pub stale: bool,
    /// 缓存写入时间（Unix 毫秒）；实时成功时为本次拉取时间。
    pub fetched_at: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketFetchResult {
    pub entries: Vec<MarketEntry>,
    pub sources: Vec<MarketSourceStatus>,
}

struct MarketSourceFetch {
    status: MarketSourceStatus,
    entries: Vec<MarketEntry>,
}

fn default_market_api_version() -> u32 {
    crate::core::plugin::PLUGIN_API_VERSION
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarketIndex {
    /// 市场清单协议版本；缺省按当前版本处理以兼容旧索引。
    #[serde(default = "default_market_api_version")]
    api_version: u32,
    plugins: Vec<MarketEntry>,
}

// ---------------- 内置市场播种 ----------------

fn read_full_or_eof(file: &mut fs::File, buf: &mut [u8], path: &Path) -> Result<usize, String> {
    let mut total = 0;
    while total < buf.len() {
        match file.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("读取内置市场资源失败 {}: {e}", path.display())),
        }
    }
    Ok(total)
}

fn same_file_contents(source: &Path, target: &Path) -> Result<bool, String> {
    let mut left = fs::File::open(source)
        .map_err(|e| format!("读取内置市场资源失败 {}: {e}", source.display()))?;
    let mut right = fs::File::open(target)
        .map_err(|e| format!("读取内置市场资源失败 {}: {e}", target.display()))?;
    let mut left_buf = [0u8; 64 * 1024];
    let mut right_buf = [0u8; 64 * 1024];
    loop {
        let left_read = read_full_or_eof(&mut left, &mut left_buf, source)?;
        let right_read = read_full_or_eof(&mut right, &mut right_buf, target)?;
        if left_read != right_read || left_buf[..left_read] != right_buf[..right_read] {
            return Ok(false);
        }
        if left_read == 0 {
            return Ok(true);
        }
    }
}

fn copy_market_file_if_changed(source: &Path, target: &Path) -> Result<bool, String> {
    let source_meta = fs::metadata(source)
        .map_err(|e| format!("读取内置市场资源失败 {}: {e}", source.display()))?;
    if let Ok(target_meta) = fs::metadata(target) {
        // 先比长度：ZIP 通常一变就大小不同，此时直接 fs::copy，不把源/目标
        // 任何一方整包读进内存。长度相同才做流式内容比较，避免启动时峰值翻倍。
        if source_meta.len() == target_meta.len() && same_file_contents(source, target)? {
            return Ok(false);
        }
    }
    let parent = target
        .parent()
        .ok_or_else(|| format!("内置市场目标没有父目录: {}", target.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("创建内置市场目标目录失败 {}: {e}", parent.display()))?;
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("market-file");
    let sequence = NEXT_MARKET_COPY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".{file_name}.copy-{}-{sequence}.tmp",
        std::process::id()
    ));
    fs::copy(source, &temp).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!(
            "复制内置市场资源失败 {} -> {}: {e}",
            source.display(),
            target.display()
        )
    })?;
    if let Err(error) = fs::rename(&temp, target) {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "替换内置市场资源失败 {} -> {}: {error}",
            source.display(),
            target.display()
        ));
    }
    Ok(true)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct BundledMarketStamp {
    app_version: String,
    index_len: u64,
    index_sha256: String,
    packages: Vec<(String, u64)>,
}

fn build_bundled_stamp(source: &Path) -> Result<BundledMarketStamp, String> {
    let index_path = source.join("index.json");
    let index_bytes = fs::read(&index_path)
        .map_err(|e| format!("读取内置市场索引失败 {}: {e}", index_path.display()))?;
    let index_len = index_bytes.len() as u64;
    let index_sha256 = format!("{:x}", Sha256::digest(&index_bytes));

    let mut packages = Vec::new();
    let source_packages = source.join("packages");
    if source_packages.is_dir() {
        for entry in fs::read_dir(&source_packages)
            .map_err(|e| format!("读取内置市场包目录失败 {}: {e}", source_packages.display()))?
        {
            let entry = entry.map_err(|e| format!("读取内置市场包失败: {e}"))?;
            let path = entry.path();
            let is_zip = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
            if path.is_file() && is_zip {
                let len = fs::metadata(&path)
                    .map_err(|e| format!("读取内置市场包大小失败 {}: {e}", path.display()))?
                    .len();
                packages.push((entry.file_name().to_string_lossy().into_owned(), len));
            }
        }
    }
    packages.sort();
    Ok(BundledMarketStamp {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        index_len,
        index_sha256,
        packages,
    })
}

fn destination_matches_stamp(destination: &Path, stamp: &BundledMarketStamp) -> bool {
    let stamp_path = destination.join("bundled-stamp.json");
    let Ok(raw) = fs::read_to_string(&stamp_path) else {
        return false;
    };
    let Ok(existing) = serde_json::from_str::<BundledMarketStamp>(&raw) else {
        return false;
    };
    if &existing != stamp {
        return false;
    }
    let Ok(index_meta) = fs::metadata(destination.join("index.json")) else {
        return false;
    };
    if index_meta.len() != stamp.index_len {
        return false;
    }
    let dest_packages = destination.join("packages");
    stamp.packages.iter().all(|(name, len)| {
        fs::metadata(dest_packages.join(name))
            .map(|m| m.is_file() && m.len() == *len)
            .unwrap_or(false)
    })
}

/// 把随安装包分发的市场索引和 ZIP 同步到应用数据目录。
///
/// 只覆盖内置市场文件，不删除用户在默认目录中额外放置的文件。
fn sync_bundled_market(source: &Path, destination: &Path) -> Result<usize, String> {
    let index = source.join("index.json");
    if !index.is_file() {
        return Err(format!("内置市场缺少索引: {}", index.display()));
    }

    let stamp = build_bundled_stamp(source)?;
    if destination_matches_stamp(destination, &stamp) {
        return Ok(0);
    }

    let mut changed = usize::from(copy_market_file_if_changed(
        &index,
        &destination.join("index.json"),
    )?);

    let source_packages = source.join("packages");
    if source_packages.is_dir() {
        let destination_packages = destination.join("packages");
        fs::create_dir_all(&destination_packages).map_err(|e| {
            format!(
                "创建默认市场插件目录失败 {}: {e}",
                destination_packages.display()
            )
        })?;
        for entry in fs::read_dir(&source_packages)
            .map_err(|e| format!("读取内置市场包目录失败 {}: {e}", source_packages.display()))?
        {
            let entry = entry.map_err(|e| format!("读取内置市场包失败: {e}"))?;
            let path = entry.path();
            let is_zip = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
            if path.is_file() && is_zip {
                let target = destination_packages.join(entry.file_name());
                if copy_market_file_if_changed(&path, &target)? {
                    changed += 1;
                }
            }
        }
    }

    if let Ok(text) = serde_json::to_string(&stamp) {
        let _ = crate::store::atomic::write(&destination.join("bundled-stamp.json"), text);
    }

    Ok(changed)
}

fn bundled_market_source<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    if let Ok(resource_dir) = app.path().resource_dir() {
        let candidate = resource_dir.join("market");
        if candidate.join("index.json").is_file() {
            return Some(candidate);
        }
    }

    #[cfg(debug_assertions)]
    {
        let candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("plugin-sdk")
            .join("market");
        if candidate.join("index.json").is_file() {
            return Some(candidate);
        }
    }

    None
}

/// 确保应用数据目录中的默认市场与安装包内置资源一致。
pub fn ensure_bundled_market<R: Runtime>(app: &AppHandle<R>) -> Result<Option<PathBuf>, String> {
    let Some(source) = bundled_market_source(app) else {
        return Ok(None);
    };
    let destination = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("取不到应用数据目录: {e}"))?
        .join("market");
    sync_bundled_market(&source, &destination)?;
    Ok(Some(destination))
}

// ---------------- 市场清单 ----------------

/// 默认市场源：%APPDATA%\app.kitova.desktop\market\index.json（存在时）
fn default_market_source<R: Runtime>(app: &AppHandle<R>) -> Option<MarketSourceConfig> {
    let p = app
        .path()
        .app_data_dir()
        .ok()?
        .join("market")
        .join("index.json");
    if !p.exists() {
        return None;
    }
    sanitize_market_sources(vec![MarketSourceConfig {
        id: String::new(),
        name: "内置市场".into(),
        location: p.to_string_lossy().to_string(),
        enabled: true,
    }])
    .into_iter()
    .next()
}

/// 解析本次请求使用的源。`Some([])` 与未配置源都回落到宿主内置市场。
fn resolve_market_sources<R: Runtime>(
    app: &AppHandle<R>,
    requested: Option<Vec<MarketSourceConfig>>,
) -> Result<Vec<MarketSourceConfig>, String> {
    let mut sources = match requested {
        Some(items) => sanitize_market_sources(items),
        None => sanitize_market_sources(load_config(app).market_sources),
    };
    if sources.is_empty() {
        sources = default_market_source(app).into_iter().collect();
    }
    if sources.is_empty() {
        return Err("未配置市场源：请添加本地 index.json 路径或 https URL".into());
    }
    let enabled: Vec<MarketSourceConfig> = sources.into_iter().filter(|s| s.enabled).collect();
    if enabled.is_empty() {
        return Err("没有启用的市场源".into());
    }
    Ok(enabled)
}

fn local_market_path(target: &str) -> Result<String, String> {
    if target.starts_with("file://") {
        let url = tauri::Url::parse(target).map_err(|e| format!("本地路径 URL 无效: {e}"))?;
        let path = url
            .to_file_path()
            .map_err(|_| format!("本地路径 URL 无效: {target}"))?;
        return Ok(path.to_string_lossy().to_string());
    }
    Ok(target.to_string())
}

fn read_local_market_bytes(target: String) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(&target).map_err(|e| format!("读取文件失败: {e}"))?;
    if meta.len() > MAX_DOWNLOAD_BYTES {
        return Err(format!(
            "文件体积 {} 超过上限 {MAX_DOWNLOAD_BYTES} 字节（{target}）",
            meta.len()
        ));
    }
    fs::read(&target).map_err(|e| format!("读取文件失败: {e}"))
}

async fn fetch_bytes(target: &str) -> Result<Vec<u8>, String> {
    if target.starts_with("http://") || target.starts_with("https://") {
        let resp = http()
            .get(target)
            .send()
            .await
            .map_err(|e| format!("下载失败: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("下载失败: HTTP {status}"));
        }
        read_limited(resp).await
    } else {
        let path = local_market_path(target)?;
        // 本地清单可能是大 ZIP；metadata + read 都放到阻塞池，避免占住
        // async runtime 的工作线程。
        tauri::async_runtime::spawn_blocking(move || read_local_market_bytes(path))
            .await
            .map_err(|error| format!("任务调度失败: {error}"))?
    }
}

/// 分批读取响应体，**边读边累计**上限。
///
/// 不信 Content-Length（服务端可以撒谎），也不把整个响应交给 bytes()：
/// 一旦超限立即中止，内存峰值被钳在上限附近。
async fn read_limited(mut resp: reqwest::Response) -> Result<Vec<u8>, String> {
    if let Some(len) = resp.content_length() {
        if len > MAX_DOWNLOAD_BYTES {
            return Err(format!("下载体积 {len} 超过上限 {MAX_DOWNLOAD_BYTES}"));
        }
    }
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("下载失败: {e}"))? {
        if buf.len() as u64 + chunk.len() as u64 > MAX_DOWNLOAD_BYTES {
            return Err(format!(
                "下载体积超过上限 {MAX_DOWNLOAD_BYTES} 字节，已中止"
            ));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn failed_source_fetch(source: MarketSourceConfig, error: String) -> MarketSourceFetch {
    MarketSourceFetch {
        status: MarketSourceStatus {
            id: source.id,
            name: source.name,
            location: source.location,
            ok: false,
            entry_count: 0,
            duplicate_count: 0,
            stale: false,
            fetched_at: None,
            error: Some(error),
        },
        entries: Vec::new(),
    }
}

/// 相对 download 路径 → 绝对本地路径或绝对 URL。
///
/// HTTP 清单必须走 URL join：此前把它当本地 Path 拼接，`https://host/` 会变成
/// `https:/...`，导致相对下载地址在线上市场完全不可用。
fn resolve_download_target(source_location: &str, download: &str) -> Result<String, String> {
    if download.starts_with("http://")
        || download.starts_with("https://")
        || download.starts_with("file://")
    {
        return Ok(download.to_string());
    }
    if source_location.starts_with("http://") || source_location.starts_with("https://") {
        let base =
            reqwest::Url::parse(source_location).map_err(|e| format!("市场源 URL 无效: {e}"))?;
        return base
            .join(download)
            .map(|url| url.to_string())
            .map_err(|e| format!("下载地址无效 '{download}': {e}"));
    }
    if Path::new(download).is_absolute() {
        return Ok(download.to_string());
    }
    let source_path = local_market_path(source_location)?;
    let parent = Path::new(&source_path)
        .parent()
        .ok_or_else(|| "本地市场清单缺少父目录".to_string())?;
    Ok(parent.join(download).to_string_lossy().to_string())
}

const MARKET_CACHE_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarketSourceCache {
    version: u32,
    location: String,
    fetched_at: u64,
    index: String,
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join("market-cache"))
        .map_err(|error| format!("取不到应用数据目录: {error}"))
}

fn source_cache_path(cache_root: &Path, location: &str) -> PathBuf {
    let hash = format!("{:x}", Sha256::digest(location.as_bytes()));
    cache_root.join(format!("{hash}.json"))
}

fn write_source_cache(
    cache_root: &Path,
    source: &MarketSourceConfig,
    text: &str,
    fetched_at: u64,
) -> Result<(), String> {
    fs::create_dir_all(cache_root)
        .map_err(|error| format!("创建市场缓存目录失败 {}: {error}", cache_root.display()))?;
    let cache = MarketSourceCache {
        version: MARKET_CACHE_VERSION,
        location: source.location.clone(),
        fetched_at,
        index: text.to_string(),
    };
    let bytes =
        serde_json::to_vec(&cache).map_err(|error| format!("序列化市场缓存失败: {error}"))?;
    crate::store::atomic::write(&source_cache_path(cache_root, &source.location), bytes)
}

fn read_source_cache(cache_root: &Path, source: &MarketSourceConfig) -> Option<MarketSourceCache> {
    let path = source_cache_path(cache_root, &source.location);
    let text = fs::read_to_string(&path).ok()?;
    let cache: MarketSourceCache = serde_json::from_str(&text).ok()?;
    if cache.version != MARKET_CACHE_VERSION || cache.location != source.location {
        return None;
    }
    Some(cache)
}

fn parse_market_index(source: &MarketSourceConfig, text: &str) -> Result<Vec<MarketEntry>, String> {
    let index: MarketIndex =
        serde_json::from_str(text).map_err(|error| format!("市场清单格式错误: {error}"))?;
    if index.api_version > crate::core::plugin::PLUGIN_API_VERSION {
        return Err(format!(
            "市场清单要求 API v{}，当前宿主只支持到 v{}",
            index.api_version,
            crate::core::plugin::PLUGIN_API_VERSION
        ));
    }

    let mut entries = index.plugins;
    for entry in &mut entries {
        entry.download = resolve_download_target(&source.location, &entry.download)?;
        entry.source_id = source.id.clone();
        entry.source_name = source.name.clone();
        entry.source_location = source.location.clone();
    }
    Ok(entries)
}

fn fetched_source_fetch(
    source: MarketSourceConfig,
    entries: Vec<MarketEntry>,
    fetched_at: u64,
    stale: bool,
    error: Option<String>,
) -> MarketSourceFetch {
    MarketSourceFetch {
        status: MarketSourceStatus {
            id: source.id,
            name: source.name,
            location: source.location,
            ok: true,
            entry_count: entries.len(),
            duplicate_count: 0,
            stale,
            fetched_at: Some(fetched_at),
            error,
        },
        entries,
    }
}

fn cached_source_fetch(
    app: &AppHandle,
    source: MarketSourceConfig,
    fetch_error: String,
) -> MarketSourceFetch {
    let Ok(cache_root) = cache_dir(app) else {
        return failed_source_fetch(source, fetch_error);
    };
    let Some(cache) = read_source_cache(&cache_root, &source) else {
        return failed_source_fetch(source, fetch_error);
    };
    match parse_market_index(&source, &cache.index) {
        Ok(entries) => {
            fetched_source_fetch(source, entries, cache.fetched_at, true, Some(fetch_error))
        }
        Err(_) => failed_source_fetch(source, fetch_error),
    }
}

async fn fetch_market_source(app: AppHandle, source: MarketSourceConfig) -> MarketSourceFetch {
    let text = match fetch_bytes(&source.location).await {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => {
                return cached_source_fetch(
                    &app,
                    source,
                    format!("市场清单不是合法 UTF-8: {error}"),
                )
            }
        },
        Err(error) => {
            return cached_source_fetch(&app, source, format!("读取市场清单失败: {error}"))
        }
    };

    let fetched_at = now_millis();
    match parse_market_index(&source, &text) {
        Ok(entries) => {
            if let Ok(cache_root) = cache_dir(&app) {
                if let Err(error) = write_source_cache(&cache_root, &source, &text, fetched_at) {
                    eprintln!("[Kitova] 写入市场缓存失败: {error}");
                }
            }
            fetched_source_fetch(source, entries, fetched_at, false, None)
        }
        Err(error) => cached_source_fetch(&app, source, error),
    }
}

/// 聚合多源结果：按源顺序保留第一个同 ID 条目，后面的记为冲突/重复。
fn merge_market_sources(fetches: Vec<MarketSourceFetch>) -> MarketFetchResult {
    let mut entries = Vec::new();
    let mut statuses = Vec::with_capacity(fetches.len());
    let mut seen = HashSet::new();
    for mut fetch in fetches {
        if fetch.status.ok {
            let mut accepted = 0usize;
            let mut duplicates = 0usize;
            for entry in std::mem::take(&mut fetch.entries) {
                if seen.insert(entry.id.clone()) {
                    accepted += 1;
                    entries.push(entry);
                } else {
                    duplicates += 1;
                }
            }
            fetch.status.entry_count = accepted;
            fetch.status.duplicate_count = duplicates;
        }
        statuses.push(fetch.status);
    }
    MarketFetchResult {
        entries,
        sources: statuses,
    }
}

/// 获取并聚合市场条目列表。
#[tauri::command]
pub async fn market_fetch(
    app: AppHandle,
    sources: Option<Vec<MarketSourceConfig>>,
) -> Result<MarketFetchResult, String> {
    let sources = resolve_market_sources(&app, sources)?;
    let mut jobs = Vec::with_capacity(sources.len());
    for source in sources {
        let fallback = source.clone();
        jobs.push((
            fallback,
            tauri::async_runtime::spawn(fetch_market_source(app.clone(), source)),
        ));
    }
    let mut fetches = Vec::with_capacity(jobs.len());
    for (source, handle) in jobs {
        match handle.await {
            Ok(fetch) => fetches.push(fetch),
            Err(error) => fetches.push(failed_source_fetch(
                source,
                format!("市场源任务失败: {error}"),
            )),
        }
    }
    Ok(merge_market_sources(fetches))
}

// ---------------- 安装 ----------------

/// 把压缩包内的相对路径安全地拼到 root 下。
///
/// **必须在动手写任何文件之前判定完**。原实现是「先 create + copy、再
/// canonicalize 校验」—— 越界条目**已经落盘**才被拒绝，校验形同虚设
/// （只能挡住后续使用，挡不住写入本身）。
///
/// 这里逐段走 Path::components，而不是在字符串里找 ".."：
/// - ParentDir（..）→ 拒绝
/// - RootDir（/ 开头）→ 拒绝
/// - Prefix（盘符 C: / UNC //server/share）→ 拒绝
///
/// 逐段的另一个好处是「a/../b」这种中间回退也一并被拒，不必依赖规范化。
fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let mut out = root.to_path_buf();
    let mut saw_normal = false;
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(c) => {
                saw_normal = true;
                out.push(c);
            }
            Component::CurDir => {}
            _ => return Err(format!("压缩包包含非法路径: {rel}")),
        }
    }
    if !saw_normal {
        return Err(format!("压缩包条目路径为空: {rel}"));
    }
    Ok(out)
}

fn extract_zip(bytes: &[u8], target: &Path) -> Result<(), String> {
    extract_zip_with_limit(bytes, target, MAX_UNPACKED_BYTES)
}

fn extract_zip_with_limit(bytes: &[u8], target: &Path, max_unpacked: u64) -> Result<(), String> {
    let reader = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("打开压缩包失败: {e}"))?;
    if archive.len() > MAX_ENTRIES {
        return Err(format!(
            "压缩包条目过多（{} > {MAX_ENTRIES}），已拒绝",
            archive.len()
        ));
    }

    fs::create_dir_all(target).map_err(|e| e.to_string())?;
    let canon_target = target.canonicalize().map_err(|e| e.to_string())?;
    let mut unpacked: u64 = 0;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let rel = file.name().to_string();

        // 没有实际落点的条目（空名 / 只有 ./）直接跳过：
        // 它们本来就写不出任何东西，不该让整个安装失败。
        // 注意判定用的是「全是 CurDir」，所以 ".." 不会被这里放过 ——
        // 它会走到下面的 safe_join 并作为非法路径被拒。
        if Path::new(&rel)
            .components()
            .all(|c| matches!(c, Component::CurDir))
        {
            continue;
        }

        // ① 路径判定：不合法就在写任何东西之前返回
        let out = safe_join(target, &rel)?;

        if file.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            // 目录本身可能是包外的符号链接 / 联接点，建完再复核真实落点
            let canon = out.canonicalize().map_err(|e| e.to_string())?;
            if !canon.starts_with(&canon_target) {
                return Err(format!("压缩包路径越界: {rel}"));
            }
            continue;
        }

        // ② 校验父目录的真实落点（符号链接、大小写折叠的最后一道）
        let parent = out
            .parent()
            .ok_or_else(|| format!("压缩包条目没有父目录: {rel}"))?
            .to_path_buf();
        fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let canon_parent = parent.canonicalize().map_err(|e| e.to_string())?;
        if !canon_parent.starts_with(&canon_target) {
            return Err(format!("压缩包路径越界: {rel}"));
        }

        // ③ 体积上限：先挡单条声明值，再按**实际写出量**流式限额（防声明造假 / Zip Bomb）
        if file.size() > max_unpacked {
            return Err(format!("压缩包条目过大，已拒绝: {rel}"));
        }
        let remaining = max_unpacked.saturating_sub(unpacked);
        let mut out_file = fs::File::create(&out).map_err(|e| e.to_string())?;
        let mut limited = std::io::Read::take(&mut file, remaining.saturating_add(1));
        let written = std::io::copy(&mut limited, &mut out_file).map_err(|e| e.to_string())?;
        drop(out_file);
        unpacked = unpacked.saturating_add(written);
        if unpacked > max_unpacked {
            let _ = fs::remove_file(&out);
            return Err(format!("压缩包解压后超过 {max_unpacked} 字节上限，已中止"));
        }
    }
    Ok(())
}

/// 安装暂存目录与备份目录的进程内序号；真正唯一性还包含进程 ID。
static NEXT_INSTALL_SEQUENCE: AtomicU64 = AtomicU64::new(1);
/// 串行化 dest/backup 交换，避免两个市场安装请求交错替换同一目录。
static INSTALL_SWAP_LOCK: Mutex<()> = Mutex::new(());

struct StagingDir {
    path: PathBuf,
    keep: bool,
}

impl StagingDir {
    fn path(&self) -> &Path {
        &self.path
    }

    fn into_path(mut self) -> PathBuf {
        self.keep = true;
        self.path.clone()
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn unique_install_path(plugins_root: &Path, kind: &str, plugin_id: &str) -> PathBuf {
    let sequence = NEXT_INSTALL_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    plugins_root.join(format!(
        ".{kind}-install-{plugin_id}-{}-{sequence}",
        std::process::id()
    ))
}

fn create_staging_dir(plugins_root: &Path, plugin_id: &str) -> Result<StagingDir, String> {
    for _ in 0..16 {
        let path = unique_install_path(plugins_root, "tmp", plugin_id);
        match fs::create_dir(&path) {
            Ok(()) => {
                return Ok(StagingDir { path, keep: false });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "创建插件安装暂存目录失败 {}: {error}",
                    path.display()
                ));
            }
        }
    }
    Err("无法创建唯一的插件安装暂存目录".to_string())
}

fn validate_staged_manifest(
    staging: &Path,
    expected_id: &str,
    expected_version: &str,
) -> Result<String, String> {
    let manifest_raw = fs::read_to_string(staging.join("plugin.json"))
        .map_err(|_| "压缩包缺少 plugin.json".to_string())?;
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest_raw).map_err(|e| format!("plugin.json 解析失败: {e}"))?;
    let parsed_manifest: PluginManifest = serde_json::from_value(manifest.clone())
        .map_err(|e| format!("plugin.json 结构无效: {e}"))?;
    if parsed_manifest.id != expected_id {
        return Err(format!(
            "包内插件 id '{}' 与市场条目 '{}' 不一致",
            parsed_manifest.id, expected_id
        ));
    }
    if parsed_manifest.version != expected_version {
        return Err(format!(
            "包内插件版本 '{}' 与市场条目 '{}' 不一致",
            parsed_manifest.version, expected_version
        ));
    }
    validate_plugin_api(&parsed_manifest)?;

    // 未知权限名在扫描时会被 `sanitize_permissions` 静默剔除（清单降到只剩 storage），
    // 插件作者看到的现象是「权限声明了却没生效」，很难定位。安装时直接拒绝，
    // 把问题挡在最早、信息最全的地方。
    if let Some(perms) = manifest.get("permissions").and_then(|v| v.as_array()) {
        let unknown: Vec<&str> = perms
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|p| !crate::core::permission::valid_permission(p))
            .collect();
        if !unknown.is_empty() {
            return Err(format!(
                "包内 plugin.json 声明了未知权限：{}（可用权限见 plugin-sdk/README.md 第 4 节）",
                unknown.join("、")
            ));
        }
    }

    Ok(parsed_manifest.name)
}

fn activate_staged_install(
    staging: &Path,
    plugins_root: &Path,
    plugin_id: &str,
) -> Result<(), String> {
    let _swap_guard = INSTALL_SWAP_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dest = plugins_root.join(plugin_id);
    let backup = unique_install_path(plugins_root, "backup", plugin_id);
    let had_dest = dest.exists();

    if had_dest {
        fs::rename(&dest, &backup).map_err(|error| {
            format!(
                "备份旧插件目录失败 {} -> {}: {error}",
                dest.display(),
                backup.display()
            )
        })?;
    }

    if let Err(install_error) = fs::rename(staging, &dest) {
        let restore_error = if had_dest {
            fs::rename(&backup, &dest).err()
        } else {
            None
        };
        let _ = fs::remove_dir_all(staging);
        return Err(match restore_error {
            Some(error) => format!("替换插件目录失败: {install_error}；恢复旧版本也失败: {error}"),
            None => format!("替换插件目录失败: {install_error}"),
        });
    }

    if had_dest {
        if let Err(error) = fs::remove_dir_all(&backup) {
            // 新版本已经落位；备份删除失败只留下隐藏垃圾，不应把安装结果
            // 反向报告成失败。下次启动 / 用户清理会回收它。
            eprintln!(
                "[Kitova] 删除插件安装备份失败 {}: {error}",
                backup.display()
            );
        }
    }
    Ok(())
}

// ---------------- 安装任务 ----------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MarketInstallStage {
    Idle,
    Downloading,
    Verifying,
    Installing,
    Done,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketInstallStatus {
    pub stage: MarketInstallStage,
    pub plugin_id: String,
    pub plugin_name: String,
    pub version: String,
    pub downloaded_bytes: u64,
    pub content_length: Option<u64>,
    pub error: Option<String>,
}

impl Default for MarketInstallStatus {
    fn default() -> Self {
        Self {
            stage: MarketInstallStage::Idle,
            plugin_id: String::new(),
            plugin_name: String::new(),
            version: String::new(),
            downloaded_bytes: 0,
            content_length: None,
            error: None,
        }
    }
}

struct MarketInstallRuntime {
    status: MarketInstallStatus,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    generation: u64,
    cancel: Arc<AtomicBool>,
}

impl Default for MarketInstallRuntime {
    fn default() -> Self {
        Self {
            status: MarketInstallStatus::default(),
            task: None,
            generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Default)]
pub struct MarketInstallManager {
    inner: Mutex<MarketInstallRuntime>,
}

impl MarketInstallManager {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, MarketInstallRuntime>, String> {
        self.inner
            .lock()
            .map_err(|_| "安装状态锁已损坏".to_string())
    }

    pub fn snapshot(&self) -> Result<MarketInstallStatus, String> {
        Ok(self.lock()?.status.clone())
    }

    fn begin(&self, entry: &MarketEntry) -> Result<(u64, Arc<AtomicBool>), String> {
        let mut runtime = self.lock()?;
        if matches!(
            runtime.status.stage,
            MarketInstallStage::Downloading
                | MarketInstallStage::Verifying
                | MarketInstallStage::Installing
        ) {
            return Err("已有安装任务进行中，请等待完成或取消".into());
        }
        if let Some(task) = runtime.task.take() {
            task.abort();
        }
        runtime.generation = runtime.generation.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        runtime.cancel = cancel.clone();
        runtime.status = MarketInstallStatus {
            stage: MarketInstallStage::Downloading,
            plugin_id: entry.id.clone(),
            plugin_name: entry.name.clone(),
            version: entry.version.clone(),
            downloaded_bytes: 0,
            content_length: None,
            error: None,
        };
        Ok((runtime.generation, cancel))
    }

    fn progress(&self, generation: u64, downloaded_bytes: u64, content_length: Option<u64>) {
        let Ok(mut runtime) = self.lock() else {
            return;
        };
        if runtime.generation != generation
            || runtime.status.stage != MarketInstallStage::Downloading
        {
            return;
        }
        runtime.status.downloaded_bytes = downloaded_bytes;
        if content_length.is_some() {
            runtime.status.content_length = content_length;
        }
    }

    fn set_stage(&self, generation: u64, stage: MarketInstallStage) -> bool {
        let Ok(mut runtime) = self.lock() else {
            return false;
        };
        if runtime.generation != generation {
            return false;
        }
        runtime.status.stage = stage;
        runtime.status.error = None;
        true
    }

    fn finish(&self, generation: u64, stage: MarketInstallStage, error: Option<String>) {
        let Ok(mut runtime) = self.lock() else {
            return;
        };
        if runtime.generation != generation {
            return;
        }
        runtime.status.stage = stage;
        runtime.status.error = error;
        runtime.task = None;
        if stage == MarketInstallStage::Done {
            if let Some(total) = runtime.status.content_length {
                runtime.status.downloaded_bytes = total;
            }
        }
    }

    fn attach_task(
        &self,
        generation: u64,
        task: tauri::async_runtime::JoinHandle<()>,
    ) -> Result<(), String> {
        let mut runtime = self.lock()?;
        if runtime.generation != generation {
            task.abort();
            return Err("安装任务已被新的操作替代".into());
        }
        if matches!(
            runtime.status.stage,
            MarketInstallStage::Done | MarketInstallStage::Error | MarketInstallStage::Cancelled
        ) {
            // 极快的失败 / 完成可能在句柄挂上之前就结束，不要留下旧句柄。
            task.abort();
            return Ok(());
        }
        runtime.task = Some(task);
        Ok(())
    }

    fn cancel(&self) -> Result<MarketInstallStatus, String> {
        let mut runtime = self.lock()?;
        if runtime.status.stage != MarketInstallStage::Downloading {
            return Err("当前阶段无法取消下载".into());
        }
        runtime.cancel.store(true, Ordering::Relaxed);
        runtime.generation = runtime.generation.wrapping_add(1);
        if let Some(task) = runtime.task.take() {
            task.abort();
        }
        runtime.status.stage = MarketInstallStage::Cancelled;
        runtime.status.error = None;
        Ok(runtime.status.clone())
    }
}

/// 带进度回调的下载。取消标志在每个 chunk 之间检查；本地文件读取是阻塞的，
/// 只在读取前后检查一次。
async fn fetch_bytes_with_progress(
    target: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("已取消下载".into());
    }
    if target.starts_with("http://") || target.starts_with("https://") {
        let mut resp = http()
            .get(target)
            .send()
            .await
            .map_err(|e| format!("下载失败: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("下载失败: HTTP {status}"));
        }
        let content_length = resp.content_length();
        if let Some(len) = content_length {
            if len > MAX_DOWNLOAD_BYTES {
                return Err(format!("下载体积 {len} 超过上限 {MAX_DOWNLOAD_BYTES}"));
            }
        }
        on_progress(0, content_length);
        let mut buf: Vec<u8> = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("下载失败: {e}"))? {
            if cancel.load(Ordering::Relaxed) {
                return Err("已取消下载".into());
            }
            if buf.len() as u64 + chunk.len() as u64 > MAX_DOWNLOAD_BYTES {
                return Err(format!(
                    "下载体积超过上限 {MAX_DOWNLOAD_BYTES} 字节，已中止"
                ));
            }
            buf.extend_from_slice(&chunk);
            on_progress(buf.len() as u64, content_length);
        }
        Ok(buf)
    } else {
        let path = local_market_path(target)?;
        let bytes = tauri::async_runtime::spawn_blocking(move || read_local_market_bytes(path))
            .await
            .map_err(|error| format!("任务调度失败: {error}"))??;
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消下载".into());
        }
        let len = bytes.len() as u64;
        on_progress(len, Some(len));
        Ok(bytes)
    }
}

async fn perform_market_install(
    app: AppHandle,
    entry: MarketEntry,
    generation: u64,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    if !valid_plugin_id(&entry.id) {
        return Err(format!("非法插件 ID '{}'", entry.id));
    }
    // 'system' 是宿主保留 ID（系统插件，见 `crate::system_plugin`）：
    // 即使装进已安装目录也会被系统插件根压住，直接说清楚比装完「没反应」好
    if entry.id == crate::system_plugin::SYSTEM_PLUGIN_ID {
        return Err(format!(
            "'{0}' 是宿主保留 ID（系统插件），不能通过市场安装",
            entry.id
        ));
    }

    let manager = app.state::<MarketInstallManager>();
    let bytes = fetch_bytes_with_progress(&entry.download, &cancel, |downloaded, total| {
        manager.progress(generation, downloaded, total);
    })
    .await?;

    if !manager.set_stage(generation, MarketInstallStage::Verifying) {
        return Ok(());
    }

    // SHA-256、解压和清单校验都在阻塞线程完成；大 ZIP 的摘要计算同样是
    // CPU 重活，不能占住 async runtime 的工作线程。
    //
    // staging 必须和 dest 在同一文件系统：这样最后一步是 rename 而不是跨卷
    // 拷贝；固定 temp_dir 名称的旧实现还会让两个安装请求互相清空目录。
    let plugin_id = entry.id.clone();
    let expected_version = entry.version.clone();
    let expected_sha = entry.sha256.clone();
    let prepare_app = app.clone();
    let prepared = tauri::async_runtime::spawn_blocking(
        move || -> Result<(PathBuf, String, PathBuf), String> {
            if let Some(expect) = expected_sha {
                let actual = format!("{:x}", Sha256::digest(&bytes));
                if !actual.eq_ignore_ascii_case(&expect) {
                    return Err(format!("SHA-256 校验失败：期望 {expect}，实际 {actual}"));
                }
            }
            let plugins_root = plugins_dir(&prepare_app)?;
            let staging = create_staging_dir(&plugins_root, &plugin_id)?;
            extract_zip(&bytes, staging.path())?;
            let name = validate_staged_manifest(staging.path(), &plugin_id, &expected_version)?;
            let staging_path = staging.into_path();
            Ok((plugins_root, name, staging_path))
        },
    )
    .await
    .map_err(|error| format!("任务调度失败: {error}"))?;
    let (plugins_root, _name, staging_path) = prepared?;

    if !manager.set_stage(generation, MarketInstallStage::Installing) {
        let _ = fs::remove_dir_all(&staging_path);
        return Ok(());
    }

    // 先关掉旧窗口及全部后台子窗口，避免 Windows 文件锁导致目录替换失败。
    crate::plugin_window::close_plugin_all_windows(&app, &entry.id);

    // backup-then-replace：旧 dest 先移到隐藏备份，staging rename 成功后才
    // 删除备份；rename 失败则把备份恢复回来，已有插件不会因安装失败被清空。
    let swap_staging = staging_path.clone();
    let swap_root = plugins_root.clone();
    let swap_id = entry.id.clone();
    let swap_result = tauri::async_runtime::spawn_blocking(move || {
        activate_staged_install(&swap_staging, &swap_root, &swap_id)
    })
    .await
    .map_err(|error| format!("任务调度失败: {error}"))
    .and_then(|result| result);
    if let Err(error) = swap_result {
        let cleanup = staging_path;
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let _ = fs::remove_dir_all(cleanup);
        })
        .await;
        return Err(error);
    }

    // **重建注册表**，必须早于注册热键与广播。
    //
    // 此前只广播 plugins_changed、不重扫磁盘：前端收到事件后 list_plugins
    // 拿到的还是旧表，新插件根本不显示；只有文件监控的防抖刷新兜底，
    // 而 start_plugins_watcher 有多条提前 return 的失败路径 ——
    // 监控没起来时，装完的插件要等到重启才出现。
    // 热键同理：register_all 读的是注册表，不重建就不会注册新插件的热键。
    let refresh_app = app.clone();
    let refresh_result = tauri::async_runtime::spawn_blocking(move || {
        refresh_app.state::<PluginRegistry>().refresh(&refresh_app)
    })
    .await
    .map_err(|error| format!("任务调度失败: {error}"))?;
    match refresh_result {
        Ok(n) => eprintln!("[Kitova] 安装后插件注册表已刷新：{n} 个插件"),
        Err(e) => eprintln!("[Kitova] 安装后插件注册表刷新失败: {e}"),
    }

    // 刷新热键 + 广播变更（安装后插件处于未授权状态，需在面板授权）
    if let Err(e) = hotkey::register_all(&app) {
        eprintln!("[Kitova] 安装后热键刷新失败: {e}");
    }
    // 走事件总线的统一入口：事件名与 payload 类型集中在 bus.rs，
    // 不在这里裸写字符串（否则改名时漏改、前端契约静默失效）
    crate::bus::plugins_changed(&app, app.state::<PluginRegistry>().len());

    Ok(())
}

/// 启动市场安装任务并立即返回初始状态；前端通过 `market_install_status` 轮询。
#[tauri::command]
pub fn market_install(app: AppHandle, entry: MarketEntry) -> Result<MarketInstallStatus, String> {
    let manager = app.state::<MarketInstallManager>();
    let (generation, cancel) = manager.begin(&entry)?;
    let task_app = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let manager = task_app.state::<MarketInstallManager>();
        let result =
            perform_market_install(task_app.clone(), entry, generation, cancel.clone()).await;
        match result {
            Ok(()) => manager.finish(generation, MarketInstallStage::Done, None),
            Err(_) if cancel.load(Ordering::Relaxed) => {
                manager.finish(generation, MarketInstallStage::Cancelled, None)
            }
            Err(error) => manager.finish(generation, MarketInstallStage::Error, Some(error)),
        }
    });
    manager.attach_task(generation, task)?;
    manager.snapshot()
}

#[tauri::command]
pub fn market_install_status(
    manager: State<'_, MarketInstallManager>,
) -> Result<MarketInstallStatus, String> {
    manager.snapshot()
}

#[tauri::command]
pub fn market_install_cancel(app: AppHandle) -> Result<MarketInstallStatus, String> {
    app.state::<MarketInstallManager>().cancel()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_index_defaults_api_version_and_reads_explicit_version() {
        let old: MarketIndex = serde_json::from_str(r#"{"plugins":[]}"#).unwrap();
        assert_eq!(old.api_version, crate::core::plugin::PLUGIN_API_VERSION);
        let current: MarketIndex =
            serde_json::from_str(r#"{"apiVersion":1,"plugins":[]}"#).unwrap();
        assert_eq!(current.api_version, 1);
    }

    #[test]
    fn market_entry_parses_camel_case() {
        let e: MarketEntry = serde_json::from_str(
            r#"{"id":"note","name":"速记","version":"0.1.0","download":"packages/note-0.1.0.zip","sha256":"abc"}"#,
        )
        .unwrap();
        assert_eq!(e.sha256.as_deref(), Some("abc"));
        assert_eq!(e.author, "");
        assert_eq!(e.source_id, "");
    }

    fn source(id: &str, name: &str) -> MarketSourceConfig {
        MarketSourceConfig {
            id: id.into(),
            name: name.into(),
            location: format!("https://{id}.example.com/index.json"),
            enabled: true,
        }
    }

    fn entry(id: &str, version: &str, source_id: &str) -> MarketEntry {
        MarketEntry {
            id: id.into(),
            name: id.into(),
            version: version.into(),
            description: String::new(),
            author: String::new(),
            download: format!("packages/{id}-{version}.zip"),
            sha256: None,
            source_id: source_id.into(),
            source_name: source_id.into(),
            source_location: format!("https://{source_id}.example.com/index.json"),
        }
    }

    #[test]
    fn multi_source_fetch_keeps_first_source_entry_and_counts_duplicates() {
        let fetched = vec![
            MarketSourceFetch {
                status: MarketSourceStatus {
                    id: "primary".into(),
                    name: "主市场".into(),
                    location: "https://primary.example.com/index.json".into(),
                    ok: true,
                    entry_count: 2,
                    duplicate_count: 0,
                    stale: false,
                    fetched_at: None,
                    error: None,
                },
                entries: vec![
                    entry("note", "2.0.0", "primary"),
                    entry("app", "1.0.0", "primary"),
                ],
            },
            MarketSourceFetch {
                status: MarketSourceStatus {
                    id: "mirror".into(),
                    name: "镜像市场".into(),
                    location: "https://mirror.example.com/index.json".into(),
                    ok: true,
                    entry_count: 2,
                    duplicate_count: 0,
                    stale: false,
                    fetched_at: None,
                    error: None,
                },
                entries: vec![
                    entry("note", "1.0.0", "mirror"),
                    entry("extra", "1.0.0", "mirror"),
                ],
            },
            failed_source_fetch(source("offline", "离线源"), "连接失败".into()),
        ];
        let merged = merge_market_sources(fetched);
        assert_eq!(
            merged
                .entries
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            vec!["note", "app", "extra"]
        );
        assert_eq!(merged.entries[0].version, "2.0.0");
        assert_eq!(merged.entries[0].source_id, "primary");
        assert_eq!(merged.sources.len(), 3);
        assert_eq!(merged.sources[1].entry_count, 1);
        assert_eq!(merged.sources[1].duplicate_count, 1);
        assert!(!merged.sources[2].ok);
        assert_eq!(merged.sources[2].error.as_deref(), Some("连接失败"));
    }

    #[test]
    fn bundled_market_sync_copies_and_refreshes_index_and_packages() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "kitova-bundled-market-test-{}-{nonce}",
            std::process::id()
        ));
        let source = root.join("source");
        let destination = root.join("destination");
        fs::create_dir_all(source.join("packages")).unwrap();
        fs::create_dir_all(&destination).unwrap();
        fs::write(source.join("index.json"), r#"{"plugins":[]}"#).unwrap();
        fs::write(source.join("packages").join("demo.zip"), b"first").unwrap();
        fs::write(source.join("packages").join("notes.txt"), b"ignored").unwrap();
        fs::write(destination.join("keep.txt"), b"user file").unwrap();

        assert_eq!(sync_bundled_market(&source, &destination).unwrap(), 2);
        assert_eq!(
            fs::read_to_string(destination.join("index.json")).unwrap(),
            r#"{"plugins":[]}"#
        );
        assert_eq!(
            fs::read(destination.join("packages").join("demo.zip")).unwrap(),
            b"first"
        );
        assert!(!destination.join("packages").join("notes.txt").exists());
        assert_eq!(
            fs::read_to_string(destination.join("keep.txt")).unwrap(),
            "user file"
        );

        fs::write(source.join("index.json"), r#"{"plugins":[{"id":"demo"}]}"#).unwrap();
        fs::write(source.join("packages").join("demo.zip"), b"second").unwrap();
        assert_eq!(sync_bundled_market(&source, &destination).unwrap(), 2);
        assert!(fs::read_to_string(destination.join("index.json"))
            .unwrap()
            .contains("demo"));
        assert_eq!(
            fs::read(destination.join("packages").join("demo.zip")).unwrap(),
            b"second"
        );

        // 同长度但内容不同也必须被发现（走流式比较，不能只比 metadata.len）。
        fs::write(source.join("packages").join("demo.zip"), b"other").unwrap();
        assert_eq!(sync_bundled_market(&source, &destination).unwrap(), 1);
        assert_eq!(
            fs::read(destination.join("packages").join("demo.zip")).unwrap(),
            b"other"
        );
        assert_eq!(sync_bundled_market(&source, &destination).unwrap(), 0);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn staged_swap_replaces_existing_plugin_and_removes_backup() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "kitova-market-swap-ok-test-{}-{nonce}",
            std::process::id()
        ));
        let dest = root.join("demo");
        let staging = root.join(".tmp-install-demo-ok");
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(&staging).unwrap();
        fs::write(dest.join("version.txt"), b"old").unwrap();
        fs::write(staging.join("version.txt"), b"new").unwrap();

        activate_staged_install(&staging, &root, "demo").unwrap();
        assert_eq!(fs::read(dest.join("version.txt")).unwrap(), b"new");
        assert!(!staging.exists());
        assert!(fs::read_dir(&root).unwrap().flatten().all(|entry| !entry
            .file_name()
            .to_string_lossy()
            .contains("backup-install")));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_staged_swap_restores_existing_plugin_directory() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "kitova-market-swap-test-{}-{nonce}",
            std::process::id()
        ));
        let dest = root.join("demo");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("version.txt"), b"old").unwrap();

        // 不创建 staging：rename(staging, dest) 必然失败，随后必须把备份恢复。
        let missing_staging = root.join(".tmp-install-demo-missing");
        let error = activate_staged_install(&missing_staging, &root, "demo").unwrap_err();
        assert!(error.contains("替换插件目录失败"));
        assert_eq!(fs::read(dest.join("version.txt")).unwrap(), b"old");
        assert!(fs::read_dir(&root).unwrap().flatten().all(|entry| !entry
            .file_name()
            .to_string_lossy()
            .contains("backup-install")));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn local_source_loads_and_resolves_relative_downloads() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "kitova-market-source-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let index_path = dir.join("index.json");
        fs::write(
            &index_path,
            r#"{"apiVersion":1,"plugins":[{"id":"demo","name":"演示","version":"1.0.0","download":"packages/demo.zip"}]}"#,
        )
        .unwrap();
        let source_config = MarketSourceConfig {
            id: "demo-source".into(),
            name: "本地测试源".into(),
            location: index_path.to_string_lossy().to_string(),
            enabled: true,
        };
        let text = String::from_utf8(
            tauri::async_runtime::block_on(fetch_bytes(&source_config.location)).unwrap(),
        )
        .unwrap();
        let entries = parse_market_index(&source_config, &text).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source_id, "demo-source");
        assert_eq!(entries[0].source_name, "本地测试源");
        assert!(entries[0]
            .download
            .replace('\\', "/")
            .ends_with("packages/demo.zip"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn source_cache_roundtrips_and_rejects_other_location() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "kitova-market-cache-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let primary = source("primary", "主市场");
        let text = r#"{"apiVersion":1,"plugins":[]}"#;

        write_source_cache(&dir, &primary, text, 42).unwrap();
        let cache = read_source_cache(&dir, &primary).unwrap();
        assert_eq!(cache.fetched_at, 42);
        assert_eq!(cache.index, text);
        assert!(read_source_cache(&dir, &source("mirror", "镜像")).is_none());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn relative_downloads_resolve_against_http_and_local_sources() {
        assert_eq!(
            resolve_download_target(
                "https://example.com/market/index.json",
                "packages/plugin.zip"
            )
            .unwrap(),
            "https://example.com/market/packages/plugin.zip"
        );
        assert_eq!(
            resolve_download_target("https://example.com/market/index.json", "/downloads/a.zip")
                .unwrap(),
            "https://example.com/downloads/a.zip"
        );
        let local = resolve_download_target("D:/market/index.json", "packages/plugin.zip").unwrap();
        assert!(
            local
                .replace('\\', "/")
                .ends_with("market/packages/plugin.zip"),
            "actual: {local}"
        );
        assert_eq!(
            resolve_download_target("D:/market/index.json", "https://cdn.example.com/a.zip")
                .unwrap(),
            "https://cdn.example.com/a.zip"
        );
    }

    /// 安装时的权限名预检：未知权限必须在安装阶段就被拒绝。
    ///
    /// 若放行，`sanitize_permissions` 会在扫描时把它静默剔除（清单降到只剩 storage），
    /// 插件作者看到的现象是「权限声明了却没生效」，极难定位。
    #[test]
    fn unknown_permission_names_are_rejected_at_install() {
        let manifest: serde_json::Value = serde_json::from_str(
            r#"{"id":"a","permissions":["storage","clipbord:read","window"]}"#,
        )
        .unwrap();
        let unknown: Vec<&str> = manifest
            .get("permissions")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|p| !crate::core::permission::valid_permission(p))
            .collect();
        // 只有拼错的 `clipbord:read` 该被拒；`window` 虽未实现但名字合法（老清单兼容）
        assert_eq!(unknown, vec!["clipbord:read"]);
    }

    // ---------- 压缩包路径校验（安全边界，必须在写盘之前） ----------

    #[test]
    fn safe_join_accepts_normal_relative_paths() {
        let root = Path::new("C:/app/plugins/x");
        assert_eq!(
            safe_join(root, "index.html").unwrap(),
            root.join("index.html")
        );
        assert_eq!(
            safe_join(root, "js/app.js").unwrap(),
            root.join("js").join("app.js")
        );
        // 前导 ./ 是合法的相对写法
        assert_eq!(
            safe_join(root, "./js/app.js").unwrap(),
            root.join("js").join("app.js")
        );
    }

    /// 越界路径必须在**写任何文件之前**被拒：ParentDir / RootDir / 盘符 / UNC
    #[test]
    fn safe_join_rejects_traversal_and_absolute_paths() {
        let root = Path::new("C:/app/plugins/x");
        for bad in [
            "../evil.txt",
            "a/../../evil.txt",
            "a/../b/evil.txt",
            "/abs/evil.txt",
            "C:/Windows/System32/evil.dll",
            "//server/share/evil.txt",
        ] {
            assert!(safe_join(root, bad).is_err(), "必须拒绝越界路径: {bad}");
        }
    }

    /// 空路径 / 只有 ./ 的条目没有落点，应拒绝而不是拼出 root 本身
    #[test]
    fn safe_join_rejects_empty_paths() {
        let root = Path::new("C:/app/plugins/x");
        assert!(safe_join(root, "").is_err());
        assert!(safe_join(root, "./").is_err());
    }

    #[test]
    fn staged_manifest_rejects_version_mismatch() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let staging = std::env::temp_dir().join(format!(
            "kitova-market-manifest-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&staging).unwrap();
        fs::write(
            staging.join("plugin.json"),
            r#"{"id":"demo","name":"Demo","version":"2.0.0"}"#,
        )
        .unwrap();

        let error = validate_staged_manifest(&staging, "demo", "1.0.0").unwrap_err();
        assert!(error.contains("包内插件版本"), "unexpected error: {error}");
        assert_eq!(
            validate_staged_manifest(&staging, "demo", "2.0.0").unwrap(),
            "Demo"
        );

        let _ = fs::remove_dir_all(staging);
    }

    #[test]
    fn install_manager_rejects_concurrent_jobs_and_cancels_download() {
        let manager = MarketInstallManager::default();
        let demo = entry("demo", "1.0.0", "src");
        let (generation, cancel) = manager.begin(&demo).unwrap();
        assert_eq!(
            manager.snapshot().unwrap().stage,
            MarketInstallStage::Downloading
        );
        assert!(manager.begin(&demo).is_err());

        manager.progress(generation, 10, Some(20));
        let status = manager.snapshot().unwrap();
        assert_eq!(status.downloaded_bytes, 10);
        assert_eq!(status.content_length, Some(20));

        let cancelled = manager.cancel().unwrap();
        assert_eq!(cancelled.stage, MarketInstallStage::Cancelled);
        assert!(cancel.load(Ordering::Relaxed));

        // 取消后旧任务的完成回调必须被 generation 挡住。
        manager.finish(generation, MarketInstallStage::Done, None);
        assert_eq!(
            manager.snapshot().unwrap().stage,
            MarketInstallStage::Cancelled
        );

        let (next, _) = manager.begin(&demo).unwrap();
        assert_ne!(next, generation);
    }

    #[test]
    fn install_manager_exposes_error_and_allows_retry() {
        let manager = MarketInstallManager::default();
        let demo = entry("demo", "1.0.0", "src");
        let (generation, _) = manager.begin(&demo).unwrap();
        manager.finish(
            generation,
            MarketInstallStage::Error,
            Some("网络失败".into()),
        );

        let status = manager.snapshot().unwrap();
        assert_eq!(status.stage, MarketInstallStage::Error);
        assert_eq!(status.error.as_deref(), Some("网络失败"));
        assert!(manager.begin(&demo).is_ok());
    }

    #[test]
    fn attach_task_keeps_live_task_during_verifying_and_installing() {
        tauri::async_runtime::block_on(async {
            let manager = MarketInstallManager::default();
            let demo = entry("demo", "1.0.0", "src");
            let (generation, _) = manager.begin(&demo).unwrap();
            assert!(manager.set_stage(generation, MarketInstallStage::Verifying));

            let (tx, mut rx) = tauri::async_runtime::channel::<()>(1);
            let handle = tauri::async_runtime::spawn(async move {
                let _ = rx.recv().await;
            });
            manager.attach_task(generation, handle).unwrap();
            assert!(manager.set_stage(generation, MarketInstallStage::Installing));
            // 如果 attach_task 错误 abort 了任务，try_send 会因为接收端被 drop 而失败
            assert!(tx.try_send(()).is_ok());
            manager.finish(generation, MarketInstallStage::Done, None);
        });
    }

    #[test]
    fn extract_zip_aborts_before_writing_unbounded_payload() {
        let tmp = std::env::temp_dir().join("kitova-test-zip-limit");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default();
            use std::io::Write as _;
            writer.start_file("a.txt", options).unwrap();
            writer.write_all(&[b'A'; 100]).unwrap();
            writer.start_file("b.txt", options).unwrap();
            writer.write_all(&[b'B'; 100]).unwrap();
            writer.finish().unwrap();
        }
        let err = extract_zip_with_limit(&buf.into_inner(), &tmp, 128).unwrap_err();
        assert!(err.contains("上限"), "unexpected error: {err}");
        assert!(!tmp.join("b.txt").exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn local_market_path_decodes_windows_file_uri() {
        let parsed = local_market_path("file:///C:/foo%20bar/a.zip").unwrap();
        let expected = PathBuf::from(r"C:\foo bar\a.zip");
        assert_eq!(PathBuf::from(parsed), expected);
    }
}
