//! 系统信息独立窗口与本机资源快照。
//!
//! 这个功能属于系统插件，但界面与采集都留在宿主：
//! - `sysinfo` 只在本机读取，不经网络，也不写入磁盘；
//! - 采样器在进程内复用，CPU 使用率才能基于前后两次计数算出差值；
//! - 磁盘卷变化慢，10 秒刷新一次；CPU / 内存由窗口每 3 秒拉一次。

pub mod network_test;
mod nvidia;
mod platform;

use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{
    CpuRefreshKind, Disks, Gpus, InterfaceOperationalState, Networks, ProcessRefreshKind,
    ProcessesToUpdate, System,
};
use tauri::{AppHandle, Manager, Runtime};

/// 系统信息窗口的 label，同时也是 capability 中必须列出的窗口名。
pub const WINDOW_LABEL: &str = "system-info";

const WINDOW_TITLE: &str = "系统信息";
const WINDOW_WIDTH: f64 = 1000.0;
const WINDOW_HEIGHT: f64 = 700.0;
const WINDOW_MIN_WIDTH: f64 = 760.0;
const WINDOW_MIN_HEIGHT: f64 = 540.0;
const DISK_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
const DISPLAY_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
const PROCESS_REFRESH_INTERVAL: Duration = Duration::from_secs(5);
const BATTERY_INFORMATION_RETRY_INTERVAL: Duration = Duration::from_secs(30);
const BATTERY_RATE_REFRESH_INTERVAL: Duration = Duration::from_secs(5);
const BATTERY_POWER_MAX_WATTS: f64 = 300.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuSnapshot {
    /// 处理器商品名；取不到时为空串。
    pub brand: String,
    /// 厂商标识，例如 AuthenticAMD。
    pub vendor: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    /// 当前实际频率；优先使用 PDH `_Total\Actual Frequency`，缺失时回退逻辑核心最高值。
    pub current_frequency_mhz: u64,
    /// 任务管理器口径的处理器效用（`% Processor Utility`），可能超过 100%。
    pub utility_percent: Option<f64>,
    /// 传统 `% Processor Time`：CPU 处于非空闲状态的时间比例。
    pub busy_percent: f64,
    /// CPU 封装功耗，单位瓦特；仅 RAPL / Energy Meter 可用时提供。
    pub power_watts: Option<f64>,
    /// ACPI 热区温度，单位摄氏度；不是每个平台或账号都提供。
    pub temperature_c: Option<f64>,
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
pub struct MemoryProcessSnapshot {
    pub pid: u32,
    pub name: String,
    pub memory_bytes: u64,
    pub memory_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSnapshot {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub kind: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub usage_percent: f64,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSnapshot {
    pub name: String,
    pub vendor: String,
    pub driver_version: Option<String>,
    pub usage_percent: Option<f64>,
    pub total_memory_bytes: Option<u64>,
    pub used_memory_bytes: Option<u64>,
    pub memory_usage_percent: Option<f64>,
    /// NVIDIA 独显温度和功耗；其他显卡或接口未提供时为 `None`。
    pub temperature_c: Option<f64>,
    pub power_watts: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatterySnapshot {
    pub present: bool,
    pub charge_percent: Option<u8>,
    pub ac_online: Option<bool>,
    pub charging: Option<bool>,
    pub discharging: Option<bool>,
    /// Windows 报告的充电或放电速率，取绝对值；方向由 `charging` / `discharging` 表示。
    pub power_watts: Option<f64>,
    /// 充电时为预计充满时间，放电时为预计可用时间。
    pub estimated_secs: Option<u64>,
    /// 满充容量除以设计容量；任一容量缺失时不推测。
    pub health_percent: Option<f64>,
    pub design_capacity_mwh: Option<u64>,
    pub full_charge_capacity_mwh: Option<u64>,
    pub remaining_capacity_mwh: Option<u64>,
    pub max_capacity_mwh: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplaySnapshot {
    pub name: String,
    pub device_id: String,
    pub primary: bool,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale_percent: u32,
    pub position_x: i32,
    pub position_y: i32,
    /// 当前显示模式的像素位数，例如 32。
    pub bits_per_pixel: u32,
    /// 当前分辨率下可选到的最高刷新率。
    pub max_refresh_hz: Option<u32>,
    /// `landscape` / `portrait` / `landscapeFlipped` / `portraitFlipped`
    pub orientation: String,
    /// HDMI / DisplayPort / 内置屏等物理输出接口。
    pub output_technology: Option<String>,
    /// 当前显示输出是否实际处于 HDR 模式。
    pub hdr_enabled: bool,
    /// DisplayConfig 报告的单通道色深。
    pub bits_per_color: Option<u32>,
    /// 根据适配器 PNP 路径识别的显卡厂商。
    pub adapter_vendor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshot {
    pub name: String,
    pub ipv4: Vec<String>,
    pub receive_bytes_per_sec: f64,
    pub transmit_bytes_per_sec: f64,
    pub total_received_bytes: u64,
    pub total_transmitted_bytes: u64,
    pub link_speed_bps: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSnapshot {
    pub host_name: String,
    pub os_name: String,
    pub os_version: String,
    pub kernel_version: String,
    pub architecture: String,
    pub uptime_secs: u64,
    pub boot_time_secs: u64,
    pub sampled_at_ms: u64,
    pub cpu: CpuSnapshot,
    pub memory: MemorySnapshot,
    pub memory_consumers: Vec<MemoryProcessSnapshot>,
    pub gpus: Vec<GpuSnapshot>,
    pub battery: BatterySnapshot,
    pub networks: Vec<NetworkSnapshot>,
    pub displays: Vec<DisplaySnapshot>,
    pub disks: Vec<DiskSnapshot>,
    /// 部分模块读取失败时仍返回可用数据，同时让界面说明缺了什么。
    pub warnings: Vec<String>,
}

struct Sampler {
    system: System,
    host_name: String,
    os_name: String,
    os_version: String,
    kernel_version: String,
    architecture: String,
    physical_cores: usize,
    first_snapshot: bool,
    hardware_worker: Option<HardwareWorker>,
    networks: Option<Networks>,
    disks: Option<Disks>,
    displays: Vec<DisplaySnapshot>,
    disks_refreshed_at: Instant,
    displays_refreshed_at: Instant,
    networks_refreshed_at: Instant,
    processes_refreshed_at: Instant,
    memory_consumers: Vec<MemoryProcessSnapshot>,
    battery_information: Option<platform::BatteryInformationSample>,
    battery_information_refreshed_at: Instant,
    battery_rate_watts: Option<f64>,
    battery_rate_refreshed_at: Instant,
    warnings: Vec<String>,
}

struct HardwareSample {
    gpus: Result<Vec<GpuSnapshot>, String>,
    cpu: Option<platform::CpuMetricSample>,
}

struct HardwareWorker {
    requests: Sender<Sender<HardwareSample>>,
}

enum HardwareSampleError {
    Disconnected,
    TimedOut,
}

impl HardwareWorker {
    fn start() -> Result<Self, String> {
        let (requests, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("kitova-sysinfo-hardware".into())
            .spawn(move || hardware_worker_loop(receiver))
            .map_err(|e| format!("启动硬件采样线程失败：{e}"))?;
        Ok(Self { requests })
    }

    fn sample(&self) -> Result<HardwareSample, HardwareSampleError> {
        let (reply, result) = mpsc::channel();
        self.requests
            .send(reply)
            .map_err(|_| HardwareSampleError::Disconnected)?;
        match result.recv_timeout(Duration::from_secs(3)) {
            Ok(sample) => Ok(sample),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(HardwareSampleError::TimedOut),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(HardwareSampleError::Disconnected),
        }
    }
}

fn hardware_worker_loop(requests: mpsc::Receiver<Sender<HardwareSample>>) {
    let drivers = platform::gpu_drivers();
    let mut gpus = Gpus::new_with_refreshed_list().ok();
    let nvidia = nvidia::NvidiaGpuSampler::open();
    let mut cpu_metrics = platform::CpuMetricSampler::open();
    if cpu_metrics.is_some() {
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    }
    for reply in requests {
        let nvidia_samples = nvidia
            .as_ref()
            .map(nvidia::NvidiaGpuSampler::samples)
            .unwrap_or_default();
        let gpus = match gpus.as_mut() {
            Some(gpus) => {
                gpus.refresh(true);
                Ok(gpus
                    .iter()
                    .map(|gpu| {
                        let name = gpu.model().unwrap_or("未命名显卡").to_string();
                        let total_memory_bytes = gpu.total_memory().filter(|value| *value > 0);
                        let used_memory_bytes = gpu.used_memory();
                        let vendor = gpu.vendor().unwrap_or("未知厂商").to_string();
                        let mut snapshot = GpuSnapshot {
                            driver_version: platform::find_driver(&drivers, &name)
                                .map(ToOwned::to_owned),
                            name,
                            vendor,
                            usage_percent: gpu.usage().map(|value| round_one(f64::from(value))),
                            total_memory_bytes,
                            used_memory_bytes,
                            memory_usage_percent: total_memory_bytes
                                .zip(used_memory_bytes)
                                .map(|(total, used)| percent(used.min(total), total)),
                            temperature_c: None,
                            power_watts: None,
                        };

                        if snapshot.vendor.eq_ignore_ascii_case("nvidia")
                            || snapshot.name.to_ascii_lowercase().contains("nvidia")
                        {
                            // sysinfo 对 NVIDIA 独显可能返回一个固定的 0%。这里改用
                            // G-Helper 同类数据源 NVML，并让缺失状态保持 null，避免把
                            // “没有读到”伪装成“显卡空闲”。
                            let sample = nvidia::find_gpu_sample(&nvidia_samples, &snapshot.name);
                            snapshot.usage_percent =
                                sample.and_then(|gpu| gpu.usage_percent.map(round_one));
                            snapshot.used_memory_bytes =
                                sample.and_then(|gpu| gpu.used_memory_bytes);
                            snapshot.total_memory_bytes = sample
                                .and_then(|gpu| gpu.total_memory_bytes)
                                .or(snapshot.total_memory_bytes);
                            snapshot.memory_usage_percent = snapshot
                                .total_memory_bytes
                                .zip(snapshot.used_memory_bytes)
                                .map(|(total, used)| percent(used.min(total), total));
                            snapshot.temperature_c =
                                sample.and_then(|gpu| gpu.temperature_c.map(round_reading));
                            snapshot.power_watts =
                                sample.and_then(|gpu| gpu.power_watts.map(round_reading));
                        }
                        snapshot
                    })
                    .collect())
            }
            None => Err("显卡信息暂时无法读取".into()),
        };
        // 调用方等待超时会丢弃 receiver，但硬件采样线程继续常驻以服务后续快照。
        let _ = reply.send(HardwareSample {
            gpus,
            cpu: cpu_metrics.as_mut().map(platform::CpuMetricSampler::sample),
        });
    }
}

impl Sampler {
    fn new() -> Result<Self, String> {
        let mut system = System::new().map_err(|e| format!("初始化系统采样器失败：{e}"))?;
        system.refresh_cpu_list(CpuRefreshKind::everything());
        system.refresh_memory();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory(),
        );
        let memory_consumers = top_memory_consumers(&system);

        let mut warnings = Vec::new();
        let hardware_worker = match HardwareWorker::start() {
            Ok(worker) => Some(worker),
            Err(e) => {
                warnings.push(e);
                None
            }
        };
        let networks = match Networks::new_with_refreshed_list() {
            Ok(networks) => Some(networks),
            Err(e) => {
                warnings.push(format!("网络信息暂时无法读取：{e}"));
                None
            }
        };

        // CPU 使用率来自两次计数差值。第一次先建立基线，避免打开窗口时
        // 把一段虚假的 0%（或 100%）当成实时负载。
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        system.refresh_cpu_usage();

        let disks = match Disks::new_with_refreshed_list() {
            Ok(disks) => Some(disks),
            Err(e) => {
                warnings.push(format!("磁盘卷暂时无法读取：{e}"));
                None
            }
        };
        let displays = match platform::display_snapshots() {
            Ok(displays) => displays,
            Err(e) => {
                warnings.push(format!("显示信息暂时无法读取：{e}"));
                Vec::new()
            }
        };
        let battery_information = platform::battery_information();
        let battery_rate_watts = battery_information
            .as_ref()
            .and_then(platform::battery_rate_milliwatts)
            .and_then(normalize_battery_rate);

        let physical_cores = System::physical_core_count()
            .unwrap_or_else(|_| system.cpus().len())
            .max(1);

        Ok(Self {
            system,
            host_name: System::host_name().unwrap_or_else(|_| "未知设备".into()),
            os_name: System::name().unwrap_or_else(|_| "Windows".into()),
            os_version: System::os_version().unwrap_or_else(|_| "未知版本".into()),
            kernel_version: System::kernel_version().unwrap_or_else(|_| "未知".into()),
            architecture: System::cpu_arch(),
            physical_cores,
            first_snapshot: true,
            hardware_worker,
            networks,
            disks,
            displays,
            disks_refreshed_at: Instant::now(),
            displays_refreshed_at: Instant::now(),
            networks_refreshed_at: Instant::now(),
            processes_refreshed_at: Instant::now(),
            memory_consumers,
            battery_information,
            battery_information_refreshed_at: Instant::now(),
            battery_rate_watts,
            battery_rate_refreshed_at: Instant::now(),
            warnings,
        })
    }

    fn snapshot(&mut self) -> Result<SystemSnapshot, String> {
        self.system.refresh_memory();
        if self.first_snapshot {
            self.first_snapshot = false;
        } else {
            self.system.refresh_cpu_usage();
        }

        if self.processes_refreshed_at.elapsed() >= PROCESS_REFRESH_INTERVAL {
            self.system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_memory(),
            );
            self.memory_consumers = top_memory_consumers(&self.system);
            self.processes_refreshed_at = Instant::now();
        }

        if self.displays_refreshed_at.elapsed() >= DISPLAY_REFRESH_INTERVAL {
            self.warnings
                .retain(|warning| !warning.starts_with("显示信息暂时无法读取"));
            match platform::display_snapshots() {
                Ok(displays) => self.displays = displays,
                Err(e) => self.warnings.push(format!("显示信息暂时无法读取：{e}")),
            }
            self.displays_refreshed_at = Instant::now();
        }

        let network_elapsed = self.networks_refreshed_at.elapsed().as_secs_f64().max(0.1);
        self.warnings
            .retain(|warning| !warning.starts_with("网络信息暂时无法读取"));
        if self.networks.is_none() {
            match Networks::new_with_refreshed_list() {
                Ok(networks) => self.networks = Some(networks),
                Err(e) => self.warnings.push(format!("网络信息暂时无法读取：{e}")),
            }
        }
        if let Some(networks) = self.networks.as_mut() {
            networks.refresh(true);
        }
        self.networks_refreshed_at = Instant::now();

        if self.disks_refreshed_at.elapsed() >= DISK_REFRESH_INTERVAL {
            self.warnings
                .retain(|w| !w.starts_with("磁盘卷暂时无法读取"));
            match self.disks.as_mut() {
                Some(disks) => disks.refresh(true),
                None => match Disks::new_with_refreshed_list() {
                    Ok(disks) => self.disks = Some(disks),
                    Err(e) => self.warnings.push(format!("磁盘卷暂时无法读取：{e}")),
                },
            }
            self.disks_refreshed_at = Instant::now();
        }

        self.warnings
            .retain(|warning| !warning.starts_with("显卡信息暂时无法读取"));
        self.warnings
            .retain(|warning| !warning.starts_with("硬件采样"));
        if self.hardware_worker.is_none() {
            match HardwareWorker::start() {
                Ok(worker) => self.hardware_worker = Some(worker),
                Err(error) => self.warnings.push(error),
            }
        }
        let hardware_sample = match self.hardware_worker.take() {
            Some(worker) => match worker.sample() {
                Ok(sample) => {
                    self.hardware_worker = Some(worker);
                    Some(sample)
                }
                Err(HardwareSampleError::TimedOut) => {
                    self.hardware_worker = Some(worker);
                    self.warnings.push("硬件采样超时".into());
                    None
                }
                Err(HardwareSampleError::Disconnected) => {
                    self.warnings
                        .push("硬件采样线程已停止，将在下次采样时重启".into());
                    None
                }
            },
            None => None,
        };
        let cpu_metrics = hardware_sample
            .as_ref()
            .and_then(|sample| sample.cpu.as_ref());
        let utility_percent = cpu_metrics
            .and_then(|cpu| cpu.utility_percent)
            .map(round_reading);
        let sampled_frequency_mhz = cpu_metrics
            .and_then(|cpu| cpu.current_frequency_mhz)
            .map(|value| value.round() as u64);
        let power_watts = cpu_metrics
            .and_then(|cpu| cpu.power_watts)
            .map(round_reading);
        let temperature_c = cpu_metrics
            .and_then(|cpu| cpu.temperature_c)
            .map(round_reading);

        self.system.refresh_cpu_frequency();
        let cpus = self.system.cpus();
        let first_cpu = cpus.first();
        let logical_cores = cpus.len();
        let physical_cores = self.physical_cores;
        let fallback_frequency_mhz = cpus.iter().map(|cpu| cpu.frequency()).max().unwrap_or(0);

        let cpu = CpuSnapshot {
            brand: first_cpu
                .map(|cpu| cpu.brand().trim().to_string())
                .unwrap_or_default(),
            vendor: first_cpu
                .map(|cpu| cpu.vendor_id().trim().to_string())
                .unwrap_or_default(),
            physical_cores,
            logical_cores,
            current_frequency_mhz: sampled_frequency_mhz.unwrap_or(fallback_frequency_mhz),
            utility_percent,
            busy_percent: round_one(f64::from(self.system.global_cpu_usage())),
            power_watts,
            temperature_c,
        };

        let total_bytes = self.system.total_memory();
        let available_bytes = self.system.available_memory().min(total_bytes);
        let memory = MemorySnapshot {
            total_bytes,
            used_bytes: total_bytes.saturating_sub(available_bytes),
            available_bytes,
            usage_percent: percent(total_bytes.saturating_sub(available_bytes), total_bytes),
            swap_total_bytes: self.system.total_swap(),
            swap_used_bytes: self.system.used_swap().min(self.system.total_swap()),
        };

        let gpus = match hardware_sample.map(|sample| sample.gpus) {
            Some(Ok(gpus)) => gpus,
            Some(Err(e)) => {
                self.warnings.push(e);
                Vec::new()
            }
            None => Vec::new(),
        };

        let networks = self
            .networks
            .as_ref()
            .map(|networks| network_snapshots(networks, network_elapsed))
            .unwrap_or_default();

        let disks = self
            .disks
            .as_ref()
            .map(|disks| {
                disks
                    .iter()
                    .filter(|disk| disk.total_space() > 0)
                    .map(disk_snapshot)
                    .collect()
            })
            .unwrap_or_default();

        let battery_sampled_at = Instant::now();
        if self.battery_information.is_none()
            && self.battery_information_refreshed_at.elapsed() >= BATTERY_INFORMATION_RETRY_INTERVAL
        {
            self.battery_information = platform::battery_information();
            self.battery_information_refreshed_at = battery_sampled_at;
            self.battery_rate_watts = self
                .battery_information
                .as_ref()
                .and_then(platform::battery_rate_milliwatts)
                .and_then(normalize_battery_rate);
            self.battery_rate_refreshed_at = battery_sampled_at;
        } else if self.battery_rate_refreshed_at.elapsed() >= BATTERY_RATE_REFRESH_INTERVAL {
            self.battery_rate_watts = self
                .battery_information
                .as_ref()
                .and_then(platform::battery_rate_milliwatts)
                .and_then(normalize_battery_rate);
            self.battery_rate_refreshed_at = battery_sampled_at;
        }
        let battery =
            platform::battery_status(self.battery_information.as_ref(), self.battery_rate_watts);

        Ok(SystemSnapshot {
            host_name: self.host_name.clone(),
            os_name: self.os_name.clone(),
            os_version: self.os_version.clone(),
            kernel_version: self.kernel_version.clone(),
            architecture: self.architecture.clone(),
            uptime_secs: System::uptime().unwrap_or(0),
            boot_time_secs: System::boot_time().unwrap_or(0),
            sampled_at_ms: now_ms(),
            cpu,
            memory,
            memory_consumers: self.memory_consumers.clone(),
            gpus,
            battery,
            networks,
            displays: self.displays.clone(),
            disks,
            warnings: self.warnings.clone(),
        })
    }
}

fn normalize_battery_rate(milliwatts: i32) -> Option<f64> {
    if milliwatts == 0 || milliwatts == i32::MIN {
        return None;
    }
    let watts = f64::from(milliwatts.unsigned_abs()) / 1_000.0;
    (watts.is_finite() && watts <= BATTERY_POWER_MAX_WATTS).then_some(round_reading(watts))
}

fn disk_snapshot(disk: &sysinfo::Disk) -> DiskSnapshot {
    let total_bytes = disk.total_space();
    let available_bytes = disk.available_space().min(total_bytes);
    let used_bytes = total_bytes.saturating_sub(available_bytes);
    let mount_point = disk.mount_point().to_string_lossy().into_owned();
    let raw_name = disk.name().to_string_lossy().trim().to_string();
    DiskSnapshot {
        name: if raw_name.is_empty() {
            mount_point.clone()
        } else {
            raw_name
        },
        mount_point,
        file_system: disk.file_system().to_string_lossy().into_owned(),
        kind: disk_kind(disk.kind()).to_string(),
        total_bytes,
        used_bytes,
        available_bytes,
        usage_percent: percent(used_bytes, total_bytes),
        removable: disk.is_removable(),
    }
}

fn disk_kind(kind: sysinfo::DiskKind) -> &'static str {
    match kind {
        sysinfo::DiskKind::HDD => "HDD",
        sysinfo::DiskKind::SSD => "SSD",
        sysinfo::DiskKind::Unknown(_) => "磁盘",
    }
}

fn network_snapshots(networks: &Networks, elapsed_secs: f64) -> Vec<NetworkSnapshot> {
    let mut snapshots: Vec<NetworkSnapshot> = networks
        .iter()
        .filter(|(_, network)| {
            matches!(
                network.operational_state(),
                InterfaceOperationalState::Up
                    | InterfaceOperationalState::Dormant
                    | InterfaceOperationalState::Unknown
            )
        })
        .filter_map(|(name, network)| {
            let mut ipv4: Vec<String> = network
                .ip_networks()
                .iter()
                .filter_map(|entry| match entry.addr {
                    std::net::IpAddr::V4(ip) if !ip.is_loopback() => Some(ip.to_string()),
                    _ => None,
                })
                .collect();
            if ipv4.is_empty() {
                return None;
            }
            ipv4.sort();
            ipv4.dedup();
            Some(NetworkSnapshot {
                name: name.to_string_lossy().into_owned(),
                ipv4,
                receive_bytes_per_sec: round_rate(network.received(), elapsed_secs),
                transmit_bytes_per_sec: round_rate(network.transmitted(), elapsed_secs),
                total_received_bytes: network.total_received(),
                total_transmitted_bytes: network.total_transmitted(),
                link_speed_bps: network
                    .receive_link_speed()
                    .filter(|speed| *speed > 0)
                    .or_else(|| network.transmit_link_speed().filter(|speed| *speed > 0)),
            })
        })
        .collect();

    snapshots.sort_by(|left, right| {
        (right.receive_bytes_per_sec + right.transmit_bytes_per_sec)
            .total_cmp(&(left.receive_bytes_per_sec + left.transmit_bytes_per_sec))
            .then(
                right
                    .link_speed_bps
                    .unwrap_or(0)
                    .cmp(&left.link_speed_bps.unwrap_or(0)),
            )
            .then(left.name.cmp(&right.name))
    });
    snapshots
}

fn top_memory_consumers(system: &System) -> Vec<MemoryProcessSnapshot> {
    let total_memory = system.total_memory();
    let mut processes: Vec<MemoryProcessSnapshot> = system
        .processes()
        .values()
        .filter_map(|process| {
            let memory_bytes = process.memory();
            let pid = process.pid().as_u32();
            let raw_name = process.name().to_string_lossy();
            let name = raw_name.trim();
            (memory_bytes > 0).then(|| MemoryProcessSnapshot {
                pid,
                name: if name.is_empty() {
                    format!("进程 {pid}")
                } else {
                    name.to_string()
                },
                memory_bytes,
                memory_percent: percent(memory_bytes, total_memory),
            })
        })
        .collect();
    processes.sort_by(|left, right| {
        right
            .memory_bytes
            .cmp(&left.memory_bytes)
            .then(left.name.cmp(&right.name))
    });
    processes.truncate(3);
    processes
}

fn round_rate(bytes: u64, elapsed_secs: f64) -> f64 {
    ((bytes as f64 / elapsed_secs.max(0.1)) * 10.0).round() / 10.0
}

fn percent(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        round_one(used as f64 / total as f64 * 100.0)
    }
}

fn round_one(value: f64) -> f64 {
    (value.clamp(0.0, 100.0) * 10.0).round() / 10.0
}

fn round_reading(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn sampler_state() -> &'static Mutex<Option<Sampler>> {
    static STATE: OnceLock<Mutex<Option<Sampler>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(None))
}

fn sampler_lock() -> MutexGuard<'static, Option<Sampler>> {
    sampler_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

static WINDOW_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn snapshot_now() -> Result<SystemSnapshot, String> {
    let mut state = sampler_lock();
    if state.is_none() {
        *state = Some(Sampler::new()?);
    }
    state
        .as_mut()
        .ok_or_else(|| "系统采样器初始化失败".to_string())?
        .snapshot()
}

/// 返回一次本机资源快照。窗口打开期间由前端定时调用。
///
/// 首次采样要建立 CPU 计数基线，放到阻塞线程池，避免让 WebView 的主线程等待。
#[tauri::command]
pub async fn system_info_snapshot() -> Result<SystemSnapshot, String> {
    if !WINDOW_ACTIVE.load(std::sync::atomic::Ordering::Acquire) {
        return Err("系统信息窗口已关闭".to_string());
    }
    tauri::async_runtime::spawn_blocking(|| {
        if !WINDOW_ACTIVE.load(std::sync::atomic::Ordering::Acquire) {
            return Err("系统信息窗口已关闭".to_string());
        }
        snapshot_now()
    })
    .await
    .map_err(|e| format!("系统信息采样任务失败：{e}"))?
}

/// 打开（或聚焦）系统信息窗口。
///
/// 关闭时释放 WebView 和按需创建的采样器。
pub fn ensure_window<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let _guard = window_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        if window.is_minimized().unwrap_or(false) {
            window.unminimize().map_err(|e| e.to_string())?;
        }
        window.show().map_err(|e| e.to_string())?;
        let _ = window.set_focus();
        return Ok(());
    }

    let window = tauri::WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/system-info".into()),
    )
    .title(WINDOW_TITLE)
    .inner_size(WINDOW_WIDTH, WINDOW_HEIGHT)
    .min_inner_size(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT)
    .resizable(true)
    .center()
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| format!("创建系统信息窗口失败：{e}"))?;

    WINDOW_ACTIVE.store(true, std::sync::atomic::Ordering::Release);
    window.on_window_event(|event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            WINDOW_ACTIVE.store(false, std::sync::atomic::Ordering::Release);
            tauri::async_runtime::spawn_blocking(|| {
                sampler_lock().take();
            });
        }
    });

    window.show().map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    Ok(())
}

