//! Kitova 系统信息 sidecar：JSON-RPC 2.0 over stdio（行分隔）。
//! 支持方法：ping / info / echo。

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    eprintln!("[sysinfo-sidecar] 已启动，等待 JSON-RPC 请求…");
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };

        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();

        let payload = match method.as_str() {
            "ping" => json!("pong"),
            "info" => json!({
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "host": std::env::var("COMPUTERNAME").unwrap_or_else(|_| "-".into()),
                "user": std::env::var("USERNAME").unwrap_or_else(|_| "-".into()),
                "pid": std::process::id(),
                "startedAt": unix_timestamp(),
            }),
            "echo" => req.get("params").cloned().unwrap_or(Value::Null),
            other => {
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("method not found: {other}") }
                });
                let mut out = stdout.lock();
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
                continue;
            }
        };

        let resp = json!({ "jsonrpc": "2.0", "id": id, "result": payload });
        let mut out = stdout.lock();
        let _ = writeln!(out, "{resp}");
        let _ = out.flush();
    }
}

/// 当前 Unix 时间戳（秒）。
fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}
