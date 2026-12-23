//! 线程安全的抓包记录仓库（FIFO 5000 条、单方向 2 MB 截断、增量游标）。

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

pub const MAX_RECORDS: usize = 5000;
pub const MAX_BODY_STORE: usize = 2 * 1024 * 1024;
pub const TRUNC_KEEP: usize = 256 * 1024;
const MAX_EVENTS: usize = 10_000;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeaderPair {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug)]
pub struct FlowRecord {
    pub id: u64,
    pub ts_ms: u64,
    pub source: String, // "proxy" | "redir"
    pub client: String,
    pub server_ip: String,
    pub scheme: String,
    pub method: String,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub url: String,
    pub http_version: String,
    pub req_headers: Vec<HeaderPair>,
    pub req_body: Vec<u8>,
    pub req_len: usize,
    pub req_trunc: bool,
    pub req_content_type: String,
    pub status: u16,
    pub reason: String,
    pub resp_headers: Vec<HeaderPair>,
    pub resp_body: Vec<u8>,
    pub resp_len: usize,
    pub resp_trunc: bool,
    pub resp_content_type: String,
    pub duration_ms: u64,
    pub error: String,
    pub pending: bool,
    pub search_blob: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowSummary {
    pub id: u64,
    pub ts_ms: u64,
    pub source: String,
    pub client: String,
    pub server_ip: String,
    pub scheme: String,
    pub method: String,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub url: String,
    pub http_version: String,
    pub req_len: usize,
    pub req_content_type: String,
    pub status: u16,
    pub reason: String,
    pub resp_len: usize,
    pub resp_content_type: String,
    pub duration_ms: u64,
    pub error: String,
    pub pending: bool,
    /// 小写文本索引（URL + 请求/响应文本预览），供前端正文搜索。
    pub search_preview: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowDetailResponse {
    pub flow: FlowSummary,
    pub req_headers: Vec<HeaderPair>,
    pub resp_headers: Vec<HeaderPair>,
    pub req_body_base64: String,
    pub resp_body_base64: String,
    pub req_truncated: bool,
    pub resp_truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureEvent {
    pub seq: u64,
    pub kind: String, // "upsert" | "remove"
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<FlowSummary>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturePollResponse {
    pub seq: u64,
    pub total: usize,
    pub reset: bool,
    pub events: Vec<CaptureEvent>,
}

impl FlowRecord {
    pub fn to_summary(&self) -> FlowSummary {
        FlowSummary {
            id: self.id,
            ts_ms: self.ts_ms,
            source: self.source.clone(),
            client: self.client.clone(),
            server_ip: self.server_ip.clone(),
            scheme: self.scheme.clone(),
            method: self.method.clone(),
            host: self.host.clone(),
            port: self.port,
            path: self.path.clone(),
            url: self.url.clone(),
            http_version: self.http_version.clone(),
            req_len: self.req_len,
            req_content_type: self.req_content_type.clone(),
            status: self.status,
            reason: self.reason.clone(),
            resp_len: self.resp_len,
            resp_content_type: self.resp_content_type.clone(),
            duration_ms: self.duration_ms,
            error: self.error.clone(),
            pending: self.pending,
            search_preview: self.search_blob.clone(),
        }
    }

    pub fn to_detail(&self) -> FlowDetailResponse {
        FlowDetailResponse {
            flow: self.to_summary(),
            req_headers: self.req_headers.clone(),
            resp_headers: self.resp_headers.clone(),
            req_body_base64: BASE64.encode(&self.req_body),
            resp_body_base64: BASE64.encode(&self.resp_body),
            req_truncated: self.req_trunc,
            resp_truncated: self.resp_trunc,
        }
    }

    pub fn rebuild_search_blob(&mut self) {
        let mut blob = String::new();
        let req_preview = extract_search_text(&self.req_body, &self.req_content_type, 2048);
        let resp_preview = extract_search_text(&self.resp_body, &self.resp_content_type, 4096);
        if !req_preview.is_empty() {
            blob.push_str(&req_preview);
        }
        if !resp_preview.is_empty() {
            if !blob.is_empty() {
                blob.push('\n');
            }
            blob.push_str(&resp_preview);
        }
        self.search_blob = blob.to_lowercase();
    }
}

pub fn truncate_body(raw: &[u8]) -> (Vec<u8>, usize, bool) {
    let total = raw.len();
    if total <= MAX_BODY_STORE {
        (raw.to_vec(), total, false)
    } else {
        (raw[..TRUNC_KEEP].to_vec(), total, true)
    }
}

pub fn header_value(headers: &[HeaderPair], name: &str) -> String {
    headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
        .unwrap_or_default()
}

fn looks_textual(content_type: &str, sample: &[u8]) -> bool {
    let ct = content_type.to_ascii_lowercase();
    if [
        "json",
        "xml",
        "text/",
        "x-www-form-urlencoded",
        "javascript",
        "ecmascript",
        "graphql",
        "yaml",
        "csv",
    ]
    .iter()
    .any(|hint| ct.contains(hint))
    {
        return true;
    }
    if ct.starts_with("image/")
        || ct.starts_with("audio/")
        || ct.starts_with("video/")
        || ct.starts_with("font/")
    {
        return false;
    }
    if sample.is_empty() {
        return false;
    }
    let slice = &sample[..sample.len().min(512)];
    let ctrl = slice
        .iter()
        .filter(|&&b| b < 9 || (b > 13 && b < 32 && b != 27))
        .count();
    (ctrl as f64 / slice.len() as f64) < 0.08
}

fn extract_search_text(body: &[u8], content_type: &str, max_chars: usize) -> String {
    if body.is_empty() || !looks_textual(content_type, body) {
        return String::new();
    }
    let slice = &body[..body.len().min(max_chars.saturating_mul(4))];
    String::from_utf8_lossy(slice)
        .chars()
        .take(max_chars)
        .collect()
}

struct StoreInner {
    records: BTreeMap<u64, FlowRecord>,
    events: VecDeque<CaptureEvent>,
    next_id: u64,
    next_seq: u64,
    max_records: usize,
}

pub struct FlowStore {
    inner: Mutex<StoreInner>,
}

impl FlowStore {
    pub fn new(max_records: usize) -> Self {
        Self {
            inner: Mutex::new(StoreInner {
                records: BTreeMap::new(),
                events: VecDeque::new(),
                next_id: 1,
                next_seq: 1,
                max_records: max_records.max(100),
            }),
        }
    }

    pub fn insert_request(&self, mut rec: FlowRecord) -> u64 {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = guard.next_id;
        guard.next_id += 1;
        rec.id = id;
        rec.pending = true;
        rec.rebuild_search_blob();
        let summary = rec.to_summary();
        guard.records.insert(id, rec);
        Self::push_event(&mut guard, "upsert", id, Some(summary));
        Self::evict(&mut guard);
        id
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish_response(
        &self,
        id: u64,
        status: u16,
        reason: String,
        resp_headers: Vec<HeaderPair>,
        resp_body_raw: &[u8],
        server_ip: String,
        duration_ms: u64,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rec) = guard.records.get_mut(&id) else {
            return;
        };
        let (body, len, trunc) = truncate_body(resp_body_raw);
        let ct = header_value(&resp_headers, "content-type");
        rec.status = status;
        rec.reason = reason;
        rec.resp_headers = resp_headers;
        rec.resp_body = body;
        rec.resp_len = len;
        rec.resp_trunc = trunc;
        rec.resp_content_type = ct;
        if !server_ip.is_empty() {
            rec.server_ip = server_ip;
        }
        rec.duration_ms = duration_ms;
        rec.pending = false;
        rec.rebuild_search_blob();
        let summary = rec.to_summary();
        Self::push_event(&mut guard, "upsert", id, Some(summary));
    }

    pub fn mark_error(&self, id: u64, error: String, duration_ms: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rec) = guard.records.get_mut(&id) else {
            return;
        };
        rec.error = error;
        rec.reason = if rec.reason.is_empty() {
            "ERROR".to_string()
        } else {
            rec.reason.clone()
        };
        rec.duration_ms = duration_ms;
        rec.pending = false;
        let summary = rec.to_summary();
        Self::push_event(&mut guard, "upsert", id, Some(summary));
    }

    pub fn poll(&self, since_seq: Option<u64>, limit: usize) -> CapturePollResponse {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let current_seq = guard.next_seq.saturating_sub(1);
        let limit = limit.clamp(1, 2000);
        let total = guard.records.len();

        let Some(since) = since_seq else {
            // 首次全量同步（从新到旧或正序返回现有全部）
            let events = guard
                .records
                .values()
                .rev()
                .take(limit)
                .map(|r| CaptureEvent {
                    seq: current_seq,
                    kind: "upsert".to_string(),
                    id: r.id,
                    flow: Some(r.to_summary()),
                })
                .collect();
            return CapturePollResponse {
                seq: current_seq,
                total,
                reset: true,
                events,
            };
        };

        // 如果游标已落后于保留的事件窗口，回退为全量快照避免前端漏记录
        if let Some(oldest) = guard.events.front() {
            if since + 1 < oldest.seq {
                let events = guard
                    .records
                    .values()
                    .rev()
                    .take(limit)
                    .map(|r| CaptureEvent {
                        seq: current_seq,
                        kind: "upsert".to_string(),
                        id: r.id,
                        flow: Some(r.to_summary()),
                    })
                    .collect();
                return CapturePollResponse {
                    seq: current_seq,
                    total,
                    reset: true,
                    events,
                };
            }
        }

        let events = guard
            .events
            .iter()
            .filter(|ev| ev.seq > since)
            .take(limit)
            .cloned()
            .collect::<Vec<_>>();
        let next_cursor = events.last().map(|ev| ev.seq).unwrap_or(current_seq);
        CapturePollResponse {
            seq: next_cursor,
            total,
            reset: false,
            events,
        }
    }

    pub fn detail(&self, id: u64) -> Option<FlowDetailResponse> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.records.get(&id).map(FlowRecord::to_detail)
    }

    pub fn snapshot_records(&self, ids: Option<&[u64]>) -> Vec<FlowRecord> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match ids {
            Some(wanted) => wanted
                .iter()
                .filter_map(|id| guard.records.get(id).cloned())
                .collect(),
            None => guard.records.values().cloned().collect(),
        }
    }

    pub fn count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .records
            .len()
    }