fn window_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn open<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    ensure_window(app)?;
    Ok(format!("已打开「{WINDOW_TITLE}」"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_are_safe_and_rounded() {
        assert_eq!(percent(0, 0), 0.0);
        assert_eq!(percent(1, 3), 33.3);
        assert_eq!(percent(1, 1), 100.0);
        assert_eq!(percent(2, 1), 100.0, "异常输入也不能越过 100%");
    }

    #[test]
    fn battery_power_accepts_signed_direct_rate() {
        assert_eq!(normalize_battery_rate(69_700), Some(69.7));
        assert_eq!(normalize_battery_rate(-69_700), Some(69.7));
        assert_eq!(normalize_battery_rate(0), None);
        assert_eq!(normalize_battery_rate(i32::MIN), None);
        assert_eq!(normalize_battery_rate(300_001), None);
    }

    #[test]
    fn snapshot_contract_uses_camel_case() {
        let snapshot = SystemSnapshot {
            host_name: "pc".into(),
            os_name: "Windows".into(),
            os_version: "11".into(),
            kernel_version: "10.0".into(),
            architecture: "x86_64".into(),
            uptime_secs: 1,
            boot_time_secs: 2,
            sampled_at_ms: 3,
            cpu: CpuSnapshot {
                brand: "CPU".into(),
                vendor: "Vendor".into(),
                physical_cores: 4,
                logical_cores: 8,
                current_frequency_mhz: 3200,
                utility_percent: Some(18.5),
                busy_percent: 12.5,
                power_watts: Some(24.5),
                temperature_c: Some(48.0),
            },
            memory: MemorySnapshot {
                total_bytes: 100,
                used_bytes: 25,
                available_bytes: 75,
                usage_percent: 25.0,
                swap_total_bytes: 0,
                swap_used_bytes: 0,
            },
            memory_consumers: vec![MemoryProcessSnapshot {
                pid: 42,
                name: "process.exe".into(),
                memory_bytes: 512,
                memory_percent: 12.5,
            }],
            gpus: vec![GpuSnapshot {
                name: "GPU".into(),
                vendor: "Vendor".into(),
                driver_version: Some("1.0".into()),
                usage_percent: Some(20.0),
                total_memory_bytes: Some(1024),
                used_memory_bytes: Some(256),
                memory_usage_percent: Some(25.0),
                temperature_c: Some(62.0),
                power_watts: Some(45.5),
            }],
            battery: BatterySnapshot {
                present: true,
                charge_percent: Some(80),
                ac_online: Some(false),
                charging: Some(false),
                discharging: Some(true),
                power_watts: Some(12.5),
                estimated_secs: Some(3_600),
                health_percent: Some(91.0),
                design_capacity_mwh: Some(70_000),
                full_charge_capacity_mwh: Some(63_700),
                remaining_capacity_mwh: Some(50_000),
                max_capacity_mwh: Some(63_700),
            },
            networks: vec![NetworkSnapshot {
                name: "Wi-Fi".into(),
                ipv4: vec!["192.168.1.2".into()],
                receive_bytes_per_sec: 10.0,
                transmit_bytes_per_sec: 5.0,
                total_received_bytes: 100,
                total_transmitted_bytes: 50,
                link_speed_bps: Some(1_000_000_000),
            }],
            displays: vec![DisplaySnapshot {
                name: "Display".into(),
                device_id: "DISPLAY1".into(),
                primary: true,
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                scale_percent: 100,
                position_x: 0,
                position_y: 0,
                bits_per_pixel: 32,
                max_refresh_hz: Some(60),
                orientation: "landscape".into(),
                output_technology: Some("HDMI".into()),
                hdr_enabled: false,
                bits_per_color: Some(8),
                adapter_vendor: Some("Intel".into()),
            }],
            disks: Vec::new(),
            warnings: Vec::new(),
        };
        let json = serde_json::to_string(&snapshot).unwrap();
        assert!(json.contains("\"hostName\""));
        assert!(json.contains("\"usagePercent\""));
        assert!(json.contains("\"sampledAtMs\""));
        assert!(json.contains("\"utilityPercent\""));
        assert!(json.contains("\"currentFrequencyMhz\""));
        assert!(json.contains("\"powerWatts\""));
        assert!(json.contains("\"memoryConsumers\""));
        assert!(json.contains("\"estimatedSecs\""));
        assert!(json.contains("\"healthPercent\""));
        assert!(json.contains("\"driverVersion\""));
        assert!(json.contains("\"receiveBytesPerSec\""));
        assert!(json.contains("\"refreshHz\""));
        assert!(json.contains("\"bitsPerPixel\""));
        assert!(json.contains("\"hdrEnabled\""));
        assert!(json.contains("\"outputTechnology\""));
        assert!(json.contains("\"adapterVendor\""));
    }

    #[test]
    fn readings_above_100_are_not_clamped() {
        assert_eq!(round_reading(125.44), 125.4);
        assert_eq!(normalize_battery_rate(135_500), Some(135.5));
        assert_eq!(normalize_battery_rate(-240_200), Some(240.2));
    }

    #[test]
    fn sampler_returns_core_metrics() {
        let snapshot = snapshot_now().expect("本机资源采样不应失败");
        assert!(snapshot.memory.total_bytes > 0);
        assert!(!snapshot.cpu.brand.is_empty());
        eprintln!(
            "{}",
            serde_json::to_string_pretty(&snapshot).expect("快照应能序列化")
        );
    }
}
