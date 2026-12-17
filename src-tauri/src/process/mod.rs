//! 通用进程 / 任务管理。
//!
//! 三层结构：
//! - [`Process`]：低层封装 —— spawn / stdio 管道 / 逐行读取 / 退出检测 / 杀掉
//! - [`TaskManager`]：命名任务管理 —— start / stop / 运行列表 / 退出时全量回收
//! - [`sidecar`]：JSON-RPC 2.0 over stdio 的特例（插件原生 sidecar 用）
//!
//! 脚本运行器（Python / Node）与插件 sidecar 都建立在 `Process` 之上。

pub mod sidecar;

use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};

const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

/// 输出流来源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputStream {
    Stdout,
    Stderr,
}

impl OutputStream {
    pub fn as_str(self) -> &'static str {
        match self {
            OutputStream::Stdout => "stdout",
            OutputStream::Stderr => "stderr",
        }
    }
}

/// 逐行回调
pub type LineHandler = Box<dyn Fn(OutputStream, &str) + Send + Sync + 'static>;
/// 流结束回调（进程退出 / 管道关闭）
pub type EofHandler = Box<dyn Fn(OutputStream) + Send + Sync + 'static>;

/// Windows Job Object 句柄：把子进程及其派生孙进程绑在同一作业中，
/// 关闭句柄或调用 `terminate` 时由内核直接回收整棵进程树。
#[cfg(windows)]
struct JobHandle {
    raw: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for JobHandle {}

#[cfg(windows)]
unsafe impl Sync for JobHandle {}

#[cfg(windows)]
impl JobHandle {
    fn attach(child: &Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };

        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return None;
        }
        let handle = Self { raw };
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                handle.raw,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return None;
        }
        let assigned = unsafe { AssignProcessToJobObject(handle.raw, child.as_raw_handle() as _) };
        if assigned == 0 {
            return None;
        }
        Some(handle)
    }

    fn terminate(&self) -> bool {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        unsafe { TerminateJobObject(self.raw, 1) != 0 }
    }
}

#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.raw);
        }
    }
}

/// 一个子进程（低层封装）
pub struct Process {
    name: String,
    child: Mutex<Child>,
    stdin: Mutex<Option<ChildStdin>>,
    #[cfg(windows)]
    job: Option<JobHandle>,
}

impl Process {
    /// 启动子进程。
    ///
    /// stdout / stderr 由后台线程逐行读取并回调 `on_line`，流结束时回调 `on_eof`；
    /// stdin 保持打开，供 [`Process::write_line`] 使用。
    pub fn spawn(
        name: &str,
        program: &Path,
        args: &[String],
        cwd: &Path,
        on_line: LineHandler,
        on_eof: EofHandler,
    ) -> Result<Self, String> {
        Self::spawn_with_env(name, program, args, cwd, &[], on_line, on_eof)
    }

