//! 纯 Rust 透明重定向桥（参考 ApkCaptureStudio `bridge.py`）。
//!
//! 将设备上 iptables REDIRECT 过来的原始 80/443 TCP 流，按 TLS SNI 或 HTTP Host
//! 转换为普通 HTTP 代理请求（`CONNECT sni:443` 或绝对 URL 请求行）转发给本机 hudsucker。

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

const HTTP_METHODS: &[&[u8]] = &[
    b"GET ",
    b"POST ",
    b"PUT ",
    b"DELETE ",
    b"HEAD ",
    b"OPTIONS ",
    b"PATCH ",
];

/// 从 TLS ClientHello 字节流提取 SNI 域名。
pub fn parse_sni(data: &[u8]) -> Option<String> {
    if data.len() < 6 || data[0] != 0x16 || data[5] != 0x01 {
        return None;
    }
    let mut pos = 5 + 4 + 2 + 32; // Record(5) + Handshake(4) + Version(2) + Random(32)
    if data.len() <= pos {
        return None;
    }
    let sid_len = data[pos] as usize;
    pos += 1 + sid_len;
    if pos + 2 > data.len() {
        return None;
    }
    let cs_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
    pos += 2 + cs_len;
    if pos + 1 > data.len() {
        return None;
    }
    let comp_len = data[pos] as usize;
    pos += 1 + comp_len;
    if pos + 2 > data.len() {
        return None;
    }
    let ext_total = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
    pos += 2;
    let end = (pos + ext_total).min(data.len());
    while pos + 4 <= end {
        let etype = u16::from_be_bytes([data[pos], data[pos + 1]]);
        let elen = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        if etype == 0 {
            let mut p = pos + 2; // 跳过 server_name_list 长度
            let limit = (pos + elen).min(data.len());
            while p + 3 <= limit {
                let ntype = data[p];
                let nlen = u16::from_be_bytes([data[p + 1], data[p + 2]]) as usize;
                p += 3;
                if ntype == 0 && p + nlen <= limit {
                    let name = String::from_utf8_lossy(&data[p..p + nlen])
                        .trim()
                        .trim_end_matches('.')
                        .to_ascii_lowercase();
                    return (!name.is_empty() && !name.contains(' ')).then_some(name);
                }
                p += nlen;
            }
            return None;
        }
        pos += elen;
    }
    None
}

/// 将明文 HTTP 请求头改写为绝对 URL 形式，供代理核心直接转发。
pub fn rewrite_http_request_head(buf: &[u8]) -> Option<(String, Vec<u8>)> {
    let sep = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = &buf[..sep];
    let rest = &buf[sep + 4..];
    let head_str = std::str::from_utf8(head).ok()?;
    let mut lines = head_str.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split(' ');
    let method = parts.next()?;
    let target = parts.next()?;
    let version = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let rest_lines: Vec<&str> = lines.collect();
    let host = rest_lines.iter().find_map(|ln| {
        let (k, v) = ln.split_once(':')?;
        k.trim().eq_ignore_ascii_case("host").then(|| v.trim())
    })?;
    if host.is_empty() {
        return None;
    }
    let rewritten_target = if target.contains("://") {
        target.to_string()
    } else if target.starts_with('/') {
        format!("http://{host}{target}")
    } else {
        format!("http://{host}/{target}")
    };
    let mut out = String::with_capacity(buf.len() + host.len() + 16);
    out.push_str(method);
    out.push(' ');
    out.push_str(&rewritten_target);
    out.push(' ');
    out.push_str(version);
    for ln in rest_lines {
        out.push_str("\r\n");
        out.push_str(ln);
    }
    out.push_str("\r\n\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(rest);
    Some((host.to_string(), bytes))
}

/// 启动透明重定向桥任务。`bridge_ports` 记录桥发起到代理的本地源端口，便于准确标记 `redir`。
pub async fn run_bridge(
    listener: TcpListener,
    proxy_port: u16,
    bridge_ports: Arc<Mutex<HashSet<u16>>>,
    mut shutdown: watch::Receiver<bool>,
) {
    let proxy_addr = SocketAddr::from(([127, 0, 0, 1], proxy_port));
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                let Ok((client, _)) = accepted else { break };
                let ports = Arc::clone(&bridge_ports);
                tokio::spawn(async move {
                    let _ = handle_connection(client, proxy_addr, ports).await;
                });
            }
        }
    }
}

