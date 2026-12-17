//! 插件原生 sidecar：JSON-RPC 2.0 over stdio 行协议。
//!
//! 建立在 [`super::Process`] 之上：stdout 的每一行交给 JSON-RPC 分发器，
//! 请求按 id 匹配等待者；进程退出时让所有等待者快速失败。

use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{EofHandler, LineHandler, OutputStream, Process};

/// 单次调用超时（普通方法）
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// 原生文件对话框方法允许更长时间：用户可能挑目录/输文件名很久。
/// 没有这条，5 秒一到宿主就报超时，但 sidecar 仍卡在对话框里。
pub const DIALOG_TIMEOUT: Duration = Duration::from_secs(180);

/// id → 等待中的响应通道
type Pending = Arc<Mutex<HashMap<u64, SyncSender<Result<Value, String>>>>>;

pub struct Sidecar {
    process: Arc<Process>,
    pending: Pending,
    next_id: AtomicU64,
    healthy: Arc<AtomicBool>,
}

impl Sidecar {
    /// 启动 sidecar 子进程
    pub fn start(
        name: &str,
        program: &Path,
        args: &[String],
        cwd: &Path,
    ) -> Result<Arc<Self>, String> {
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));

        // stdout 行 → 解析 JSON-RPC 响应 → 分发给等待者
        let pending_reader = Arc::clone(&pending);
        let on_line: LineHandler = Box::new(move |stream, line| {
            if stream != OutputStream::Stdout {
                return;
            }
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                eprintln!(
                    "[Kitova] 原生进程返回了无法解析的 JSON 行（长度 {} 字节）",
                    line.len()
                );
                return;
            };
            let Some(req_id) = value.get("id").and_then(|x| x.as_u64()) else {
                return;
            };
            let response = match value.get("error") {
                Some(err) => Err(err.to_string()),
                None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
            };
            if let Some(tx) = pending_reader
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&req_id)
            {
                let _ = tx.send(response);
            }
        });

        // stdout EOF 表示主响应通道已关闭 → 所有等待者快速失败（忽略 stderr 提前关闭）
        let pending_eof = Arc::clone(&pending);
        let healthy = Arc::new(AtomicBool::new(true));
        let healthy_eof = Arc::clone(&healthy);
        let eof_reported = Arc::new(AtomicBool::new(false));
        let name_eof = name.to_string();
        let on_eof: EofHandler = Box::new(move |stream| {
            if stream != OutputStream::Stdout {
                return;
            }
            if eof_reported.swap(true, Ordering::SeqCst) {
                return;
            }
            healthy_eof.store(false, Ordering::SeqCst);
            eprintln!("[Kitova] 原生进程 '{name_eof}' 已退出");
            for (_, tx) in pending_eof
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .drain()
            {
                let _ = tx.send(Err("原生进程已退出".into()));
            }
        });

        let process = Arc::new(Process::spawn(name, program, args, cwd, on_line, on_eof)?);
        Ok(Arc::new(Self {
            process,
            pending,
            next_id: AtomicU64::new(1),
            healthy,
        }))
    }

    pub fn is_alive(&self) -> bool {
        self.healthy.load(Ordering::SeqCst) && self.process.is_alive()
    }

    pub fn kill(&self) {
        self.healthy.store(false, Ordering::SeqCst);
        self.process.kill_tree();
    }

    pub fn pid(&self) -> u32 {
        self.process.pid()
    }

    /// 发起一次 JSON-RPC 调用（阻塞等待响应，超时 [`CALL_TIMEOUT`]）
    pub fn request(&self, method: &str, params: Value) -> Result<Value, String> {
        self.request_with_timeout(method, params, CALL_TIMEOUT)
    }

    /// 带自定义超时的调用；文件对话框这类用户交互必须用 [`DIALOG_TIMEOUT`]。
    pub fn request_with_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let req_id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = sync_channel(1);
        {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if !self.healthy.load(Ordering::SeqCst) {
                return Err("原生进程已退出".into());
            }
            pending.insert(req_id, tx);
        }

        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
            "params": params,
        });
        if let Err(e) = self.process.write_line(&request.to_string()) {
            // 写失败（管道已断）必须摘掉等待槽：否则这个 SyncSender 会永久留在
            // pending 里，每次失败漏一个，直到进程 EOF 才被 drain —— 无界增长。
            self.healthy.store(false, Ordering::SeqCst);
            self.pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&req_id);
            return Err(e);
        }

        match rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(_) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&req_id);
                self.healthy.store(false, Ordering::SeqCst);
                self.process.kill_tree();
                Err(format!(
                    "原生进程响应超时（{}s），方法 '{method}'，已回收卡住的进程",
                    timeout.as_secs()
                ))
            }
        }
    }
}
