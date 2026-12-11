use serde::Serialize;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{Components, Disks, Gpus, Networks, System};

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
    pub per_core_percent: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSnapshot {
    pub name: String,
    pub vendor: String,
    pub usage_percent: Option<f64>,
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
pub struct HardwareSnapshot {
    pub sampled_at_ms: u64,
    pub sample_duration_ms: u64,
    pub host: HostSnapshot,
    pub cpu: CpuSnapshot,
    pub memory: MemorySnapshot,
    pub gpus: Vec<GpuSnapshot>,
    pub network: NetworkSnapshot,
    pub disks: Vec<DiskSnapshot>,
}

pub struct HardwareMonitor {
    system: System,
    networks: Networks,
    disks: Disks,
    components: Option<Components>,
    gpus: Option<Gpus>,
    last_network_refresh: Instant,
    last_slow_refresh: Instant,
    physical_cores: usize,
    host_name: String,
    os_name: String,
    os_version: String,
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

        Ok(Self {
            system,
            networks,
            disks,
            components,
            gpus,
            last_network_refresh: Instant::now(),
            last_slow_refresh: Instant::now(),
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
        let gpus = self.gpus.as_ref().map(gpu_snapshots).unwrap_or_default();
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
            total_memory_bytes: Some(1024),
            used_memory_bytes: Some(128),
            memory_usage_percent: Some(12.5),
        };
        let discrete = GpuSnapshot {
            name: "NVIDIA GeForce RTX 4070".into(),
            vendor: "NVIDIA".into(),
            usage_percent: Some(10.0),
            total_memory_bytes: Some(1024),
            used_memory_bytes: Some(128),
            memory_usage_percent: Some(12.5),
        };
        assert!(gpu_priority(&discrete) > gpu_priority(&integrated));
    }

    #[test]
    fn percentages_handle_zero_total() {
        assert_eq!(percent(0, 0), 0.0);
        assert!((percent(5, 10) - 50.0).abs() < f64::EPSILON);
    }
}
