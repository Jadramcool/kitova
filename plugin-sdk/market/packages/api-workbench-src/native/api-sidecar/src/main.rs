//! API 工作台的原生 sidecar：在插件自己的进程中发送 HTTP 请求。
//!
//! WebView 本身不获得任意网络权限；sidecar 按用户请求发送一次 HTTP(S)
//! 请求，并限制超时与响应体大小。

use std::io::{BufRead, Read, Write};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::redirect::Policy;
use reqwest::Method;
use serde_json::{json, Value};

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MAX_TIMEOUT_MS: u64 = 120_000;
const DEFAULT_MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

fn main() {
    eprintln!("[api-sidecar] 已启动，等待 JSON-RPC 请求…");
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
        "send_request" => send_request(params),
        other => Err(format!("method not found: {other}")),
    }
}

fn required_string(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("缺少 {key}"))
}

fn parse_method(value: &str) -> Result<Method, String> {
    let method = value.trim().to_ascii_uppercase();
    Method::from_bytes(method.as_bytes()).map_err(|error| format!("非法 HTTP 方法：{error}"))
}

fn validate_url(value: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(value).map_err(|error| format!("URL 无效：{error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("只允许 http:// 或 https:// 请求".into());
    }
    Ok(url)
}

fn parse_headers(params: &Value) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    let Some(items) = params.get("headers").and_then(Value::as_array) else {
        return Ok(headers);
    };
    for item in items {
        if !item.get("enabled").and_then(Value::as_bool).unwrap_or(true) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if name.is_empty() {
            continue;
        }
        let value = item
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| format!("请求头名称无效 '{name}': {error}"))?;
        let value = HeaderValue::from_str(value)
            .map_err(|error| format!("请求头 '{name}' 的值无效: {error}"))?;
        headers.append(name, value);
    }
    Ok(headers)
}

fn body_mode(params: &Value) -> &str {
    params
        .pointer("/body/mode")
        .and_then(Value::as_str)
        .unwrap_or("none")
}

fn body_content(params: &Value) -> String {
    params
        .pointer("/body/content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn urlencoded_pairs(params: &Value) -> Vec<(String, String)> {
    params
        .pointer("/body/form")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.get("enabled").and_then(Value::as_bool).unwrap_or(true))
                .filter_map(|item| {
                    let key = item.get("key").and_then(Value::as_str)?.trim();
                    if key.is_empty() {
                        return None;
                    }
                    Some((
                        key.to_string(),
                        item.get("value")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn send_request(params: Value) -> Result<Value, String> {
    let method_text = required_string(&params, "method")?;
    let method = parse_method(&method_text)?;
    let url = validate_url(&required_string(&params, "url")?)?;
    let timeout_ms = params
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1_000, MAX_TIMEOUT_MS);
    let max_response_bytes = params
        .get("maxResponseBytes")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(DEFAULT_MAX_RESPONSE_BYTES)
        .clamp(64 * 1024, MAX_RESPONSE_BYTES);
    let follow_redirects = params
        .get("followRedirects")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut headers = parse_headers(&params)?;
    let mode = body_mode(&params);
    let has_content_type = headers.contains_key(CONTENT_TYPE);
    if !has_content_type {
        let content_type = match mode {
            "json" => Some("application/json"),
            "text" => Some("text/plain; charset=utf-8"),
            _ => None,
        };
        if let Some(value) = content_type {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(value));
        }
    }

    let client = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .redirect(if follow_redirects {
            Policy::limited(10)
        } else {
            Policy::none()
        })
        .build()
        .map_err(|error| format!("创建 HTTP 客户端失败：{error}"))?;

    let mut request = client.request(method, url).headers(headers);
    match mode {
        "json" | "text" | "raw" => {
            request = request.body(body_content(&params));
        }
        "urlencoded" => {
            request = request.form(&urlencoded_pairs(&params));
        }
        "none" | "" => {}
        other => return Err(format!("不支持的请求体模式 '{other}'")),
    }

    let started = Instant::now();
    let mut response = request
        .send()
        .map_err(|error| format!("请求失败：{error}"))?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let status = response.status();
    let final_url = response.url().to_string();
    let response_headers: Vec<Value> = response
        .headers()
        .iter()
        .map(|(name, value)| {
            json!({
                "name": name.as_str(),
                "value": value.to_str().unwrap_or("<binary>"),
            })
        })
        .collect();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let content_length = response.content_length();
    let mut bytes = Vec::new();
    response
        .by_ref()
        .take((max_response_bytes + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取响应失败：{error}"))?;
    let truncated = bytes.len() > max_response_bytes;
    if truncated {
        bytes.truncate(max_response_bytes);
    }
    let (body_text, body_base64, body_encoding) = match String::from_utf8(bytes.clone()) {
        Ok(text) => (Value::String(text), Value::Null, "utf8"),
        Err(_) => (
            Value::Null,
            Value::String(STANDARD.encode(&bytes)),
            "base64",
        ),
    };

    Ok(json!({
        "status": status.as_u16(),
        "statusText": status.canonical_reason().unwrap_or(""),
        "headers": response_headers,
        "bodyText": body_text,
        "bodyBase64": body_base64,
        "bodyEncoding": body_encoding,
        "bodyBytes": bytes.len(),
        "contentLength": content_length,
        "contentType": content_type,
        "elapsedMs": elapsed_ms,
        "finalUrl": final_url,
        "truncated": truncated,
        "maxResponseBytes": max_response_bytes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn rejects_non_http_schemes() {
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("ftp://example.com").is_err());
        assert!(validate_url("https://example.com/api").is_ok());
    }

    #[test]
    fn sends_a_local_json_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            let body = br#"{"ok":true}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        });
        let response = send_request(json!({
            "method": "GET",
            "url": format!("http://{address}/health"),
            "headers": [],
            "body": { "mode": "none" },
            "timeoutMs": 5000
        }))
        .unwrap();
        server.join().unwrap();
        assert_eq!(response.get("status").and_then(Value::as_u64), Some(200));
        assert_eq!(
            response.get("bodyEncoding").and_then(Value::as_str),
            Some("utf8")
        );
        assert!(response
            .get("bodyText")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .contains("\"ok\":true"));
    }

    #[test]
    fn rejects_invalid_header_names() {
        let params = json!({
            "headers": [{ "name": "bad header", "value": "x", "enabled": true }]
        });
        assert!(parse_headers(&params).is_err());
    }
}
