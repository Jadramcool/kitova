//! 基于 hudsucker 的纯 Rust HTTP/HTTPS MITM 代理核心。

use crate::capture::ca::{build_issuer, LoadedCa};
use crate::capture::device_net::now_ms;
use crate::capture::store::{header_value, truncate_body, FlowRecord, FlowStore, HeaderPair};
use http_body_util::BodyExt;
use hudsucker::{
    certificate_authority::RcgenAuthority,
    decode_request, decode_response,
    hyper::{header::HeaderMap, Request, Response, Uri},
    rustls::crypto::ring,
    Body, HttpContext, HttpHandler, Proxy, RequestOrResponse,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::net::TcpListener;
use tokio::sync::watch;

#[derive(Clone)]
pub struct CaptureHandler {
    store: Arc<FlowStore>,
    bridge_ports: Arc<Mutex<HashSet<u16>>>,
    current_id: Option<u64>,
    started_at: Option<Instant>,
}

impl CaptureHandler {
    pub fn new(store: Arc<FlowStore>, bridge_ports: Arc<Mutex<HashSet<u16>>>) -> Self {
        Self {
            store,
            bridge_ports,
            current_id: None,
            started_at: None,
        }
    }

    fn source_for(&self, ctx: &HttpContext) -> String {
        let port = ctx.client_addr.port();
        let is_redir = self
            .bridge_ports
            .lock()
            .map(|set| set.contains(&port))
            .unwrap_or(false);
        if is_redir {
            "redir".to_string()
        } else {
            "proxy".to_string()
        }
    }
}

fn headers_to_pairs(headers: &HeaderMap) -> Vec<HeaderPair> {
    headers
        .iter()
        .map(|(k, v)| HeaderPair {
            name: k.to_string(),
            value: String::from_utf8_lossy(v.as_bytes()).into_owned(),
        })
        .collect()
}

fn split_uri(uri: &Uri, headers: &[HeaderPair]) -> (String, String, u16, String, String) {
    let scheme = uri
        .scheme_str()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "http".to_string());
    let host_header = header_value(headers, "host");
    let (host, port) = if let Some(h) = uri.host() {
        let p = uri
            .port_u16()
            .unwrap_or(if scheme == "https" { 443 } else { 80 });
        (h.to_string(), p)
    } else if let Some((h, p_str)) = host_header.rsplit_once(':') {
        let p = p_str
            .parse::<u16>()
            .unwrap_or(if scheme == "https" { 443 } else { 80 });
        (h.to_string(), p)
    } else {
        (host_header, if scheme == "https" { 443 } else { 80 })
    };
    let path = uri
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let default_port = (scheme == "https" && port == 443) || (scheme == "http" && port == 80);
    let url = if default_port {
        format!("{scheme}://{host}{path}")
    } else {
        format!("{scheme}://{host}:{port}{path}")
    };
    (scheme, host, port, path, url)
}

async fn decode_captured_request_body(headers: &HeaderMap, raw: &[u8]) -> Vec<u8> {
    if raw.is_empty() || !headers.contains_key("content-encoding") {
        return raw.to_vec();
    }
    let mut req = Request::builder()
        .body(Body::from(raw.to_vec()))
        .expect("build decode request");
    *req.headers_mut() = headers.clone();
    if let Ok(decoded) = decode_request(req) {
        if let Ok(collected) = decoded.into_body().collect().await {
            return collected.to_bytes().to_vec();
        }
    }
    raw.to_vec()
}

async fn decode_captured_response_body(headers: &HeaderMap, raw: &[u8]) -> Vec<u8> {
    if raw.is_empty() || !headers.contains_key("content-encoding") {
        return raw.to_vec();
    }
    let mut resp = Response::builder()
        .body(Body::from(raw.to_vec()))
        .expect("build decode response");
    *resp.headers_mut() = headers.clone();
    if let Ok(decoded) = decode_response(resp) {
        if let Ok(collected) = decoded.into_body().collect().await {
            return collected.to_bytes().to_vec();
        }
    }
    raw.to_vec()
}

impl HttpHandler for CaptureHandler {
    async fn handle_request(&mut self, ctx: &HttpContext, req: Request<Body>) -> RequestOrResponse {
        // 跳过 HTTPS 隧道握手请求，仅记录解密后的真实 HTTP/HTTPS 业务请求
        if req.method() == hudsucker::hyper::Method::CONNECT {
            self.current_id = None;
            self.started_at = None;
            return req.into();
        }
        let (parts, body) = req.into_parts();
        let req_bytes = match body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(_) => {
                return Request::from_parts(parts, Body::empty()).into();
            }
        };

