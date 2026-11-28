//! 二维码插件的 Rust sidecar：JSON-RPC 2.0 over stdio（行分隔）。
//!
//! 宿主只负责拉起/回收进程；算法、文件对话框、历史落盘都在这里，
//! 因此插件包不依赖宿主版本的二维码命令。

use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use qr_core::qr::{self, DecodeLimits, EcChoice, EcLevel, EncodeOptions};
use qr_core::store::qr::{self as history, QrHistory, QrStyleSnapshot};
use serde_json::{json, Value};

fn main() {
    eprintln!("[qr-sidecar] 已启动，等待 JSON-RPC 请求…");
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Some(response) = handle_line(&line) else {
            continue;
        };
        let mut out = stdout.lock();
        let _ = writeln!(out, "{response}");
        let _ = out.flush();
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
        "encode" => encode(params),
        "decode_bytes" => decode_bytes(params),
        "decode_path" => decode_path(params),
        "pick_images" => pick_images(params),
        "save_image" => save_image(params),
        "history_list" => history_list(),
        "history_add" => history_add(params),
        "history_remove" => history_remove(params),
        "history_clear" => history_clear(),
        "open_url" => open_url(params),
        "reveal_path" => reveal_path(params),
        other => Err(format!("method not found: {other}")),
    }
}

// ---------------------------------------------------------------------------
// 编码 / 解码
// ---------------------------------------------------------------------------

fn encode(params: Value) -> Result<Value, String> {
    let text = required_string(&params, "text")?;
    let ecc = params.get("ecc").and_then(Value::as_str).unwrap_or("auto");
    let has_logo = params
        .get("hasLogo")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let version = params
        .get("version")
        .and_then(Value::as_u64)
        .map(|v| v as u8);

    let options = EncodeOptions {
        ecc: parse_ecc(ecc)?,
        has_logo,
        version,
    };
    let encoded = qr::encode(&text, &options).map_err(|error| error.to_string())?;

    Ok(json!({
        "version": encoded.version,
        "ecc": encoded.ecc.as_str(),
        "size": encoded.size,
        "modules": STANDARD.encode(encoded.modules),
        "usedBits": encoded.used_bits,
        "capacityBits": encoded.capacity_bits,
        "usedBytes": encoded.used_bytes,
        "byteCapacity": encoded.byte_capacity,
        "autoEcc": encoded.auto_ecc,
        "warnings": encoded.warnings,
    }))
}

fn decode_bytes(params: Value) -> Result<Value, String> {
    let data = required_string(&params, "dataBase64")?;
    let limits = DecodeLimits::default();
    if data.len() > limits.max_bytes / 3 * 4 + 4096 {
        return Ok(decode_too_large(limits.max_bytes));
    }
    let bytes = STANDARD
        .decode(data.as_bytes())
        .map_err(|error| format!("图片数据不是有效的 Base64: {error}"))?;

    let mut response = qr::decode_bytes(&bytes, &limits);
    if let Some(name) = params.get("name").and_then(Value::as_str) {
        if let Some(failure) = response.failure.as_mut() {
            if !name.trim().is_empty() {
                failure.detail = Some(match failure.detail.take() {
                    Some(detail) if !detail.is_empty() => format!("{name}: {detail}"),
                    _ => name.to_string(),
                });
            }
        }
    }
    serde_json::to_value(response).map_err(|error| error.to_string())
}

fn decode_path(params: Value) -> Result<Value, String> {
    let path = PathBuf::from(required_string(&params, "path")?);
    let meta = std::fs::metadata(&path)
        .map_err(|error| format!("读取图片失败 {}: {error}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("不是文件: {}", path.display()));
    }
    let limits = DecodeLimits::default();
    if meta.len() > limits.max_bytes as u64 {
        return Ok(decode_too_large(limits.max_bytes));
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("读取图片失败 {}: {error}", path.display()))?;
    let response = qr::decode_bytes(&bytes, &limits);
    serde_json::to_value(response).map_err(|error| error.to_string())
}

fn decode_too_large(max_bytes: usize) -> Value {
    json!({
        "results": [],
        "attempts": 0,
        "durationMs": 0,
        "failure": {
            "code": "too_large",
            "message": format!("图片超过 {} MB 上限", max_bytes / 1024 / 1024),
            "detail": null
        }
    })
}

fn parse_ecc(value: &str) -> Result<EcChoice, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" | "" => Ok(EcChoice::Auto),
        "l" => Ok(EcChoice::Fixed(EcLevel::L)),
        "m" => Ok(EcChoice::Fixed(EcLevel::M)),
        "q" => Ok(EcChoice::Fixed(EcLevel::Q)),
        "h" => Ok(EcChoice::Fixed(EcLevel::H)),
        other => Err(format!(
            "未知容错等级 '{other}'（可选 auto / L / M / Q / H）"
        )),
    }
}