async fn handle_connection(
    mut client: TcpStream,
    proxy_addr: SocketAddr,
    bridge_ports: Arc<Mutex<HashSet<u16>>>,
) -> Result<(), std::io::Error> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 4096];
    let mut mode = "";

    let read_result = tokio::time::timeout(Duration::from_secs(6), async {
        while buf.len() < 16384 {
            let n = client.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if mode.is_empty() {
                if buf.first() == Some(&0x16) && buf.len() >= 6 {
                    mode = "tls";
                } else if HTTP_METHODS.iter().any(|m| buf.starts_with(m)) {
                    mode = "http";
                } else if buf.len() >= 8 {
                    return Ok::<Option<(&str, String, Vec<u8>)>, std::io::Error>(None);
                }
            }
            if mode == "tls" {
                if let Some(sni) = parse_sni(&buf) {
                    return Ok(Some(("tls", sni, buf)));
                }
                if buf.len() >= 5 {
                    let rec_len = u16::from_be_bytes([buf[3], buf[4]]) as usize;
                    if buf.len() >= 5 + rec_len {
                        break;
                    }
                }
            } else if mode == "http" && buf.windows(4).any(|w| w == b"\r\n\r\n") {
                return Ok(Some(("http", String::new(), buf)));
            }
        }
        Ok(None)
    })
    .await;

    let Ok(Ok(Some((kind, sni, payload)))) = read_result else {
        return Ok(());
    };

    let mut upstream = TcpStream::connect(proxy_addr).await?;
    let local_port = upstream.local_addr().ok().map(|a| a.port());
    if let Some(port) = local_port {
        if let Ok(mut set) = bridge_ports.lock() {
            set.insert(port);
        }
    }

    let result = if kind == "tls" {
        relay_tls(&mut client, &mut upstream, &sni, &payload).await
    } else {
        relay_http(&mut client, &mut upstream, &payload).await
    };

    if let Some(port) = local_port {
        if let Ok(mut set) = bridge_ports.lock() {
            set.remove(&port);
        }
    }
    result
}

