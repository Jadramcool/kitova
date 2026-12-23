//! HAR 1.2 / JSON 导出与可选敏感字段脱敏。

use crate::capture::store::{header_value, FlowRecord, HeaderPair};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub const REDACTED: &str = "***REDACTED***";

const SENSITIVE_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
    "x-access-token",
];

const SENSITIVE_KEYS: &[&str] = &[
    "password",
    "passwd",
    "secret",
    "token",
    "access_token",
    "refresh_token",
    "id_token",
    "api_key",
    "apikey",
    "client_secret",
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: String,
    pub count: usize,
    pub bytes: usize,
    pub redacted: bool,
}

pub fn export_to_file(
    records: &[FlowRecord],
    format: &str,
    path: &Path,
    redact: bool,
) -> Result<ExportResult, String> {
    let payload = match format {
        "json" => build_json_export(records, redact),
        _ => build_har_export(records, redact),
    };
    let text =
        serde_json::to_string_pretty(&payload).map_err(|e| format!("序列化导出内容失败：{e}"))?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败：{e}"))?;
        }
    }
    fs::write(path, text.as_bytes()).map_err(|e| format!("写入导出文件失败：{e}"))?;
    Ok(ExportResult {
        path: crate::adb::display_path(path),
        count: records.len(),
        bytes: text.len(),
        redacted: redact,
    })
}

pub fn build_har_export(records: &[FlowRecord], redact: bool) -> Value {
    let entries: Vec<Value> = records
        .iter()
        .map(|rec| {
            let started = format_rfc3339_ms(rec.ts_ms);
            let url_out = if redact {
                redact_url_query(&rec.url)
            } else {
                rec.url.clone()
            };
            let req_headers = maybe_redact_headers(&rec.req_headers, redact);
            let resp_headers = maybe_redact_headers(&rec.resp_headers, redact);
            let query = parse_query_pairs(&rec.url, redact);
            let req_ct = if rec.req_content_type.is_empty() {
                header_value(&rec.req_headers, "content-type")
            } else {
                rec.req_content_type.clone()
            };
            let resp_ct = if rec.resp_content_type.is_empty() {
                header_value(&rec.resp_headers, "content-type")
            } else {
                rec.resp_content_type.clone()
            };

            let req_body_text = body_to_har_text(&rec.req_body, &req_ct, redact);
            let post_data = if rec.req_body.is_empty() {
                json!({ "mimeType": req_ct })
            } else {
                json!({
                    "mimeType": req_ct,
                    "text": req_body_text,
                })
            };

            let resp_content = build_har_content(&rec.resp_body, &resp_ct, redact);

            json!({
                "startedDateTime": started,
                "time": rec.duration_ms,
                "request": {
                    "method": rec.method,
                    "url": url_out,
                    "httpVersion": rec.http_version,
                    "cookies": [],
                    "headers": req_headers,
                    "queryString": query,
                    "postData": post_data,
                    "headersSize": -1,
                    "bodySize": rec.req_len,
                },
                "response": {
                    "status": rec.status,
                    "statusText": rec.reason,
                    "httpVersion": rec.http_version,
                    "cookies": [],
                    "headers": resp_headers,
                    "content": resp_content,
                    "redirectURL": header_value(&rec.resp_headers, "location"),
                    "headersSize": -1,
                    "bodySize": rec.resp_len,
                },
                "cache": {},
                "timings": { "send": 0, "wait": rec.duration_ms, "receive": 0 },
                "serverIPAddress": rec.server_ip,
                "_source": rec.source,
                "_client": rec.client,
                "_error": rec.error,
            })
        })
        .collect();

    let first_time = entries
        .first()
        .and_then(|e| e.get("startedDateTime"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format_rfc3339_ms(0));

    json!({
        "log": {
            "version": "1.2",
            "creator": { "name": "Kitova Flutter Device Capture", "version": "1.0.0" },
            "comment": if redact { "Exported with sensitive fields redacted" } else { "Raw capture export" },
            "_redacted": redact,
            "pages": [{
                "startedDateTime": first_time,
                "id": "page_1",
                "title": "Kitova 真机抓包"
            }],
            "entries": entries
        }
    })
}

pub fn build_json_export(records: &[FlowRecord], redact: bool) -> Value {
    let items: Vec<Value> = records
        .iter()
        .map(|rec| {
            let req_ct = &rec.req_content_type;
            let resp_ct = &rec.resp_content_type;
            json!({
                "id": rec.id,
                "startedDateTime": format_rfc3339_ms(rec.ts_ms),
                "source": rec.source,
                "method": rec.method,
                "url": if redact { redact_url_query(&rec.url) } else { rec.url.clone() },
                "status": rec.status,
                "reason": rec.reason,
                "durationMs": rec.duration_ms,
                "client": rec.client,
                "serverIp": rec.server_ip,
                "error": rec.error,
                "requestHeaders": maybe_redact_headers(&rec.req_headers, redact),
                "responseHeaders": maybe_redact_headers(&rec.resp_headers, redact),
                "requestBody": body_to_har_text(&rec.req_body, req_ct, redact),
                "responseBody": build_har_content(&rec.resp_body, resp_ct, redact),
            })
        })
        .collect();

    json!({
        "version": 1,
        "_redacted": redact,
        "count": items.len(),
        "entries": items,
    })
}

pub fn is_sensitive_header(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    SENSITIVE_HEADERS.iter().any(|h| *h == low)
}

pub fn is_sensitive_key(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    SENSITIVE_KEYS.iter().any(|k| *k == low)
}

fn maybe_redact_headers(headers: &[HeaderPair], redact: bool) -> Vec<Value> {
    headers
        .iter()
        .map(|h| {
            let val = if redact && is_sensitive_header(&h.name) {
                REDACTED.to_string()
            } else {
                h.value.clone()
            };
            json!({ "name": h.name, "value": val })
        })
        .collect()
}

pub fn redact_url_query(url: &str) -> String {
    let Some(q_idx) = url.find('?') else {
        return url.to_string();
    };
    let (base, rest) = url.split_at(q_idx + 1);
    let (query, frag) = match rest.find('#') {
        Some(f) => (&rest[..f], &rest[f..]),
        None => (rest, ""),
    };
    let rewritten = redact_form_string(query);
    format!("{base}{rewritten}{frag}")
}

fn parse_query_pairs(url: &str, redact: bool) -> Vec<Value> {
    let Some(q_idx) = url.find('?') else {
        return vec![];
    };
    let rest = &url[q_idx + 1..];
    let query = rest.split('#').next().unwrap_or(rest);
    if query.is_empty() {
        return vec![];
    }
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (k, v) = match part.split_once('=') {
                Some((k, v)) => (k, v),
                None => (part, ""),
            };
            let out_v = if redact && is_sensitive_key(k) {
                REDACTED
            } else {
                v
            };
            json!({ "name": k, "value": out_v })
        })
        .collect()
}