// ---------------------------------------------------------------------------
// 文件
// ---------------------------------------------------------------------------

fn pick_images(_params: Value) -> Result<Value, String> {
    let files = rfd::FileDialog::new()
        .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
        .pick_files()
        .unwrap_or_default()
        .into_iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    Ok(json!(files))
}

fn save_image(params: Value) -> Result<Value, String> {
    let format = required_string(&params, "format")?.to_ascii_lowercase();
    let suggested_name = params
        .get("suggestedName")
        .and_then(Value::as_str)
        .unwrap_or("qrcode");

    let (bytes, ext, filter) = match format.as_str() {
        "png" => {
            let data = required_string(&params, "dataBase64")?;
            let bytes = STANDARD
                .decode(data.as_bytes())
                .map_err(|error| format!("PNG 数据不是有效的 Base64: {error}"))?;
            validate_png(&bytes)?;
            (bytes, "png", "PNG 图片")
        }
        "svg" => {
            let svg = required_string(&params, "svg")?;
            validate_svg(&svg)?;
            (svg.into_bytes(), "svg", "SVG 矢量图")
        }
        _ => return Err(format!("不支持的导出格式 '{format}'")),
    };

    let file_name = ensure_extension(suggested_name, ext);
    let Some(mut path) = rfd::FileDialog::new()
        .add_filter(filter, &[ext])
        .set_file_name(&file_name)
        .save_file()
    else {
        return Ok(Value::Null);
    };
    if path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| !value.eq_ignore_ascii_case(ext))
        .unwrap_or(true)
    {
        path.set_extension(ext);
    }
    std::fs::write(&path, bytes)
        .map_err(|error| format!("写入文件失败 {}: {error}", path.display()))?;
    Ok(json!({ "path": path.to_string_lossy() }))
}

fn validate_png(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("PNG 超过 32MB 上限".into());
    }
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if !bytes.starts_with(PNG) {
        return Err("不是有效的 PNG 文件".into());
    }
    Ok(())
}

fn validate_svg(svg: &str) -> Result<(), String> {
    if svg.len() > 5 * 1024 * 1024 {
        return Err("SVG 超过 5MB 上限".into());
    }
    if !svg.trim_start().starts_with("<svg") {
        return Err("不是有效的 SVG 文件".into());
    }
    let lower = svg.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "javascript:",
        "onload=",
        "onerror=",
        "onclick=",
        "onmouseover=",
    ] {
        if lower.contains(forbidden) {
            return Err(format!("SVG 包含不允许的内容（{forbidden}）"));
        }
    }
    for prefix in ["href=\"http", "href='http", "href=\"file", "href='file"] {
        if lower.contains(prefix) {
            return Err("SVG 不允许引用外部资源".into());
        }
    }
    Ok(())
}

fn ensure_extension(name: &str, ext: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return format!("qrcode.{ext}");
    }
    if name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
        name.to_string()
    } else {
        format!("{name}.{ext}")
    }
}

// ---------------------------------------------------------------------------
// 历史
// ---------------------------------------------------------------------------

struct HistoryPaths {
    primary: PathBuf,
    fallback: PathBuf,
    low_integrity_fallback: PathBuf,
}

impl HistoryPaths {
    fn candidates(&self) -> [&Path; 3] {
        [&self.primary, &self.fallback, &self.low_integrity_fallback]
    }

    /// 读取最近修改的候选文件。
    ///
    /// 主文件写失败后会落到低完整性临时目录；如果下一次仍优先读主文件，就会把
    /// 已经成功写入的删除/清空结果覆盖回旧数据。按 mtime 选择可避免这种“假成功”。
    fn existing(&self) -> PathBuf {
        self.candidates()
            .into_iter()
            .filter_map(|path| {
                fs::metadata(path)
                    .ok()
                    .and_then(|metadata| metadata.modified().ok())
                    .map(|modified| (modified, path))
            })
            .max_by_key(|(modified, _)| *modified)
            .map(|(_, path)| path.to_path_buf())
            .unwrap_or_else(|| self.primary.clone())
    }

    fn save(&self, store: &QrHistory) -> Result<(), String> {
        let mut errors = Vec::new();
        for path in self.candidates() {
            match history::save(path, store) {
                Ok(()) => {
                    // 尽量清掉较旧副本；低完整性进程可能无权删除主文件，失败不影响结果。
                    for stale in self
                        .candidates()
                        .into_iter()
                        .filter(|candidate| *candidate != path)
                    {
                        let _ = fs::remove_file(stale);
                    }
                    return Ok(());
                }
                Err(error) => errors.push(error),
            }
        }
        Err(errors.join("；所有历史存储位置均不可写"))
    }
}

