//! 开发环境资源监控：**当前项目进程树**的内存 / CPU 占用。
//!
//! 只在开发构建里有实现：
//! - release 下 `imp::snapshot` 是个桩，整块 Win32 代码被 `#[cfg(debug_assertions)]` 裁掉，
//!   发布产物里既没有采集逻辑也没有额外依赖（命令仍注册，但只返回一句「仅开发构建可用」）
//! - 前端同理：状态栏只在 `import.meta.env.DEV` 下渲染
//!
//! **统计范围 = Kitova 自己的进程树**（宿主进程 + 它拉起的 WebView2 子进程），
//! 也就是「这个项目跑起来到底占了多少」。Vite / cargo 不是它的子进程，不在统计内。
//!
//! 不引入 `windows` crate，沿用 `platform::win32` 的做法直接 `extern "system"`。

use serde::Serialize;

/// 进程树里的一个进程
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProcUsage {
    pub pid: u32,
    pub name: String,
    /// 工作集（常驻内存）字节
    pub rss: u64,
    /// 自上次采样以来的 CPU 占用（**单核 = 100%**，多线程会超过 100%）
    pub cpu: f32,
}

/// 一次采样
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DevMetrics {
    /// 进程树里的每个进程（第 0 个是宿主自己）
    pub procs: Vec<ProcUsage>,
    /// 合计常驻内存（字节）
    pub rss: u64,
    /// 合计 CPU（单核 = 100%）
    pub cpu: f32,
    /// 宿主进程的线程数 / 句柄数
    pub threads: u32,
    pub handles: u32,
    /// 宿主进程已运行秒数
    pub uptime_secs: u64,
    /// 采样时刻（epoch 毫秒，前端画趋势图用）
    pub sampled_at_ms: u64,
}

/// 采集一次（前端每 1.5s 调一次）
#[tauri::command]
pub async fn dev_metrics() -> Result<DevMetrics, String> {
    tauri::async_runtime::spawn_blocking(imp::snapshot)
        .await
        .map_err(|e| format!("采集开发指标失败：{e}"))?
}

// ---------------- 开发构建：真采集 ----------------

