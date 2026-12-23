use serde::Serialize;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{Components, Disks, Gpus, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuSnapshot {
    pub brand: String,
    pub vendor: String,
    pub usage_percent: f64,
    pub frequency_mhz: u64,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub temperature_c: Option<f64>,
    pub power_watts: Option<f64>,
    pub per_core_percent: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSnapshot {
    pub name: String,
    pub vendor: String,
    pub usage_percent: Option<f64>,
    pub temperature_c: Option<f64>,
    pub power_watts: Option<f64>,
    pub total_memory_bytes: Option<u64>,
    pub used_memory_bytes: Option<u64>,
    pub memory_usage_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySnapshot {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub usage_percent: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshot {
    pub received_bytes_per_second: f64,
    pub transmitted_bytes_per_second: f64,
    pub total_received_bytes: u64,
    pub total_transmitted_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSnapshot {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub usage_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostSnapshot {
    pub host_name: String,
    pub os_name: String,
    pub os_version: String,
    pub architecture: String,
    pub uptime_seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSummary {
    pub name: String,
    pub display_name: String,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub memory_percent: f64,
    pub process_count: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessesSnapshot {
    pub total_processes: usize,
    pub top_cpu: Vec<ProcessSummary>,
    pub top_memory: Vec<ProcessSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSnapshot {
    pub sampled_at_ms: u64,
    pub sample_duration_ms: u64,
    pub host: HostSnapshot,
    pub cpu: CpuSnapshot,
    pub memory: MemorySnapshot,
    pub gpus: Vec<GpuSnapshot>,
    pub network: NetworkSnapshot,
    pub disks: Vec<DiskSnapshot>,
    pub processes: ProcessesSnapshot,
}

pub struct HardwareMonitor {
    system: System,
    networks: Networks,
    disks: Disks,
    components: Option<Components>,
    gpus: Option<Gpus>,
    nvidia_cache: Arc<Mutex<Vec<NvidiaGpuTelemetry>>>,
    last_network_refresh: Instant,
    last_slow_refresh: Instant,
    last_process_refresh: Instant,
    cached_processes: ProcessesSnapshot,
    physical_cores: usize,
    host_name: String,
    os_name: String,
    os_version: String,
}

#[derive(Debug, Clone, PartialEq)]
struct NvidiaGpuTelemetry {
    name: String,
    usage_percent: Option<f64>,
    temperature_c: Option<f64>,
    power_watts: Option<f64>,
    used_memory_bytes: Option<u64>,
    total_memory_bytes: Option<u64>,
}

impl HardwareMonitor {
    pub fn new() -> Result<Self, String> {
        let mut system =
            System::new_all().map_err(|error| format!("系统采样初始化失败: {error}"))?;
        system.refresh_cpu_usage();
        system.refresh_memory();
        system.refresh_cpu_frequency();

        let networks = Networks::new_with_refreshed_list()
            .map_err(|error| format!("网络采样初始化失败: {error}"))?;
        let disks = Disks::new_with_refreshed_list()
            .map_err(|error| format!("磁盘采样初始化失败: {error}"))?;
        let components = Components::new_with_refreshed_list().ok();
        let gpus = Gpus::new_with_refreshed_list().ok();

        std::thread::sleep(Duration::from_millis(160));
        system.refresh_cpu_usage();
        system.refresh_cpu_frequency();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        let cached_processes = collect_processes(&system);
        let nvidia_cache = start_nvidia_telemetry_poller();

        Ok(Self {
            system,
            networks,
            disks,
            components,
            gpus,
            nvidia_cache,
            last_network_refresh: Instant::now(),
            last_slow_refresh: Instant::now(),
            last_process_refresh: Instant::now(),
            cached_processes,
            physical_cores: System::physical_core_count().unwrap_or_default(),
            host_name: System::host_name().unwrap_or_else(|_| "本机".into()),
            os_name: System::name().unwrap_or_else(|_| std::env::consts::OS.into()),
            os_version: System::long_os_version().unwrap_or_else(|_| "-".into()),
        })
    }

    pub fn snapshot(&mut self) -> HardwareSnapshot {
        let started = Instant::now();
        self.system.refresh_cpu_usage();
        self.system.refresh_cpu_frequency();
        self.system.refresh_memory();

        if self.last_process_refresh.elapsed() >= Duration::from_secs(2) {
            self.system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_memory().with_cpu(),
            );
            self.cached_processes = collect_processes(&self.system);
            self.last_process_refresh = Instant::now();
        }
        if self.last_slow_refresh.elapsed() >= Duration::from_secs(10) {
            self.disks.refresh(true);
            if let Some(components) = self.components.as_mut() {
                components.refresh(true);
            }
            self.last_slow_refresh = Instant::now();
        }
        if let Some(gpus) = self.gpus.as_mut() {
            gpus.refresh(false);
        }

        let now = Instant::now();
        let network_elapsed = now.duration_since(self.last_network_refresh).as_secs_f64();
        self.networks.refresh(false);
        self.last_network_refresh = now;
        let mut received_since_refresh = 0u64;
        let mut transmitted_since_refresh = 0u64;
        let mut total_received = 0u64;
        let mut total_transmitted = 0u64;
        for (_, data) in &self.networks {
            received_since_refresh = received_since_refresh.saturating_add(data.received());
            transmitted_since_refresh =
                transmitted_since_refresh.saturating_add(data.transmitted());
            total_received = total_received.saturating_add(data.total_received());
            total_transmitted = total_transmitted.saturating_add(data.total_transmitted());
        }
        let divisor = network_elapsed.max(0.001);

        let cpu = cpu_snapshot(&self.system, self.physical_cores, self.cpu_temperature());
        let memory = memory_snapshot(&self.system);
        let nvidia = self
            .nvidia_cache
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let mut gpus = self.gpus.as_ref().map(gpu_snapshots).unwrap_or_default();
        merge_nvidia_telemetry(&mut gpus, &nvidia);
        gpus.sort_by_key(|gpu| std::cmp::Reverse(gpu_priority(gpu)));
        let disks = disk_snapshots(&self.disks);

        HardwareSnapshot {
            sampled_at_ms: unix_timestamp_ms(),
            sample_duration_ms: started.elapsed().as_millis() as u64,
            host: HostSnapshot {
                host_name: self.host_name.clone(),
                os_name: self.os_name.clone(),
                os_version: self.os_version.clone(),
                architecture: std::env::consts::ARCH.into(),
                uptime_seconds: System::uptime().unwrap_or_default(),
            },
            cpu,
            memory,
            gpus,
            network: NetworkSnapshot {
                received_bytes_per_second: received_since_refresh as f64 / divisor,
                transmitted_bytes_per_second: transmitted_since_refresh as f64 / divisor,
                total_received_bytes: total_received,
                total_transmitted_bytes: total_transmitted,
            },
            disks,
            processes: self.cached_processes.clone(),
        }
    }

    fn cpu_temperature(&self) -> Option<f64> {
        self.components
            .as_ref()?
            .iter()
            .filter_map(|component| component.temperature())
            .filter(|value| value.is_finite() && *value > -20.0 && *value < 150.0)
            .max_by(|a, b| a.total_cmp(b))
            .map(f64::from)
    }
}

fn cpu_snapshot(system: &System, physical_cores: usize, temperature_c: Option<f64>) -> CpuSnapshot {
    let cpus: Vec<_> = system.cpus().iter().collect();
    let first = cpus.first();
    let frequency_mhz = if cpus.is_empty() {
        0
    } else {
        cpus.iter().map(|cpu| cpu.frequency()).sum::<u64>() / cpus.len() as u64
    };
    CpuSnapshot {
        brand: first
            .map(|cpu| cpu.brand().trim().to_string())
            .unwrap_or_default(),
        vendor: first
            .map(|cpu| cpu.vendor_id().trim().to_string())
            .unwrap_or_default(),
        usage_percent: f64::from(system.global_cpu_usage()),
        frequency_mhz,
        physical_cores: if physical_cores == 0 {
            cpus.len()
        } else {
            physical_cores
        },
        logical_cores: cpus.len(),
        temperature_c,
        power_watts: None,
        per_core_percent: cpus.iter().map(|cpu| f64::from(cpu.usage())).collect(),
    }
}

fn memory_snapshot(system: &System) -> MemorySnapshot {
    let total = system.total_memory();
    let used = system.used_memory();
    MemorySnapshot {
        total_bytes: total,
        used_bytes: used,
        available_bytes: system.available_memory(),
        usage_percent: percent(used, total),
        swap_total_bytes: system.total_swap(),
        swap_used_bytes: system.used_swap(),
    }
}

fn gpu_snapshots(gpus: &Gpus) -> Vec<GpuSnapshot> {
    let mut result: Vec<_> = gpus
        .iter()
        .map(|gpu| {
            let total = gpu.total_memory();
            let used = gpu.used_memory();
            GpuSnapshot {
                name: gpu
                    .model()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("GPU")
                    .to_string(),
                vendor: gpu.vendor().unwrap_or_default().to_string(),
                usage_percent: gpu.usage().map(f64::from),
                temperature_c: None,
                power_watts: None,
                total_memory_bytes: total,
                used_memory_bytes: used,
                memory_usage_percent: match (used, total) {
                    (Some(used), Some(total)) => Some(percent(used, total)),
                    _ => None,
                },
            }
        })
        .collect();
    result.sort_by_key(|gpu| std::cmp::Reverse(gpu_priority(gpu)));
    result
}

fn start_nvidia_telemetry_poller() -> Arc<Mutex<Vec<NvidiaGpuTelemetry>>> {
    let initial = query_nvidia_smi();
    let cache = Arc::new(Mutex::new(initial.clone()));
    if !initial.is_empty() || nvidia_smi_available() {
        let worker_cache = Arc::clone(&cache);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(2));
            let next = query_nvidia_smi();
            if let Ok(mut guard) = worker_cache.lock() {
                *guard = next;
            }
        });
    }
    cache
}

fn nvidia_smi_available() -> bool {
    let mut command = Command::new("nvidia-smi");
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command.status().map(|s| s.success()).unwrap_or(false)
}

fn query_nvidia_smi() -> Vec<NvidiaGpuTelemetry> {
    let mut command = Command::new("nvidia-smi");
    command
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,power.draw,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let Ok(output) = command.output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_nvidia_smi_csv(&text)
}

fn parse_nvidia_smi_csv(output: &str) -> Vec<NvidiaGpuTelemetry> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let parts = trimmed.split(',').map(str::trim).collect::<Vec<_>>();
            if parts.len() < 6 {
                return None;
            }
            let name = parts[0].to_string();
            let usage_percent = parse_opt_f64(parts[1]).map(|v| v.clamp(0.0, 100.0));
            let temperature_c = parse_opt_f64(parts[2]);
            let power_watts = parse_opt_f64(parts[3]);
            let used_memory_bytes = parse_opt_f64(parts[4]).map(|mb| (mb * 1024.0 * 1024.0) as u64);
            let total_memory_bytes =
                parse_opt_f64(parts[5]).map(|mb| (mb * 1024.0 * 1024.0) as u64);
            Some(NvidiaGpuTelemetry {
                name,
                usage_percent,
                temperature_c,
                power_watts,
                used_memory_bytes,
                total_memory_bytes,
            })
        })
        .collect()
}

fn parse_opt_f64(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.starts_with('[') {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn merge_nvidia_telemetry(gpus: &mut Vec<GpuSnapshot>, telemetry: &[NvidiaGpuTelemetry]) {
    if telemetry.is_empty() {
        return;
    }
    for item in telemetry {
        let item_lower = item.name.to_ascii_lowercase();
        let target_index = gpus
            .iter()
            .position(|gpu| {
                let g_name = gpu.name.to_ascii_lowercase();
                g_name == item_lower || g_name.contains(&item_lower) || item_lower.contains(&g_name)
            })
            .or_else(|| {
                gpus.iter().position(|gpu| {
                    let id = format!("{} {}", gpu.vendor, gpu.name).to_ascii_lowercase();
                    id.contains("nvidia") || id.contains("geforce")
                })
            });

        if let Some(gpu) = target_index.and_then(|idx| gpus.get_mut(idx)) {
            if item.usage_percent.is_some() {
                gpu.usage_percent = item.usage_percent;
            }
            gpu.temperature_c = item.temperature_c;
            gpu.power_watts = item.power_watts;
            if let Some(total) = item.total_memory_bytes {
                gpu.total_memory_bytes = Some(total);
            }
            if let Some(used) = item.used_memory_bytes {
                gpu.used_memory_bytes = Some(used);
            }
            if let (Some(used), Some(total)) = (gpu.used_memory_bytes, gpu.total_memory_bytes) {
                gpu.memory_usage_percent = Some(percent(used, total));
            }
        } else {
            let mem_pct = match (item.used_memory_bytes, item.total_memory_bytes) {
                (Some(used), Some(total)) => Some(percent(used, total)),
                _ => None,
            };
            gpus.push(GpuSnapshot {
                name: item.name.clone(),
                vendor: "NVIDIA Corporation".into(),
                usage_percent: item.usage_percent,
                temperature_c: item.temperature_c,
                power_watts: item.power_watts,
                total_memory_bytes: item.total_memory_bytes,
                used_memory_bytes: item.used_memory_bytes,
                memory_usage_percent: mem_pct,
            });
        }
    }
}

fn gpu_priority(gpu: &GpuSnapshot) -> u8 {
    let identity = format!("{} {}", gpu.vendor, gpu.name).to_ascii_lowercase();
    let base = if identity.contains("nvidia") || identity.contains("geforce") {
        6
    } else if identity.contains("radeon") || identity.contains("amd") {
        5
    } else if identity.contains("intel") || identity.contains("iris") || identity.contains("uhd") {
        1
    } else {
        3
    };
    base + u8::from(gpu.usage_percent.is_some()) * 2
        + u8::from(gpu.total_memory_bytes.unwrap_or_default() > 0)
}

fn disk_snapshots(disks: &Disks) -> Vec<DiskSnapshot> {
    let mut result: Vec<_> = disks
        .iter()
        .filter(|disk| disk.total_space() > 0)
        .map(|disk| {
            let total = disk.total_space();
            let available = disk.available_space();
            let used = total.saturating_sub(available);
            DiskSnapshot {
                name: disk.name().to_string_lossy().to_string(),
                mount_point: disk.mount_point().to_string_lossy().to_string(),
                file_system: disk.file_system().to_string_lossy().to_string(),
                total_bytes: total,
                available_bytes: available,
                used_bytes: used,
                usage_percent: percent(used, total),
            }
        })
        .collect();
    result.sort_by(|left, right| {
        let left_system = u8::from(left.mount_point == "C:\\" || left.mount_point == "/");
        let right_system = u8::from(right.mount_point == "C:\\" || right.mount_point == "/");
        right_system.cmp(&left_system)
    });
    result
}

fn collect_processes(system: &System) -> ProcessesSnapshot {
    let logical_cores = system.cpus().len().max(1);
    let total_memory = system.total_memory();
    let entries = system
        .processes()
        .values()
        .map(|process| {
            (
                process.name().to_string_lossy().to_string(),
                f64::from(process.cpu_usage()),
                process.memory(),
            )
        })
        .collect::<Vec<_>>();
    aggregate_processes(&entries, logical_cores, total_memory, 6)
}

fn aggregate_processes(
    entries: &[(String, f64, u64)],
    logical_cores: usize,
    total_memory: u64,
    limit: usize,
) -> ProcessesSnapshot {
    let core_divisor = logical_cores.max(1) as f64;
    let mut grouped: HashMap<String, (String, f64, u64, usize)> = HashMap::new();
    let mut total_processes = 0usize;

    for (raw_name, raw_cpu, memory_bytes) in entries {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() || is_idle_process(trimmed) {
            continue;
        }
        total_processes += 1;
        let key = trimmed.to_ascii_lowercase();
        let normalized_cpu = if raw_cpu.is_finite() && *raw_cpu > 0.0 {
            *raw_cpu / core_divisor
        } else {
            0.0
        };
        let entry = grouped
            .entry(key)
            .or_insert_with(|| (trimmed.to_string(), 0.0, 0, 0));
        entry.1 += normalized_cpu;
        entry.2 = entry.2.saturating_add(*memory_bytes);
        entry.3 += 1;
    }

    let mut summaries = grouped
        .into_values()
        .map(|(name, cpu_sum, memory_bytes, process_count)| {
            let display_name = friendly_process_name(&name);
            ProcessSummary {
                name,
                display_name,
                cpu_percent: cpu_sum.clamp(0.0, 100.0),
                memory_bytes,
                memory_percent: percent(memory_bytes, total_memory).clamp(0.0, 100.0),
                process_count,
            }
        })
        .collect::<Vec<_>>();

    let mut top_cpu = summaries.clone();
    top_cpu.sort_by(|left, right| {
        right
            .cpu_percent
            .total_cmp(&left.cpu_percent)
            .then_with(|| right.memory_bytes.cmp(&left.memory_bytes))
            .then_with(|| left.display_name.cmp(&right.display_name))
    });
    top_cpu.truncate(limit);

    summaries.sort_by(|left, right| {
        right
            .memory_bytes
            .cmp(&left.memory_bytes)
            .then_with(|| right.cpu_percent.total_cmp(&left.cpu_percent))
            .then_with(|| left.display_name.cmp(&right.display_name))
    });
    summaries.truncate(limit);

    ProcessesSnapshot {
        total_processes,
        top_cpu,
        top_memory: summaries,
    }
}

fn is_idle_process(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "system idle process" | "idle" | "memory compression"
    )
}

fn friendly_process_name(raw_name: &str) -> String {
    let trimmed = raw_name.trim();
    let stripped = trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .unwrap_or(trimmed);
    let lower = stripped.to_ascii_lowercase();
    match lower.as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "firefox" => "Firefox".into(),
        "code" => "VS Code".into(),
        "cursor" => "Cursor".into(),
        "antigravity" => "Antigravity".into(),
        "wechat" | "weixin" => "微信".into(),
        "qq" => "QQ".into(),
        "cloudmusic" => "网易云音乐".into(),
        "qqmusic" => "QQ 音乐".into(),
        "spotify" => "Spotify".into(),
        "vmmem" | "vmmemwsl" => "WSL / VM".into(),
        "docker desktop" | "com.docker.backend" => "Docker".into(),
        "windowsterminal" => "Terminal".into(),
        "rust-analyzer" => "rust-analyzer".into(),
        "explorer" => "Explorer".into(),
        "dwm" => "DWM".into(),
        "kitova" => "Kitova".into(),
        _ => stripped.to_string(),
    }
}

fn percent(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        used as f64 / total as f64 * 100.0
    }
}

fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

enum SampleRequest {
    Snapshot(SyncSender<Result<HardwareSnapshot, String>>),
}

#[derive(Clone)]
pub struct HardwareSampler {
    requests: Sender<SampleRequest>,
}

impl HardwareSampler {
    pub fn start() -> Result<Self, String> {
        let (requests, receiver) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        thread::spawn(move || sampler_loop(receiver, ready_tx));
        ready_rx
            .recv_timeout(Duration::from_secs(8))
            .map_err(|error| format!("等待硬件采样器启动失败: {error}"))??;
        Ok(Self { requests })
    }

    pub fn snapshot(&self) -> Result<HardwareSnapshot, String> {
        let (reply, response) = mpsc::sync_channel(1);
        self.requests
            .send(SampleRequest::Snapshot(reply))
            .map_err(|_| "硬件采样器已退出".to_string())?;
        response
            .recv_timeout(Duration::from_secs(4))
            .map_err(|_| "硬件采样超时".to_string())?
    }
}

fn sampler_loop(receiver: Receiver<SampleRequest>, ready: SyncSender<Result<(), String>>) {
    let mut monitor = match HardwareMonitor::new() {
        Ok(monitor) => {
            let _ = ready.send(Ok(()));
            monitor
        }
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    while let Ok(request) = receiver.recv() {
        match request {
            SampleRequest::Snapshot(reply) => {
                let _ = reply.send(Ok(monitor.snapshot()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discrete_gpu_ranks_before_integrated_graphics() {
        let integrated = GpuSnapshot {
            name: "Intel Iris Xe Graphics".into(),
            vendor: "Intel".into(),
            usage_percent: Some(10.0),
            temperature_c: None,
            power_watts: None,
            total_memory_bytes: Some(1024),
            used_memory_bytes: Some(128),
            memory_usage_percent: Some(12.5),
        };
        let discrete = GpuSnapshot {
            name: "NVIDIA GeForce RTX 4070".into(),
            vendor: "NVIDIA".into(),
            usage_percent: Some(10.0),
            temperature_c: Some(51.0),
            power_watts: Some(11.5),
            total_memory_bytes: Some(1024),
            used_memory_bytes: Some(128),
            memory_usage_percent: Some(12.5),
        };
        assert!(gpu_priority(&discrete) > gpu_priority(&integrated));
    }

    #[test]
    fn parses_and_merges_nvidia_smi_csv() {
        let csv = "NVIDIA GeForce RTX 4070 Laptop GPU, 24, 51.01, 18.40, 2609, 8188\nOther, [N/A], 40, [Not Supported], 100, 2000\n";
        let parsed = parse_nvidia_smi_csv(csv);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].temperature_c, Some(51.01));
        assert_eq!(parsed[0].power_watts, Some(18.40));
        assert_eq!(parsed[1].usage_percent, None);
        assert_eq!(parsed[1].power_watts, None);

        let mut gpus = vec![GpuSnapshot {
            name: "NVIDIA GeForce RTX 4070 Laptop GPU".into(),
            vendor: "NVIDIA Corporation".into(),
            usage_percent: Some(0.0),
            temperature_c: None,
            power_watts: None,
            total_memory_bytes: Some(8188 * 1024 * 1024),
            used_memory_bytes: Some(0),
            memory_usage_percent: Some(0.0),
        }];
        merge_nvidia_telemetry(&mut gpus, &parsed[..1]);
        assert_eq!(gpus[0].usage_percent, Some(24.0));
        assert_eq!(gpus[0].temperature_c, Some(51.01));
        assert_eq!(gpus[0].power_watts, Some(18.40));
        assert!(gpus[0].memory_usage_percent.unwrap_or(0.0) > 30.0);
    }

    #[test]
    fn percentages_handle_zero_total() {
        assert_eq!(percent(0, 0), 0.0);
        assert!((percent(5, 10) - 50.0).abs() < f64::EPSILON);
    }

    #[test]
    fn aggregates_processes_normalizes_cpu_and_filters_idle() {
        let entries = vec![
            ("System Idle Process".into(), 1400.0, 8 * 1024),
            ("chrome.exe".into(), 80.0, 400 * 1024 * 1024),
            ("Chrome.exe".into(), 40.0, 600 * 1024 * 1024),
            ("Code.exe".into(), 60.0, 800 * 1024 * 1024),
            ("vmmemWSL".into(), 20.0, 2048 * 1024 * 1024),
        ];
        let snapshot = aggregate_processes(&entries, 8, 16 * 1024 * 1024 * 1024, 5);
        assert_eq!(snapshot.total_processes, 4);
        assert_eq!(snapshot.top_cpu[0].display_name, "Chrome");
        assert_eq!(snapshot.top_cpu[0].process_count, 2);
        assert!((snapshot.top_cpu[0].cpu_percent - 15.0).abs() < 0.001);
        assert_eq!(snapshot.top_memory[0].display_name, "WSL / VM");
        assert_eq!(snapshot.top_memory[1].display_name, "Chrome");
    }
}