fn history_paths() -> Result<HistoryPaths, String> {
    let fallback = std::env::temp_dir().join("kitova-qrcode-history.json");
    // Windows 的低完整性进程（例如从低完整性目录启动的 sidecar）只能写
    // Low Mandatory Level 目录；`%TEMP%\Low` 是系统为这类进程保留的位置。
    let low_integrity_fallback = std::env::temp_dir()
        .join("Low")
        .join("kitova-qrcode-history.json");
    if let Some(path) = std::env::var_os("KITOVA_QR_HISTORY_PATH") {
        return Ok(HistoryPaths {
            primary: PathBuf::from(path),
            fallback,
            low_integrity_fallback,
        });
    }
    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| "取不到 APPDATA，无法定位二维码历史".to_string())?;
    Ok(HistoryPaths {
        primary: PathBuf::from(appdata)
            .join("app.kitova.desktop")
            .join("qrcode-history.json"),
        fallback,
        low_integrity_fallback,
    })
}

fn history_list() -> Result<Value, String> {
    let paths = history_paths()?;
    serde_json::to_value(history::load(&paths.existing())).map_err(|error| error.to_string())
}

fn history_add(params: Value) -> Result<Value, String> {
    let paths = history_paths()?;
    let kind = required_string(&params, "kind")?;
    let payload_type = required_string(&params, "payloadType")?;
    let text = required_string(&params, "text")?;
    let source = params
        .get("source")
        .and_then(Value::as_str)
        .map(str::to_string);
    let options = params
        .get("options")
        .filter(|value| !value.is_null())
        .cloned()
        .map(serde_json::from_value::<QrStyleSnapshot>)
        .transpose()
        .map_err(|error| format!("样式快照格式错误: {error}"))?;

    let mut store = history::load(&paths.existing());
    let (id, created_at) = history::add(&mut store, &kind, &payload_type, &text, source, options);
    paths.save(&store)?;
    Ok(json!({ "id": id, "createdAt": created_at }))
}

fn history_remove(params: Value) -> Result<Value, String> {
    let paths = history_paths()?;
    let id = params
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| "缺少历史 id".to_string())?;
    let mut store = history::load(&paths.existing());
    history::remove(&mut store, id);
    paths.save(&store)?;
    Ok(Value::Null)
}

fn history_clear() -> Result<Value, String> {
    let paths = history_paths()?;
    let mut store: QrHistory = history::load(&paths.existing());
    history::clear(&mut store);
    paths.save(&store)?;
    Ok(Value::Null)
}

// ---------------------------------------------------------------------------
// 剪贴板 / 系统
// ---------------------------------------------------------------------------

fn open_url(params: Value) -> Result<Value, String> {
    let url = required_string(&params, "url")?;
    if url.len() > 2048 {
        return Err("URL 过长".into());
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("只允许打开 http/https 链接".into());
    }
    if url.chars().any(|ch| ch.is_control()) {
        return Err("URL 含有非法控制字符".into());
    }
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map_err(|error| format!("打开链接失败: {error}"))?;
    Ok(Value::Null)
}

fn reveal_path(params: Value) -> Result<Value, String> {
    let path = required_string(&params, "path")?;
    let path = Path::new(&path);
    if !path.exists() {
        return Err("文件不存在".into());
    }
    Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn()
        .map_err(|error| format!("打开资源管理器失败: {error}"))?;
    Ok(Value::Null)
}

// ---------------------------------------------------------------------------
// 参数
// ---------------------------------------------------------------------------

fn required_string(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("缺少参数 '{key}'"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    fn test_dir(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("history-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn newest_existing_history_candidate_wins() {
        let dir = test_dir("newest");
        let paths = HistoryPaths {
            primary: dir.join("primary.json"),
            fallback: dir.join("fallback.json"),
            low_integrity_fallback: dir.join("low.json"),
        };

        fs::write(&paths.primary, "{}").unwrap();
        thread::sleep(Duration::from_millis(20));
        fs::write(&paths.fallback, "{}").unwrap();
        thread::sleep(Duration::from_millis(20));
        fs::write(&paths.low_integrity_fallback, "{}").unwrap();

        assert_eq!(paths.existing(), paths.low_integrity_fallback);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_falls_through_to_the_first_writable_candidate() {
        let dir = test_dir("fallback");
        let blocker = dir.join("not-a-directory");
        fs::write(&blocker, "x").unwrap();
        let paths = HistoryPaths {
            primary: blocker.join("history.json"),
            fallback: dir.join("fallback.json"),
            low_integrity_fallback: dir.join("low.json"),
        };
        let mut store = QrHistory::default();
        history::add(&mut store, "generated", "text", "fallback", None, None);

        paths.save(&store).unwrap();

        assert!(paths.fallback.exists());
        assert!(!paths.low_integrity_fallback.exists());
        assert_eq!(history::load(&paths.existing()).entries.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