#[cfg(all(windows, debug_assertions))]
mod imp {
    use super::{DevMetrics, ProcUsage};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn to_u64(self) -> u64 {
            ((self.high as u64) << 32) | self.low as u64
        }
    }

    const MAX_PATH: usize = 260;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; MAX_PATH],
    }

    impl Default for ProcessEntry32W {
        fn default() -> Self {
            Self {
                dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
                cnt_usage: 0,
                th32_process_id: 0,
                th32_default_heap_id: 0,
                th32_module_id: 0,
                cnt_threads: 0,
                th32_parent_process_id: 0,
                pc_pri_class_base: 0,
                dw_flags: 0,
                sz_exe_file: [0; MAX_PATH],
            }
        }
    }

    extern "system" {
        fn GetCurrentProcessId() -> u32;
        /// 在 kernel32 里（K32 前缀版本），省掉 psapi.lib 链接
        fn K32GetProcessMemoryInfo(
            process: Handle,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        fn GetProcessTimes(
            process: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn GetProcessHandleCount(process: Handle, count: *mut u32) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(object: Handle) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    /// FILETIME 的 100ns 单位换算成秒
    const FT_PER_SEC: f64 = 10_000_000.0;
    /// FILETIME 起点（1601-01-01）到 Unix 纪元（1970-01-01）的秒数
    const FT_UNIX_OFFSET_SECS: u64 = 11_644_473_600;

    type PrevSampleMap = HashMap<(u32, u64), (u64, Instant)>;
    /// 上一次采样：(pid, creation_time) → (CPU 时间 100ns, 采样时刻)，用于算差值
    static PREV: Mutex<Option<PrevSampleMap>> = Mutex::new(None);
    static SELF_CREATED_100NS: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();

    /// 打开进程取统计；打不开（权限/已退出）返回 None
    /// 返回 `(working_set_bytes, cpu_100ns_opt, handles, creation_100ns)`
    fn open_and_sample(pid: u32) -> Option<(u64, Option<u64>, u32, u64)> {
        // SAFETY: 参数是常量与栈上指针；句柄在使用后立即关闭
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut mem = ProcessMemoryCounters {
                cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
                ..Default::default()
            };
            let ok_mem = K32GetProcessMemoryInfo(h, &mut mem, mem.cb) != 0;

            let (mut c, mut e, mut k, mut u) = (
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
            );
            let ok_times = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0;

            let mut handles = 0u32;
            let _ = GetProcessHandleCount(h, &mut handles);
            CloseHandle(h);

            if !ok_mem && !ok_times {
                return None;
            }
            let cpu_100ns = ok_times.then(|| k.to_u64() + u.to_u64());
            let created_100ns = if ok_times { c.to_u64() } else { 0 };
            Some((
                mem.working_set_size as u64,
                cpu_100ns,
                handles,
                created_100ns,
            ))
        }
    }

    /// 枚举全系统进程 → (pid, ppid, 名字, 线程数)
    fn enum_processes() -> Vec<(u32, u32, String, u32)> {
        let mut out = Vec::new();
        // SAFETY: 快照句柄在所有读取完成后关闭
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap as isize == -1 {
                return out;
            }
            let mut entry = ProcessEntry32W::default();
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let len = entry
                        .sz_exe_file
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(MAX_PATH);
                    let name = String::from_utf16_lossy(&entry.sz_exe_file[..len]);
                    out.push((
                        entry.th32_process_id,
                        entry.th32_parent_process_id,
                        name,
                        entry.cnt_threads,
                    ));
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        out
    }

    /// 宿主进程的创建时间（用于 uptime）
    fn creation_time(pid: u32) -> Option<u64> {
        // SAFETY: 栈上 FILETIME，句柄及时关闭
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let (mut c, mut e, mut k, mut u) = (
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
            );
            let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0;
            CloseHandle(h);
            ok.then(|| c.to_u64())
        }
    }

    pub fn snapshot() -> Result<DevMetrics, String> {
        let me = unsafe { GetCurrentProcessId() };
        let all = enum_processes();
        if all.is_empty() {
            return Err("进程快照失败（CreateToolhelp32Snapshot）".into());
        }

        // 进程树：从自己出发做 BFS，校验子进程创建时间 >= 父进程（防 PID 复用）
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut meta: HashMap<u32, (String, u32)> = HashMap::new();
        for (pid, ppid, name, threads) in &all {
            children.entry(*ppid).or_default().push(*pid);
            meta.insert(*pid, (name.clone(), *threads));
        }

        let self_created = *SELF_CREATED_100NS.get_or_init(|| creation_time(me));
        let mut samples: HashMap<u32, (u64, Option<u64>, u32, u64)> = HashMap::new();
        let mut tree = vec![me];
        if let Some(sample) = open_and_sample(me) {
            samples.insert(me, sample);
        }
        let mut i = 0;
        while i < tree.len() {
            let pid = tree[i];
            let parent_created = samples
                .get(&pid)
                .map(|(_, _, _, c)| *c)
                .or(if pid == me { self_created } else { None })
                .unwrap_or(0);
            if let Some(kids) = children.get(&pid) {
                for k in kids {
                    if tree.contains(k) {
                        continue;
                    }
                    if let Some(sample) = open_and_sample(*k) {
                        if sample.3 == 0 || parent_created == 0 || sample.3 >= parent_created {
                            samples.insert(*k, sample);
                            tree.push(*k);
                        }
                    }
                }
            }
            i += 1;
        }

        // CPU 差值：先克隆上一次采样后立即释放锁，不持锁跑系统调用
        let now = Instant::now();
        let prev_map = PREV
            .lock()
            .map_err(|e| e.to_string())?
            .clone()
            .unwrap_or_default();
        let mut current: HashMap<(u32, u64), (u64, Instant)> = HashMap::new();

        let mut procs: Vec<ProcUsage> = Vec::new();
        let mut total_rss = 0u64;
        let mut total_cpu = 0f32;
        let mut self_handles = 0u32;

        for pid in &tree {
            let Some(&(rss, cpu_opt, handles, created_100ns)) = samples.get(pid) else {
                continue;
            };
            let key = (*pid, created_100ns);
            let cpu = match (cpu_opt, prev_map.get(&key)) {
                (Some(cpu_100ns), Some((prev_cpu, prev_at))) => {
                    let dt = now.duration_since(*prev_at).as_secs_f64();
                    if dt > 0.05 {
                        (((cpu_100ns.saturating_sub(*prev_cpu)) as f64 / FT_PER_SEC) / dt * 100.0)
                            as f32
                    } else {
                        0.0
                    }
                }
                _ => 0.0, // 首次采样或读取失败
            };
            if let Some(cpu_100ns) = cpu_opt {
                current.insert(key, (cpu_100ns, now));
            } else if let Some(prev_entry) = prev_map.get(&key) {
                current.insert(key, *prev_entry);
            }
            let name = meta
                .get(pid)
                .map(|(n, _)| n.clone())
                .unwrap_or_else(|| format!("pid {pid}"));
            if *pid == me {
                self_handles = handles;
            }
            total_rss += rss;
            total_cpu += cpu;
            procs.push(ProcUsage {
                pid: *pid,
                name,
                rss,
                cpu,
            });
        }
        *PREV.lock().map_err(|e| e.to_string())? = Some(current);

        // 宿主自己排最前，其余按内存降序
        procs.sort_by(|a, b| (a.pid != me).cmp(&(b.pid != me)).then(b.rss.cmp(&a.rss)));

        let threads = meta.get(&me).map(|(_, t)| *t).unwrap_or(0);
        let uptime_secs = self_created
            .map(|created| {
                let now_100ns = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() + FT_UNIX_OFFSET_SECS)
                    .unwrap_or(FT_UNIX_OFFSET_SECS);
                now_100ns.saturating_sub(created / 10_000_000)
            })
            .unwrap_or(0);

        Ok(DevMetrics {
            procs,
            rss: total_rss,
            cpu: total_cpu,
            threads,
            handles: self_handles,
            uptime_secs,
            sampled_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        })
    }
}

// ---------------- 发布构建：桩 ----------------

#[cfg(not(all(windows, debug_assertions)))]
mod imp {
    use super::DevMetrics;

    pub fn snapshot() -> Result<DevMetrics, String> {
        Err("资源监控只在开发构建（debug）里可用".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(windows, debug_assertions))]
    #[test]
    fn snapshot_reports_own_process() {
        let m = imp::snapshot().expect("开发构建下应能采样");
        let me = std::process::id();
        assert!(
            m.procs.iter().any(|p| p.pid == me),
            "进程树里应包含自己（pid {me}）"
        );
        assert!(m.rss > 0, "常驻内存应大于 0");
        assert!(m.threads > 0, "线程数应大于 0");
        // 第二次采样应当有 CPU 基线（第一次恒为 0）
        let _ = imp::snapshot();
        assert!(m.sampled_at_ms > 0);
    }

    #[test]
    fn metrics_serialize_to_camel_case() {
        let json = serde_json::to_string(&DevMetrics::default()).unwrap();
        assert!(json.contains("\"sampledAtMs\""));
        assert!(json.contains("\"uptimeSecs\""));
    }
}