async fn relay_tls(
    client: &mut TcpStream,
    upstream: &mut TcpStream,
    sni: &str,
    client_hello: &[u8],
) -> Result<(), std::io::Error> {
    let target = format!("{sni}:443");
    let connect_req = format!(
        "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: keep-alive\r\n\r\n"
    );
    upstream.write_all(connect_req.as_bytes()).await?;

    let mut resp = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while resp.len() < 4096 {
        let n = upstream.read(&mut byte).await?;
        if n == 0 {
            return Ok(());
        }
        resp.push(byte[0]);
        if resp.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let head = resp.split(|&b| b == b'\n').next().unwrap_or(&resp);
    if !head.windows(4).any(|w| w == b" 200") {
        return Ok(());
    }
    upstream.write_all(client_hello).await?;
    let _ = tokio::io::copy_bidirectional(client, upstream).await;
    Ok(())
}

fn parse_http_head_meta(head: &[u8]) -> (usize, bool, bool) {
    let Ok(head_str) = std::str::from_utf8(head) else {
        return (0, false, false);
    };
    let mut content_length = 0usize;
    let mut is_chunked = false;
    let mut is_upgrade = false;
    for line in head_str.lines().skip(1) {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("content-length") {
            if let Ok(len) = val.parse::<usize>() {
                content_length = len;
            }
        } else if key.eq_ignore_ascii_case("transfer-encoding")
            && val.to_ascii_lowercase().contains("chunked")
        {
            is_chunked = true;
        } else if key.eq_ignore_ascii_case("upgrade") && !val.is_empty() {
            is_upgrade = true;
        }
    }
    (content_length, is_chunked, is_upgrade)
}

/// 若 `buf` 包含完整的 chunked 请求体，返回请求体结束后的偏移量（含末尾 CRLF）。
fn find_chunked_body_end(buf: &[u8]) -> Option<usize> {
    let mut pos = 0usize;
    loop {
        let rel = buf[pos..].windows(2).position(|w| w == b"\r\n")?;
        let line_bytes = &buf[pos..pos + rel];
        let line = std::str::from_utf8(line_bytes).ok()?;
        let size_hex = line.split(';').next()?.trim();
        let chunk_size = usize::from_str_radix(size_hex, 16).ok()?;
        pos += rel + 2;
        if chunk_size == 0 {
            if buf.len() >= pos + 2 && &buf[pos..pos + 2] == b"\r\n" {
                return Some(pos + 2);
            }
            let trailer_end = buf[pos..].windows(4).position(|w| w == b"\r\n\r\n")?;
            return Some(pos + trailer_end + 4);
        }
        let next = pos.checked_add(chunk_size)?.checked_add(2)?;
        if buf.len() < next {
            return None;
        }
        pos = next;
    }
}

async fn relay_http(
    client: &mut TcpStream,
    upstream: &mut TcpStream,
    payload: &[u8],
) -> Result<(), std::io::Error> {
    let (mut c_read, mut c_write) = client.split();
    let (mut u_read, mut u_write) = upstream.split();

    let s2c = async {
        let _ = tokio::io::copy(&mut u_read, &mut c_write).await;
        let _ = c_write.shutdown().await;
    };

    let c2s = async {
        let mut pending = payload.to_vec();
        let mut tmp = [0u8; 8192];
        loop {
            // 等待完整 HTTP 请求头
            let sep = loop {
                if let Some(pos) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(pos);
                }
                if pending.len() > 64 * 1024 {
                    break None;
                }
                let n = match c_read.read(&mut tmp).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => n,
                };
                pending.extend_from_slice(&tmp[..n]);
            };

            let Some(sep_idx) = sep else {
                let _ = u_write.write_all(&pending).await;
                let _ = tokio::io::copy(&mut c_read, &mut u_write).await;
                break;
            };

            let head_end = sep_idx + 4;
            let head_slice = &pending[..head_end];
            let (content_length, is_chunked, is_upgrade) =
                parse_http_head_meta(&pending[..sep_idx]);

            let Some((_, rewritten_head)) = rewrite_http_request_head(head_slice) else {
                let _ = u_write.write_all(&pending).await;
                let _ = tokio::io::copy(&mut c_read, &mut u_write).await;
                break;
            };

            if u_write.write_all(&rewritten_head).await.is_err() {
                break;
            }
            pending.drain(..head_end);

            if is_upgrade {
                if !pending.is_empty() && u_write.write_all(&pending).await.is_err() {
                    break;
                }
                let _ = tokio::io::copy(&mut c_read, &mut u_write).await;
                break;
            }

            if is_chunked {
                let done = loop {
                    if let Some(end_idx) = find_chunked_body_end(&pending) {
                        if u_write.write_all(&pending[..end_idx]).await.is_err() {
                            return;
                        }
                        pending.drain(..end_idx);
                        break true;
                    }
                    let n = match c_read.read(&mut tmp).await {
                        Ok(0) | Err(_) => break false,
                        Ok(n) => n,
                    };
                    pending.extend_from_slice(&tmp[..n]);
                };
                if !done {
                    if !pending.is_empty() {
                        let _ = u_write.write_all(&pending).await;
                    }
                    break;
                }
            } else if content_length > 0 {
                let mut remaining = content_length;
                if !pending.is_empty() {
                    let take = remaining.min(pending.len());
                    if u_write.write_all(&pending[..take]).await.is_err() {
                        return;
                    }
                    pending.drain(..take);
                    remaining -= take;
                }
                while remaining > 0 {
                    let to_read = remaining.min(tmp.len());
                    let n = match c_read.read(&mut tmp[..to_read]).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    if u_write.write_all(&tmp[..n]).await.is_err() {
                        return;
                    }
                    remaining -= n;
                }
            }
        }
        let _ = u_write.shutdown().await;
    };

    tokio::join!(c2s, s2c);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_fake_client_hello(sni: &str) -> Vec<u8> {
        let name = sni.as_bytes();
        let mut sni_ext = Vec::new();
        let list_len = (1 + 2 + name.len()) as u16;
        sni_ext.extend_from_slice(&0u16.to_be_bytes()); // type: server_name
        sni_ext.extend_from_slice(&(2 + list_len).to_be_bytes());
        sni_ext.extend_from_slice(&list_len.to_be_bytes());
        sni_ext.push(0); // host_name
        sni_ext.extend_from_slice(&(name.len() as u16).to_be_bytes());
        sni_ext.extend_from_slice(name);

        let mut body = Vec::new();
        body.extend_from_slice(&[0x03, 0x03]); // TLS 1.2
        body.extend_from_slice(&[0u8; 32]); // random
        body.push(0); // session_id len
        body.extend_from_slice(&2u16.to_be_bytes()); // cipher suites len
        body.extend_from_slice(&[0x13, 0x01]);
        body.push(1); // compression len
        body.push(0);
        body.extend_from_slice(&(sni_ext.len() as u16).to_be_bytes());
        body.extend_from_slice(&sni_ext);

        let mut hs = vec![0x01]; // ClientHello
        let hs_len = body.len() as u32;
        hs.push(((hs_len >> 16) & 0xff) as u8);
        hs.push(((hs_len >> 8) & 0xff) as u8);
        hs.push((hs_len & 0xff) as u8);
        hs.extend_from_slice(&body);

        let mut rec = vec![0x16, 0x03, 0x01];
        rec.extend_from_slice(&(hs.len() as u16).to_be_bytes());
        rec.extend_from_slice(&hs);
        rec
    }

    #[test]
    fn parses_sni_from_client_hello() {
        let hello = build_fake_client_hello("api.Example.COM");
        assert_eq!(parse_sni(&hello).as_deref(), Some("api.example.com"));
        assert!(parse_sni(b"GET / HTTP/1.1\r\n\r\n").is_none());
    }

    #[test]
    fn rewrites_plain_http_request_to_absolute_uri() {
        let raw =
            b"POST /v1/login?a=1 HTTP/1.1\r\nHost: api.example.com\r\nContent-Length: 2\r\n\r\n{}";
        let (host, out) = rewrite_http_request_head(raw).unwrap();
        assert_eq!(host, "api.example.com");
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("POST http://api.example.com/v1/login?a=1 HTTP/1.1\r\n"));
        assert!(text.ends_with("\r\n\r\n{}"));
    }

    #[test]
    fn parses_http_meta_and_chunked_body_end() {
        let head = b"POST /upload HTTP/1.1\r\nHost: a.com\r\nContent-Length: 42\r\n";
        assert_eq!(parse_http_head_meta(head), (42, false, false));

        let ws_head = b"GET /ws HTTP/1.1\r\nHost: a.com\r\nUpgrade: websocket\r\n";
        assert_eq!(parse_http_head_meta(ws_head), (0, false, true));

        let chunked_head = b"POST /c HTTP/1.1\r\nTransfer-Encoding: chunked\r\n";
        assert_eq!(parse_http_head_meta(chunked_head), (0, true, false));

        let chunked = b"5\r\nhello\r\n0\r\n\r\nGET /next HTTP/1.1\r\n";
        assert_eq!(find_chunked_body_end(chunked), Some(15));
        assert_eq!(find_chunked_body_end(b"5\r\nhel"), None);
    }
}