        let req_headers = headers_to_pairs(&parts.headers);
        let req_content_type = header_value(&req_headers, "content-type");
        let (scheme, host, port, path, url) = split_uri(&parts.uri, &req_headers);
        let decoded_body = decode_captured_request_body(&parts.headers, &req_bytes).await;
        let (stored_body, req_len, req_trunc) = truncate_body(&decoded_body);
        let source = self.source_for(ctx);

        let record = FlowRecord {
            id: 0,
            ts_ms: now_ms(),
            source,
            client: ctx.client_addr.to_string(),
            server_ip: String::new(),
            scheme,
            method: parts.method.to_string(),
            host,
            port,
            path,
            url,
            http_version: format!("{:?}", parts.version),
            req_headers,
            req_body: stored_body,
            req_len,
            req_trunc,
            req_content_type,
            status: 0,
            reason: String::new(),
            resp_headers: Vec::new(),
            resp_body: Vec::new(),
            resp_len: 0,
            resp_trunc: false,
            resp_content_type: String::new(),
            duration_ms: 0,
            error: String::new(),
            pending: true,
            search_blob: String::new(),
        };

        let id = self.store.insert_request(record);
        self.current_id = Some(id);
        self.started_at = Some(Instant::now());

        // 原始字节原样转发到上游，不改动线缆内容
        Request::from_parts(parts, Body::from(req_bytes)).into()
    }

    async fn handle_response(&mut self, _ctx: &HttpContext, res: Response<Body>) -> Response<Body> {
        let (parts, body) = res.into_parts();
        let resp_bytes = match body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(_) => {
                if let Some(id) = self.current_id {
                    let dur = self
                        .started_at
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    self.store.mark_error(id, "读取响应体失败".to_string(), dur);
                }
                return Response::from_parts(parts, Body::empty());
            }
        };

        if let Some(id) = self.current_id {
            let dur = self
                .started_at
                .map(|t| t.elapsed().as_millis() as u64)
                .unwrap_or(0);
            let resp_headers = headers_to_pairs(&parts.headers);
            let decoded_body = decode_captured_response_body(&parts.headers, &resp_bytes).await;
            let status = parts.status.as_u16();
            let reason = parts
                .status
                .canonical_reason()
                .unwrap_or_default()
                .to_string();
            self.store.finish_response(
                id,
                status,
                reason,
                resp_headers,
                &decoded_body,
                String::new(),
                dur,
            );
        }

        // 原始字节原样回传给设备
        Response::from_parts(parts, Body::from(resp_bytes))
    }

    async fn handle_error(
        &mut self,
        _ctx: &HttpContext,
        err: hudsucker::hyper_util::client::legacy::Error,
    ) -> Response<Body> {
        if let Some(id) = self.current_id {
            let dur = self
                .started_at
                .map(|t| t.elapsed().as_millis() as u64)
                .unwrap_or(0);
            self.store.mark_error(id, err.to_string(), dur);
        }
        Response::builder()
            .status(502)
            .body(Body::from(format!("Kitova Proxy Error: {err}")))
            .expect("build 502 response")
    }
}

#[allow(deprecated)]
pub async fn run_proxy(
    listener: TcpListener,
    ca: LoadedCa,
    store: Arc<FlowStore>,
    bridge_ports: Arc<Mutex<HashSet<u16>>>,
    mut shutdown: watch::Receiver<bool>,
) -> Result<(), String> {
    let issuer = build_issuer(&ca)?;
    let authority = RcgenAuthority::new(issuer, 1_000, ring::default_provider());
    let handler = CaptureHandler::new(store, bridge_ports);

    let proxy = Proxy::builder()
        .with_listener(listener)
        .with_ca(authority)
        .with_rustls_connector(ring::default_provider())
        .with_http_handler(handler)
        .with_graceful_shutdown(async move {
            let _ = shutdown.changed().await;
        })
        .build()
        .map_err(|e| format!("构造 hudsucker 代理失败：{e}"))?;

    proxy
        .start()
        .await
        .map_err(|e| format!("运行 hudsucker 代理失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_uri_strips_default_ports_and_keeps_custom_ports() {
        let headers = vec![];
        let uri_https: Uri = "https://httpbin.org:443/post?a=1".parse().unwrap();
        let (_, _, port, _, url) = split_uri(&uri_https, &headers);
        assert_eq!(port, 443);
        assert_eq!(url, "https://httpbin.org/post?a=1");

        let uri_http: Uri = "http://example.com:80/hello".parse().unwrap();
        let (_, _, port, _, url) = split_uri(&uri_http, &headers);
        assert_eq!(port, 80);
        assert_eq!(url, "http://example.com/hello");

        let uri_custom: Uri = "https://api.example.com:8443/v1".parse().unwrap();
        let (_, _, port, _, url) = split_uri(&uri_custom, &headers);
        assert_eq!(port, 8443);
        assert_eq!(url, "https://api.example.com:8443/v1");
    }
}