    pub fn clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.records.clear();
        guard.events.clear();
        guard.next_seq = 1;
    }

    fn push_event(guard: &mut StoreInner, kind: &str, id: u64, flow: Option<FlowSummary>) {
        let seq = guard.next_seq;
        guard.next_seq += 1;
        guard.events.push_back(CaptureEvent {
            seq,
            kind: kind.to_string(),
            id,
            flow,
        });
        while guard.events.len() > MAX_EVENTS {
            guard.events.pop_front();
        }
    }

    fn evict(guard: &mut StoreInner) {
        while guard.records.len() > guard.max_records {
            if let Some((oldest_id, _)) = guard.records.pop_first() {
                Self::push_event(guard, "remove", oldest_id, None);
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_req(url: &str, body: &[u8]) -> FlowRecord {
        let (req_body, req_len, req_trunc) = truncate_body(body);
        FlowRecord {
            id: 0,
            ts_ms: 1000,
            source: "proxy".into(),
            client: "127.0.0.1:50000".into(),
            server_ip: String::new(),
            scheme: "https".into(),
            method: "POST".into(),
            host: "api.example.com".into(),
            port: 443,
            path: "/login".into(),
            url: url.into(),
            http_version: "HTTP/1.1".into(),
            req_headers: vec![HeaderPair {
                name: "Content-Type".into(),
                value: "application/json".into(),
            }],
            req_body,
            req_len,
            req_trunc,
            req_content_type: "application/json".into(),
            status: 0,
            reason: String::new(),
            resp_headers: vec![],
            resp_body: vec![],
            resp_len: 0,
            resp_trunc: false,
            resp_content_type: String::new(),
            duration_ms: 0,
            error: String::new(),
            pending: true,
            search_blob: String::new(),
        }
    }

    #[test]
    fn truncates_oversized_body_to_keep_size() {
        let big = vec![b'a'; MAX_BODY_STORE + 1024];
        let (stored, total, trunc) = truncate_body(&big);
        assert!(trunc);
        assert_eq!(total, MAX_BODY_STORE + 1024);
        assert_eq!(stored.len(), TRUNC_KEEP);
    }

    #[test]
    fn evicts_oldest_when_exceeding_max_records() {
        let store = FlowStore::new(100);
        for i in 0..105 {
            store.insert_request(sample_req(&format!("https://api.example.com/{i}"), b"{}"));
        }
        assert_eq!(store.count(), 100);
        assert!(store.detail(1).is_none());
        assert!(store.detail(105).is_some());
    }

    #[test]
    fn polls_incrementally_and_updates_response() {
        let store = FlowStore::new(100);
        let id = store.insert_request(sample_req(
            "https://api.example.com/login",
            b"{\"u\":\"a\"}",
        ));
        let first = store.poll(None, 50);
        assert!(first.reset);
        assert_eq!(first.events.len(), 1);
        store.finish_response(
            id,
            200,
            "OK".into(),
            vec![HeaderPair {
                name: "Content-Type".into(),
                value: "application/json".into(),
            }],
            br#"{"ok":true}"#,
            "1.2.3.4".into(),
            42,
        );
        let next = store.poll(Some(first.seq), 50);
        assert!(!next.reset);
        assert_eq!(next.events.len(), 1);
        let flow = next.events[0].flow.as_ref().unwrap();
        assert_eq!(flow.status, 200);
        assert!(!flow.pending);
        assert!(flow.search_preview.contains("ok"));
    }
}
