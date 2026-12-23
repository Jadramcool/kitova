use std::ffi::c_void;
use std::io;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Suppress console window creation on Windows for short-lived CLI helpers.
pub fn no_window(command: &mut Command) {
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    #[cfg(not(target_os = "windows"))]
    let _ = command;
}

/// Owns the complete process tree created by this sidecar.
///
/// On Windows the child is assigned to a Job Object configured with
/// `KILL_ON_JOB_CLOSE`. Closing the sidecar handle therefore prevents Flutter,
/// Dart, Gradle and MSBuild descendants from escaping when the plugin window is
/// destroyed or the sidecar crashes.
pub struct OwnedProcess {
    child: Child,
    #[cfg(target_os = "windows")]
    job: windows_job::Job,
}

impl OwnedProcess {
    pub fn spawn_command(mut command: Command) -> Result<Self, String> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        command.creation_flags(CREATE_NO_WINDOW);

        let child = command
            .spawn()
            .map_err(|error| format!("启动进程失败：{error}"))?;
        #[cfg(target_os = "windows")]
        let job = match windows_job::Job::assign(child.id()) {
            Ok(job) => job,
            Err(error) => {
                let mut child = child;
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };

        Ok(Self {
            child,
            #[cfg(target_os = "windows")]
            job,
        })
    }

    pub fn take_stdin(&mut self) -> Option<std::process::ChildStdin> {
        self.child.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<std::process::ChildStderr> {
        self.child.stderr.take()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    pub fn terminate(&mut self, grace: Duration) -> Result<Option<ExitStatus>, String> {
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(status)) => return Ok(Some(status)),
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(error) => return Err(format!("查询进程状态失败：{error}")),
            }
        }

        #[cfg(target_os = "windows")]
        self.job.terminate();
        #[cfg(not(target_os = "windows"))]
        let _ = self.child.kill();

        self.child
            .wait()
            .map(Some)
            .map_err(|error| format!("回收进程失败：{error}"))
    }
}

impl Drop for OwnedProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            #[cfg(target_os = "windows")]
            self.job.terminate();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(target_os = "windows")]
mod windows_job {
    use super::*;
    use std::os::windows::io::RawHandle;
    use std::ptr;

    type Handle = RawHandle;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimitInformation {
        basic_limit_information: BasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            info_class: u32,
            info: *const c_void,
            length: u32,
        ) -> i32;
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> Handle;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_SET_QUOTA: u32 = 0x0100;

    pub struct Job(Handle);

    // The handle is only used while protected by the owning process mutex.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn assign(process_id: u32) -> Result<Self, String> {
            unsafe {
                let handle = CreateJobObjectW(ptr::null(), ptr::null());
                if handle.is_null() {
                    return Err(format!(
                        "创建 Windows Job Object 失败：{}",
                        io::Error::last_os_error()
                    ));
                }
                let job = Self(handle);
                let mut limits = ExtendedLimitInformation::default();
                limits.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    job.0,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    &limits as *const _ as *const c_void,
                    std::mem::size_of::<ExtendedLimitInformation>() as u32,
                ) == 0
                {
                    return Err(format!(
                        "配置 Windows Job Object 失败：{}",
                        io::Error::last_os_error()
                    ));
                }

                let process = OpenProcess(PROCESS_TERMINATE | PROCESS_SET_QUOTA, 0, process_id);
                if process.is_null() {
                    return Err(format!(
                        "打开子进程句柄失败：{}",
                        io::Error::last_os_error()
                    ));
                }
                let assigned = AssignProcessToJobObject(job.0, process);
                let assign_error = io::Error::last_os_error();
                CloseHandle(process);
                if assigned == 0 {
                    return Err(format!(
                        "将子进程加入 Windows Job Object 失败：{assign_error}"
                    ));
                }
                Ok(job)
            }
        }

        pub fn terminate(&self) {
            unsafe {
                let _ = TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}