    /// 带环境变量启动子进程。Windows 下统一使用 `CREATE_NO_WINDOW`，避免脚本运行时
    /// 弹出控制台窗口闪烁；UTF-8 等编码设置由调用方显式传入。
    pub fn spawn_with_env(
        name: &str,
        program: &Path,
        args: &[String],
        cwd: &Path,
        envs: &[(&str, &str)],
        on_line: LineHandler,
        on_eof: EofHandler,
    ) -> Result<Self, String> {
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(cwd)
            .envs(envs.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("启动进程失败（{}）: {e}", program.display()))?;

        #[cfg(windows)]
        let job = JobHandle::attach(&child);

        let stdin = child.stdin.take().ok_or("无法获取子进程 stdin")?;
        let stdout = child.stdout.take().ok_or("无法获取子进程 stdout")?;
        let stderr = child.stderr.take().ok_or("无法获取子进程 stderr")?;

        let on_line = Arc::new(on_line);
        let on_eof = Arc::new(on_eof);
        spawn_reader(
            stdout,
            OutputStream::Stdout,
            Arc::clone(&on_line),
            Arc::clone(&on_eof),
        );
        spawn_reader(stderr, OutputStream::Stderr, on_line, on_eof);

        Ok(Self {
            name: name.to_string(),
            child: Mutex::new(child),
            stdin: Mutex::new(Some(stdin)),
            #[cfg(windows)]
            job,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn pid(&self) -> u32 {
        self.child
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .id()
    }

    /// 非阻塞查询退出状态。已退出状态会持续返回 `Some`，可在轮询与最终收尾时重复调用。
    pub fn try_wait(&self) -> Result<Option<ExitStatus>, String> {
        self.child
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .try_wait()
            .map_err(|e| format!("查询子进程状态失败: {e}"))
    }

    /// 进程是否仍在运行
    pub fn is_alive(&self) -> bool {
        self.child
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .try_wait()
            .map(|s| s.is_none())
            .unwrap_or(false)
    }

    /// 写入一行（自动补 `\n`）并 flush
    pub fn write_line(&self, line: &str) -> Result<(), String> {
        let mut guard = self.stdin.lock().unwrap_or_else(|error| error.into_inner());
        let stream = guard.as_mut().ok_or("进程 stdin 已关闭")?;
        stream
            .write_all(line.as_bytes())
            .and_then(|_| stream.write_all(b"\n"))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("写入子进程失败: {e}"))
    }

    /// 关闭 stdin（子进程读到 EOF 后可自行退出）
    pub fn close_stdin(&self) {
        *self.stdin.lock().unwrap_or_else(|error| error.into_inner()) = None;
    }

    /// 杀掉子进程并回收（已退出时静默返回）
    pub fn kill(&self) {
        let mut child = self.child.lock().unwrap_or_else(|error| error.into_inner());
        let _ = child.kill();
        let _ = child.wait();
    }

    /// 杀掉整个进程树。Windows 优先通过 Job Object (`TerminateJobObject`) 由内核回收
    /// 整棵进程树（包括已退出父进程残留的孙进程），失败时回退到 `taskkill /T /F`；
    /// 其它平台退化为只杀直接子进程。
    pub fn kill_tree(&self) {
        #[cfg(windows)]
        {
            if let Some(job) = &self.job {
                if job.terminate() {
                    self.kill();
                    return;
                }
            }
            if !self.is_alive() {
                return;
            }
            let pid = self.pid();
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            self.kill();
        }
        #[cfg(not(windows))]
        {
            if !self.is_alive() {
                return;
            }
            self.kill();
        }
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    reader: R,
    stream: OutputStream,
    on_line: Arc<LineHandler>,
    on_eof: Arc<EofHandler>,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut line = Vec::new();
        loop {
            line.clear();
            let mut bounded = reader.by_ref().take((MAX_LINE_BYTES + 1) as u64);
            match bounded.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => break,
            }

            let ended_with_newline = line.last() == Some(&b'\n');
            let truncated = line.len() > MAX_LINE_BYTES;
            if truncated {
                line.truncate(MAX_LINE_BYTES);
                if !ended_with_newline {
                    let _ = discard_until_newline(&mut reader);
                }
            }
            if ended_with_newline && !truncated {
                line.pop();
            }
            if ended_with_newline && line.last() == Some(&b'\r') {
                line.pop();
            }

            let decoded = String::from_utf8_lossy(&line);
            on_line(stream, &decoded);
        }
        on_eof(stream);
    });
}

fn discard_until_newline<R: BufRead>(reader: &mut R) -> std::io::Result<()> {
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(());
        }
        if let Some(position) = available.iter().position(|byte| *byte == b'\n') {
            reader.consume(position + 1);
            return Ok(());
        }
        let consumed = available.len();
        reader.consume(consumed);
    }
}

/// 命名任务管理器（脚本运行 / 常驻子进程）。
///
/// 同一名字只能有一个任务；`start` 会先停掉同名旧任务（等价 restart）。
#[derive(Default)]
pub struct TaskManager {
    tasks: Mutex<HashMap<String, Arc<Process>>>,
}

