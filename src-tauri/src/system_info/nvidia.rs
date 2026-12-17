//! NVIDIA 显卡遥测。
//!
//! G-Helper 使用 NVAPI 读取独显利用率，并通过 NVML 读取显存、温度和功耗。
//! Kitova 这里直接加载驱动提供的 `nvml.dll`，不启动 `nvidia-smi` 子进程，
//! 也不依赖固定安装目录。NVML 的 GPU / 显存利用率与 G-Helper 的 VRAM、
//! 温度、功耗口径一致；接口不可读时保留为未知，不把失败解释成 0%。

use std::ffi::{c_char, c_void, CStr};
use std::mem::size_of;
use std::ptr;

#[derive(Debug, Clone)]
pub struct GpuTelemetrySample {
    pub name: String,
    pub usage_percent: Option<f64>,
    pub total_memory_bytes: Option<u64>,
    pub used_memory_bytes: Option<u64>,
    pub temperature_c: Option<f64>,
    pub power_watts: Option<f64>,
}

pub fn find_gpu_sample<'a>(
    samples: &'a [GpuTelemetrySample],
    name: &str,
) -> Option<&'a GpuTelemetrySample> {
    let normalized = name.trim().to_ascii_lowercase();
    samples
        .iter()
        .find(|sample| sample.name.trim().eq_ignore_ascii_case(name.trim()))
        .or_else(|| {
            samples.iter().find(|sample| {
                let candidate = sample.name.to_ascii_lowercase();
                candidate.contains(&normalized) || normalized.contains(&candidate)
            })
        })
        .or_else(|| (samples.len() == 1 && normalized.contains("nvidia")).then(|| &samples[0]))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type NvmlInit = unsafe extern "C" fn() -> i32;
    type NvmlShutdown = unsafe extern "C" fn() -> i32;
    type NvmlCount = unsafe extern "C" fn(*mut u32) -> i32;
    type NvmlHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
    type NvmlName = unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> i32;
    type NvmlMemoryInfo = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32;
    type NvmlUtilization = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilizationRates) -> i32;
    type NvmlTemperature = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
    type NvmlPower = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;

    const NVML_SUCCESS: i32 = 0;
    const NVML_TEMPERATURE_GPU: u32 = 0;
    const MAX_DEVICES: u32 = 16;
    const MAX_NVIDIA_GPU_POWER_MW: u32 = 1_000_000;

    #[repr(C)]
    #[derive(Default)]
    struct NvmlMemory {
        total: u64,
        free: u64,
        used: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct NvmlUtilizationRates {
        gpu: u32,
        memory: u32,
    }

    pub struct NvidiaGpuSampler {
        module: HMODULE,
        shutdown: Option<NvmlShutdown>,
        count: NvmlCount,
        handle: NvmlHandle,
        name: NvmlName,
        memory_info: NvmlMemoryInfo,
        utilization: NvmlUtilization,
        temperature: Option<NvmlTemperature>,
        power: Option<NvmlPower>,
    }

    impl NvidiaGpuSampler {
        pub fn open() -> Option<Self> {
            let library_name = "nvml.dll\0".encode_utf16().collect::<Vec<_>>();
            let module = unsafe { LoadLibraryW(library_name.as_ptr()) };
            if module.is_null() {
                return None;
            }

            let (init, count, handle, name, memory_info, utilization) = unsafe {
                (
                    load_symbol::<NvmlInit>(module, b"nvmlInit_v2\0"),
                    load_symbol::<NvmlCount>(module, b"nvmlDeviceGetCount_v2\0"),
                    load_symbol::<NvmlHandle>(module, b"nvmlDeviceGetHandleByIndex_v2\0"),
                    load_symbol::<NvmlName>(module, b"nvmlDeviceGetName\0"),
                    load_symbol::<NvmlMemoryInfo>(module, b"nvmlDeviceGetMemoryInfo\0"),
                    load_symbol::<NvmlUtilization>(module, b"nvmlDeviceGetUtilizationRates\0"),
                )
            };

            let (
                Some(init),
                Some(count),
                Some(handle),
                Some(name),
                Some(memory_info),
                Some(utilization),
            ) = (init, count, handle, name, memory_info, utilization)
            else {
                unsafe { FreeLibrary(module) };
                return None;
            };
            if unsafe { init() } != NVML_SUCCESS {
                unsafe { FreeLibrary(module) };
                return None;
            }

            Some(Self {
                module,
                shutdown: unsafe { load_symbol(module, b"nvmlShutdown\0") },
                count,
                handle,
                name,
                memory_info,
                utilization,
                temperature: unsafe { load_symbol(module, b"nvmlDeviceGetTemperature\0") },
                power: unsafe { load_symbol(module, b"nvmlDeviceGetPowerUsage\0") },
            })
        }

        pub fn samples(&self) -> Vec<GpuTelemetrySample> {
            let mut count = 0;
            if unsafe { (self.count)(&mut count) } != NVML_SUCCESS {
                return Vec::new();
            }

            (0..count.min(MAX_DEVICES))
                .filter_map(|index| self.sample_device(index))
                .collect()
        }

        fn sample_device(&self, index: u32) -> Option<GpuTelemetrySample> {
            let mut device = ptr::null_mut();
            if unsafe { (self.handle)(index, &mut device) } != NVML_SUCCESS || device.is_null() {
                return None;
            }

            let mut name = [0 as c_char; 128];
            if unsafe { (self.name)(device, name.as_mut_ptr(), name.len() as u32) } != NVML_SUCCESS
            {
                return None;
            }
            name[name.len() - 1] = 0;
            let name = unsafe { CStr::from_ptr(name.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_string();
            if name.is_empty() {
                return None;
            }

            let mut memory = NvmlMemory::default();
            let memory = (unsafe { (self.memory_info)(device, &mut memory) } == NVML_SUCCESS)
                .then_some(memory)
                .filter(|memory| memory.total > 0)
                .map(|memory| (memory.total, memory.used.min(memory.total)));

            let mut utilization = NvmlUtilizationRates::default();
            let usage_percent = (unsafe { (self.utilization)(device, &mut utilization) }
                == NVML_SUCCESS)
                .then_some(f64::from(utilization.gpu))
                .filter(|value| (0.0..=100.0).contains(value));

            let temperature_c = self.temperature.and_then(|read| {
                let mut temperature = 0;
                (unsafe { read(device, NVML_TEMPERATURE_GPU, &mut temperature) } == NVML_SUCCESS)
                    .then_some(f64::from(temperature))
                    .filter(|value| *value > 0.0 && *value < 125.0)
            });
            let power_watts = self.power.and_then(|read| {
                let mut milliwatts = 0;
                (unsafe { read(device, &mut milliwatts) } == NVML_SUCCESS)
                    .then_some(milliwatts)
                    .filter(|value| *value <= MAX_NVIDIA_GPU_POWER_MW)
                    .map(|value| f64::from(value) / 1_000.0)
            });

            Some(GpuTelemetrySample {
                name,
                usage_percent,
                total_memory_bytes: memory.map(|(total, _)| total),
                used_memory_bytes: memory.map(|(_, used)| used),
                temperature_c,
                power_watts,
            })
        }
    }

    impl Drop for NvidiaGpuSampler {
        fn drop(&mut self) {
            if let Some(shutdown) = self.shutdown {
                unsafe { shutdown() };
            }
            unsafe { FreeLibrary(self.module) };
        }
    }

    unsafe fn load_symbol<T: Copy>(module: HMODULE, name: &'static [u8]) -> Option<T> {
        let address = unsafe { GetProcAddress(module, name.as_ptr()) }?;
        debug_assert_eq!(size_of::<T>(), size_of_val(&address));
        Some(unsafe { std::mem::transmute_copy(&address) })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::GpuTelemetrySample;

    pub struct NvidiaGpuSampler;

    impl NvidiaGpuSampler {
        pub fn open() -> Option<Self> {
            None
        }

        pub fn samples(&self) -> Vec<GpuTelemetrySample> {
            Vec::new()
        }
    }
}

pub use imp::NvidiaGpuSampler;

#[cfg(test)]
mod tests {
    use super::{find_gpu_sample, GpuTelemetrySample};

    fn sample(name: &str) -> GpuTelemetrySample {
        GpuTelemetrySample {
            name: name.into(),
            usage_percent: Some(50.0),
            total_memory_bytes: Some(8 * 1024 * 1024 * 1024),
            used_memory_bytes: Some(4 * 1024 * 1024 * 1024),
            temperature_c: Some(60.0),
            power_watts: Some(45.0),
        }
    }

    #[test]
    fn matches_nvidia_sample_by_exact_or_partial_name() {
        let samples = vec![sample("NVIDIA GeForce RTX 4070 Laptop GPU")];
        assert!(find_gpu_sample(&samples, "NVIDIA GeForce RTX 4070 Laptop GPU").is_some());
        assert!(find_gpu_sample(&samples, "RTX 4070 Laptop GPU").is_some());
        assert!(find_gpu_sample(&samples, "Intel Iris Xe").is_none());
    }

    #[test]
    fn single_nvidia_device_can_cover_sysinfo_name_differences() {
        let samples = vec![sample("NVIDIA GeForce RTX 4070 Laptop GPU")];
        assert_eq!(
            find_gpu_sample(&samples, "NVIDIA graphics adapter").map(|gpu| gpu.name.as_str()),
            Some("NVIDIA GeForce RTX 4070 Laptop GPU")
        );
    }
}