pub fn redact_form_string(input: &str) -> String {
    input
        .split('&')
        .map(|part| match part.split_once('=') {
            Some((k, _)) if is_sensitive_key(k) => format!("{k}={REDACTED}"),
            Some((k, v)) => format!("{k}={v}"),
            None => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&")
}

pub fn redact_json_value(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, val) in map.iter_mut() {
                if is_sensitive_key(key) || is_sensitive_header(key) {
                    if val.is_string() {
                        *val = Value::String(REDACTED.to_string());
                    } else {
                        redact_json_value(val);
                    }
                } else {
                    redact_json_value(val);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                redact_json_value(item);
            }
        }
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                if let Ok(mut nested) = serde_json::from_str::<Value>(trimmed) {
                    redact_json_value(&mut nested);
                    if let Ok(rewritten) = serde_json::to_string(&nested) {
                        *s = rewritten;
                    }
                }
            } else if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                && trimmed.contains('?')
            {
                *s = redact_url_query(s);
            }
        }
        _ => {}
    }
}

fn is_textual_body(ct: &str, body: &[u8]) -> bool {
    let low = ct.to_ascii_lowercase();
    if [
        "json",
        "xml",
        "text/",
        "javascript",
        "ecmascript",
        "x-www-form-urlencoded",
        "graphql",
        "yaml",
        "csv",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        return true;
    }
    if low.starts_with("image/")
        || low.starts_with("audio/")
        || low.starts_with("video/")
        || low.starts_with("font/")
    {
        return false;
    }
    let slice = &body[..body.len().min(1024)];
    if slice.is_empty() {
        return true;
    }
    let ctrl = slice
        .iter()
        .filter(|&&b| b < 9 || (b > 13 && b < 32 && b != 27))
        .count();
    (ctrl as f64 / slice.len() as f64) < 0.08
}

fn body_to_har_text(body: &[u8], ct: &str, redact: bool) -> String {
    if body.is_empty() {
        return String::new();
    }
    if !is_textual_body(ct, body) {
        return format!("[binary {} bytes]", body.len());
    }
    let text = String::from_utf8_lossy(body).into_owned();
    if !redact {
        return text;
    }
    redact_body_text(&text, ct)
}