impl TaskManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// 启动（或重启）一个命名任务，返回 PID。
    pub fn start(
        &self,
        name: &str,
        program: &Path,
        args: &[String],
        cwd: &Path,
        on_line: LineHandler,
        on_eof: EofHandler,
    ) -> Result<u32, String> {
        self.start_with_env(name, program, args, cwd, &[], on_line, on_eof)
    }

    /// 带环境变量启动命名任务。
    #[allow(clippy::too_many_arguments)] // 与 Process::spawn 保持同构，多出的一个参数是 envs
    pub fn start_with_env(
        &self,
        name: &str,
        program: &Path,
        args: &[String],
        cwd: &Path,
        envs: &[(&str, &str)],
        on_line: LineHandler,
        on_eof: EofHandler,
    ) -> Result<u32, String> {
        self.stop(name);
        let process = Process::spawn_with_env(name, program, args, cwd, envs, on_line, on_eof)?;
        let pid = process.pid();
        self.tasks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(name.to_string(), Arc::new(process));
        Ok(pid)
    }

    /// 停止并回收一个任务（不存在时静默返回）
    pub fn stop(&self, name: &str) {
        if let Some(p) = self
            .tasks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(name)
        {
            p.kill_tree();
        }
    }

    /// 取一个正在运行的任务
    pub fn get(&self, name: &str) -> Option<Arc<Process>> {
        self.tasks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(name)
            .cloned()
    }

    /// 运行中的任务名（已排序）
    pub fn running(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .tasks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .keys()
            .cloned()
            .collect();
        v.sort();
        v
    }

    /// 宿主退出时全量回收
    pub fn kill_all(&self) {
        let drained: Vec<Arc<Process>> = self
            .tasks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .drain()
            .map(|(_, p)| p)
            .collect();
        for p in drained {
            p.kill_tree();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::mpsc;
    use std::time::Duration;

    #[derive(Debug, PartialEq, Eq)]
    enum ReaderEvent {
        Line(OutputStream, String),
        Eof(OutputStream),
    }

    /// 验证 spawn → stdout 逐行回调 → EOF 回调 全链路
    #[test]
    fn captures_stdout_lines_and_eof() {
        let (tx, rx) = mpsc::channel::<(OutputStream, String)>();
        let (etx, erx) = mpsc::channel::<OutputStream>();

        let on_line: LineHandler = Box::new(move |stream, line| {
            let _ = tx.send((stream, line.to_string()));
        });
        let on_eof: EofHandler = Box::new(move |stream| {
            let _ = etx.send(stream);
        });

        #[cfg(windows)]
        let (program, args) = (
            "cmd.exe",
            vec!["/C".to_string(), "echo hello-kitova".to_string()],
        );
        #[cfg(not(windows))]
        let (program, args) = ("echo", vec!["hello-kitova".to_string()]);

        let cwd = std::env::temp_dir();
        let process = Process::spawn(
            "test-task",
            Path::new(program),
            &args,
            &cwd,
            on_line,
            on_eof,
        )
        .unwrap();

        let (stream, line) = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("未收到 stdout");
        assert_eq!(stream, OutputStream::Stdout);
        assert_eq!(line.trim(), "hello-kitova");

        erx.recv_timeout(Duration::from_secs(15))
            .expect("未收到 EOF");
        process.kill();
    }

    /// 非 UTF-8 字节应被有损解码，不能提前触发 EOF 丢掉后续行。
    #[test]
    fn reader_survives_non_utf8_output_until_eof() {
        let (tx, rx) = mpsc::channel::<ReaderEvent>();
        let line_tx = tx.clone();
        let on_line: LineHandler = Box::new(move |stream, line| {
            let _ = line_tx.send(ReaderEvent::Line(stream, line.to_string()));
        });
        let on_eof: EofHandler = Box::new(move |stream| {
            let _ = tx.send(ReaderEvent::Eof(stream));
        });

        spawn_reader(
            Cursor::new(b"first-\xff\nsecond-\x80\n".to_vec()),
            OutputStream::Stdout,
            Arc::new(on_line),
            Arc::new(on_eof),
        );

        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            ReaderEvent::Line(OutputStream::Stdout, "first-�".into())
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            ReaderEvent::Line(OutputStream::Stdout, "second-�".into())
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            ReaderEvent::Eof(OutputStream::Stdout)
        );
    }

    /// 超长行必须截断并丢弃剩余内容，不能把续行误当成下一条消息。
    #[test]
    fn reader_caps_unbounded_lines_and_preserves_next_line_boundary() {
        let (tx, rx) = mpsc::channel::<ReaderEvent>();
        let line_tx = tx.clone();
        let on_line: LineHandler = Box::new(move |stream, line| {
            let _ = line_tx.send(ReaderEvent::Line(stream, line.to_string()));
        });
        let on_eof: EofHandler = Box::new(move |stream| {
            let _ = tx.send(ReaderEvent::Eof(stream));
        });
        let mut input = vec![b'x'; MAX_LINE_BYTES + 64];
        input.push(b'\n');
        input.extend_from_slice(b"after\n");

        spawn_reader(
            Cursor::new(input),
            OutputStream::Stdout,
            Arc::new(on_line),
            Arc::new(on_eof),
        );

        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            ReaderEvent::Line(stream, line) => {
                assert_eq!(stream, OutputStream::Stdout);
                assert_eq!(line.len(), MAX_LINE_BYTES);
            }
            event => panic!("预期截断行，实际: {event:?}"),
        }
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            ReaderEvent::Line(OutputStream::Stdout, "after".into())
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            ReaderEvent::Eof(OutputStream::Stdout)
        );
    }

    /// 任务管理器：同名任务 start 会替换旧任务，stop 后从运行列表移除
    #[test]
    fn task_manager_replaces_and_stops() {
        let mgr = TaskManager::new();
        let noop_line: LineHandler = Box::new(|_, _| {});
        let noop_eof: EofHandler = Box::new(|_| {});

        #[cfg(windows)]
        let (program, args) = ("cmd.exe", vec!["/C".to_string(), "pause".to_string()]);
        #[cfg(not(windows))]
        let (program, args) = ("sleep", vec!["5".to_string()]);

        let cwd = std::env::temp_dir();
        mgr.start("t", Path::new(program), &args, &cwd, noop_line, noop_eof)
            .unwrap();
        assert_eq!(mgr.running(), vec!["t".to_string()]);
        mgr.stop("t");
        assert!(mgr.running().is_empty());
        mgr.kill_all();
    }

    #[cfg(windows)]
    #[test]
    fn windows_process_attaches_job_object_and_kill_tree_terminates_cleanly() {
        let noop_line: LineHandler = Box::new(|_, _| {});
        let noop_eof: EofHandler = Box::new(|_| {});
        let proc = Process::spawn(
            "job-test",
            Path::new("cmd.exe"),
            &["/C".to_string(), "ping -n 30 127.0.0.1 >nul".to_string()],
            &std::env::temp_dir(),
            noop_line,
            noop_eof,
        )
        .unwrap();
        assert!(proc.job.is_some());
        proc.kill_tree();
        assert!(!proc.is_alive());
    }
}