fn build_har_content(body: &[u8], ct: &str, redact: bool) -> Value {
    if body.is_empty() {
        return json!({ "size": 0, "mimeType": ct });
    }
    if is_textual_body(ct, body) {
        let text = String::from_utf8_lossy(body).into_owned();
        let final_text = if redact {
            redact_body_text(&text, ct)
        } else {
            text
        };
        json!({
            "size": body.len(),
            "mimeType": if ct.is_empty() { "text/plain" } else { ct },
            "text": final_text,
        })
    } else {
        json!({
            "size": body.len(),
            "mimeType": if ct.is_empty() { "application/octet-stream" } else { ct },
            "text": BASE64.encode(body),
            "encoding": "base64",
        })
    }
}

fn redact_body_text(text: &str, ct: &str) -> String {
    let low = ct.to_ascii_lowercase();
    let trimmed = text.trim();
    if low.contains("json") || trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(mut parsed) = serde_json::from_str::<Value>(trimmed) {
            redact_json_value(&mut parsed);
            return serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| text.to_string());
        }
    }
    if low.contains("x-www-form-urlencoded") {
        return redact_form_string(text);
    }
    text.to_string()
}

fn format_rfc3339_ms(ts_ms: u64) -> String {
    let secs = (ts_ms / 1000) as i64;
    let nanos = ((ts_ms % 1000) * 1_000_000) as i32;
    OffsetDateTime::from_unix_timestamp(secs)
        .ok()
        .and_then(|dt| dt.checked_add(time::Duration::nanoseconds(nanos as i64)))
        .and_then(|dt| dt.format(&Rfc3339).ok())
        .unwrap_or_else(|| "1970-01-01T00:00:00.000Z".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record() -> FlowRecord {
        FlowRecord {
            id: 7,
            ts_ms: 1_700_000_000_123,
            source: "proxy".into(),
            client: "127.0.0.1:45678".into(),
            server_ip: "93.184.216.34".into(),
            scheme: "https".into(),
            method: "POST".into(),
            host: "api.example.com".into(),
            port: 443,
            path: "/login?token=secret123&lang=zh".into(),
            url: "https://api.example.com/login?token=secret123&lang=zh".into(),
            http_version: "HTTP/1.1".into(),
            req_headers: vec![
                HeaderPair {
                    name: "Authorization".into(),
                    value: "Bearer topsecret".into(),
                },
                HeaderPair {
                    name: "X-Custom".into(),
                    value: "keepme".into(),
                },
            ],
            req_body: br#"{"user":"alice","password":"pw1","nested":{"api_key":"k123"}}"#.to_vec(),
            req_len: 61,
            req_trunc: false,
            req_content_type: "application/json".into(),
            status: 200,
            reason: "OK".into(),
            resp_headers: vec![HeaderPair {
                name: "Set-Cookie".into(),
                value: "sid=xyz".into(),
            }],
            resp_body: br#"{"access_token":"tok123","name":"alice"}"#.to_vec(),
            resp_len: 40,
            resp_trunc: false,
            resp_content_type: "application/json".into(),
            duration_ms: 88,
            error: String::new(),
            pending: false,
            search_blob: String::new(),
        }
    }

    #[test]
    fn raw_har_keeps_original_secrets() {
        let har = build_har_export(&[sample_record()], false);
        assert_eq!(har["log"]["_redacted"], false);
        let text = har.to_string();
        assert!(text.contains("Bearer topsecret"));
        assert!(text.contains("pw1"));
        assert!(text.contains("tok123"));
        assert!(text.contains("sid=xyz"));
    }

    #[test]
    fn redacted_har_masks_headers_query_and_json_fields() {
        let har = build_har_export(&[sample_record()], true);
        assert_eq!(har["log"]["_redacted"], true);
        let text = har.to_string();
        assert!(!text.contains("Bearer topsecret"));
        assert!(!text.contains("secret123"));
        assert!(!text.contains("pw1"));
        assert!(!text.contains("k123"));
        assert!(!text.contains("tok123"));
        assert!(!text.contains("sid=xyz"));
        assert!(text.contains("keepme"));
        assert!(text.contains("alice"));
        assert!(text.contains("lang=zh"));
        assert!(text.contains(REDACTED));
    }

    #[test]
    fn redacted_json_masks_echoed_headers_nested_json_strings_and_urls() {
        let mut val = json!({
            "headers": {
                "Authorization": "Bearer echoed-secret",
                "Cookie": "sid=echoed-cookie",
                "Accept": "*/*"
            },
            "data": r#"{"user":"alice","password":"nested-pw","token":"nested-tok"}"#,
            "url": "https://example.com/api?api_key=url-key&page=1"
        });
        redact_json_value(&mut val);
        let text = val.to_string();
        assert!(!text.contains("echoed-secret"));
        assert!(!text.contains("echoed-cookie"));
        assert!(!text.contains("nested-pw"));
        assert!(!text.contains("nested-tok"));
        assert!(!text.contains("url-key"));
        assert!(text.contains("*/*"));
        assert!(text.contains("alice"));
        assert!(text.contains("page=1"));
    }
}
