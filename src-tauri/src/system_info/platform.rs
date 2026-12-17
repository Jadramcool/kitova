//! Windows 侧的电源与显示信息。
//!
//! 这些数据没有统一跨平台接口，集中在子模块里，避免污染资源采样主流程。

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::mem::size_of;
    use std::ptr;

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows_sys::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_ADAPTER_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_D_JPN,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SDI,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SDTVDONGLE, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SVIDEO,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EXTERNAL,
        DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DISPLAYCONFIG_TARGET_DEVICE_NAME, DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY,
        QDC_ONLY_ACTIVE_PATHS,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, GENERIC_READ,
        GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LPARAM, RECT,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW,
        DISPLAY_DEVICEW, DMDO_180, DMDO_270, DMDO_90, DMDO_DEFAULT, ENUM_CURRENT_SETTINGS, HDC,
        HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhGetFormattedCounterValue, PdhOpenQueryW, PdhRemoveCounter, PDH_FMT_COUNTERVALUE,
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    };
    use windows_sys::Win32::System::Power::{
        BatteryInformation, CallNtPowerInformation, GetSystemPowerStatus, BATTERY_INFORMATION,
        BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_WAIT_STATUS, GUID_DEVICE_BATTERY,
        IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG,
        SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    use super::super::{BatterySnapshot, DisplaySnapshot};

    const DISPLAY_CLASS_GUID: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    const BATTERY_FLAG_CHARGING: u8 = 0x08;
    const BATTERY_FLAG_NO_BATTERY: u8 = 0x80;
    const UNKNOWN_TIME: u32 = u32::MAX;
    const DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2: i32 = 15;
    const DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR: i32 = 2;

    #[derive(Debug, Clone, Default)]
    struct DisplayConfigDetails {
        friendly_name: Option<String>,
        output_technology: Option<String>,
        hdr_enabled: bool,
        bits_per_color: Option<u32>,
        adapter_vendor: Option<String>,
    }

    #[repr(C)]
    #[derive(Default)]
    struct AdvancedColorInfo2 {
        header: windows_sys::Win32::Devices::Display::DISPLAYCONFIG_DEVICE_INFO_HEADER,
        _flags: u32,
        _color_encoding: i32,
        bits_per_color_channel: u32,
        active_color_mode: i32,
    }

    #[derive(Debug, Clone)]
    pub struct BatteryInformationSample {
        pub design_capacity_mwh: Option<u64>,
        pub full_charge_capacity_mwh: Option<u64>,
        device_path: Vec<u16>,
    }

    struct BatteryDevice {
        handle: HANDLE,
        tag: u32,
    }

    impl Drop for BatteryDevice {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.handle) };
        }
    }

    pub struct CpuMetricSample {
        pub utility_percent: Option<f64>,
        pub current_frequency_mhz: Option<f64>,
        pub power_watts: Option<f64>,
        pub temperature_c: Option<f64>,
    }

    pub struct CpuMetricSampler {
        query: PDH_HQUERY,
        utility: Option<PDH_HCOUNTER>,
        frequency: Option<PDH_HCOUNTER>,
        power: Option<PDH_HCOUNTER>,
        temperature: Option<PDH_HCOUNTER>,
    }

    impl CpuMetricSampler {
        pub fn open() -> Option<Self> {
            let mut query = ptr::null_mut();
            if unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) } != ERROR_SUCCESS {
                return None;
            }
            let utility = add_counter(query, r"\Processor Information(_Total)\% Processor Utility");
            let frequency = add_counter(query, r"\Processor Information(_Total)\Actual Frequency");
            let power = add_counter(query, r"\Energy Meter(*)\Power");
            let temperature = add_counter(query, r"\Thermal Zone Information(*)\Temperature");
            unsafe { PdhCollectQueryData(query) };
            Some(Self {
                query,
                utility,
                frequency,
                power,
                temperature,
            })
        }

        pub fn sample(&mut self) -> CpuMetricSample {
            if unsafe { PdhCollectQueryData(self.query) } != ERROR_SUCCESS {
                return CpuMetricSample {
                    utility_percent: None,
                    current_frequency_mhz: None,
                    power_watts: None,
                    temperature_c: None,
                };
            }

            let utility_percent = self
                .utility
                .and_then(formatted_value)
                .filter(|value| *value >= 0.0 && *value <= 1_000.0);
            let current_frequency_mhz = self
                .frequency
                .and_then(formatted_value)
                .filter(|value| *value > 0.0 && *value < 20_000.0);
            let power_watts = self.power.and_then(formatted_items).and_then(|items| {
                items
                    .into_iter()
                    .find(|(name, _)| {
                        let name = name.to_ascii_lowercase();
                        name.contains("rapl_package") && name.ends_with("_pkg")
                    })
                    .map(|(_, milliwatts)| milliwatts / 1_000.0)
                    .filter(|watts| *watts >= 0.0 && *watts < 1_000.0)
            });
            let temperature_c = self
                .temperature
                .and_then(formatted_items)
                .and_then(|items| {
                    items
                        .into_iter()
                        .map(|(_, kelvin)| kelvin - 273.15)
                        .filter(|celsius| *celsius >= -20.0 && *celsius <= 150.0)
                        .max_by(f64::total_cmp)
                });

            CpuMetricSample {
                utility_percent,
                current_frequency_mhz,
                power_watts,
                temperature_c,
            }
        }
    }

    impl Drop for CpuMetricSampler {
        fn drop(&mut self) {
            for counter in [self.utility, self.frequency, self.power, self.temperature]
                .into_iter()
                .flatten()
            {
                unsafe { PdhRemoveCounter(counter) };
            }
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    pub fn battery_information() -> Option<BatteryInformationSample> {
        let devices = unsafe {
            SetupDiGetClassDevsW(
                &GUID_DEVICE_BATTERY,
                ptr::null(),
                ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };
        if devices == -1 || devices == 0 {
            return None;
        }

        let mut result = None;
        for index in 0..16u32 {
            let mut interface = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            let found = unsafe {
                SetupDiEnumDeviceInterfaces(
                    devices,
                    ptr::null(),
                    &GUID_DEVICE_BATTERY,
                    index,
                    &mut interface,
                )
            };
            if found == 0 {
                if std::io::Error::last_os_error()
                    .raw_os_error()
                    .is_some_and(|code| code as u32 == ERROR_NO_MORE_ITEMS)
                {
                    break;
                }
                continue;
            }

            let Some(path) = battery_device_path(devices, &interface) else {
                continue;
            };
            let Some(information) = query_battery_information(&path) else {
                continue;
            };
            result = Some(BatteryInformationSample {
                design_capacity_mwh: (information.DesignedCapacity > 0)
                    .then_some(u64::from(information.DesignedCapacity)),
                full_charge_capacity_mwh: (information.FullChargedCapacity > 0)
                    .then_some(u64::from(information.FullChargedCapacity)),
                device_path: path,
            });
            break;
        }
        unsafe { SetupDiDestroyDeviceInfoList(devices) };
        result
    }

    pub fn battery_status(
        information: Option<&BatteryInformationSample>,
        power_watts: Option<f64>,
    ) -> BatterySnapshot {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return BatterySnapshot::default();
        }

        let present =
            status.BatteryFlag != 255 && status.BatteryFlag & BATTERY_FLAG_NO_BATTERY == 0;
        let mut precise = SYSTEM_BATTERY_STATE::default();
        let precise_ok = unsafe {
            CallNtPowerInformation(
                windows_sys::Win32::System::Power::SystemBatteryState,
                ptr::null(),
                0,
                &mut precise as *mut SYSTEM_BATTERY_STATE as *mut _,
                size_of::<SYSTEM_BATTERY_STATE>() as u32,
            )
        } == 0;
        let precise = precise_ok.then_some(precise);
        let ac_online = match status.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let charging = present.then_some(
            status.BatteryFlag & BATTERY_FLAG_CHARGING != 0
                || precise.is_some_and(|state| state.Charging),
        );
        let discharging = present.then_some(match precise {
            Some(state) => state.Discharging && !state.Charging && !state.AcOnLine,
            None => ac_online == Some(false) && charging == Some(false),
        });
        let estimated_secs = precise.and_then(|state| {
            let windows_estimate = (discharging == Some(true)
                && state.EstimatedTime > 0
                && state.EstimatedTime != UNKNOWN_TIME)
                .then_some(u64::from(state.EstimatedTime));
            windows_estimate.or_else(|| {
                let capacity_mwh = if charging == Some(true) {
                    state.MaxCapacity.saturating_sub(state.RemainingCapacity)
                } else if discharging == Some(true) {
                    state.RemainingCapacity
                } else {
                    0
                };
                power_watts
                    .filter(|watts| *watts > 0.0)
                    .map(|watts| (f64::from(capacity_mwh) * 3.6 / watts).ceil() as u64)
            })
        });
        let design_capacity_mwh = information.and_then(|value| value.design_capacity_mwh);
        let full_charge_capacity_mwh = information
            .and_then(|value| value.full_charge_capacity_mwh)
            .or_else(|| {
                precise
                    .map(|state| u64::from(state.MaxCapacity))
                    .filter(|value| *value > 0)
            });
        let health_percent = design_capacity_mwh
            .zip(full_charge_capacity_mwh)
            .map(|(design, full)| super::super::round_reading(full as f64 / design as f64 * 100.0))
            .filter(|value| *value > 0.0 && *value <= 150.0);
        let charge_percent = (present && status.BatteryLifePercent <= 100)
            .then_some(status.BatteryLifePercent)
            .or_else(|| {
                precise.filter(|state| state.MaxCapacity > 0).map(|state| {
                    ((u64::from(state.RemainingCapacity) * 100) / u64::from(state.MaxCapacity))
                        .min(100) as u8
                })
            });
        let remaining_capacity_mwh = precise
            .map(|state| u64::from(state.RemainingCapacity))
            .filter(|value| *value > 0);
        let max_capacity_mwh = precise
            .map(|state| u64::from(state.MaxCapacity))
            .filter(|value| *value > 0);
        BatterySnapshot {
            present,
            charge_percent,
            ac_online,
            charging,
            discharging,
            power_watts,
            estimated_secs,
            health_percent,
            design_capacity_mwh,
            full_charge_capacity_mwh,
            remaining_capacity_mwh,
            max_capacity_mwh,
        }
    }

    fn battery_device_path(
        devices: HDEVINFO,
        interface: &SP_DEVICE_INTERFACE_DATA,
    ) -> Option<Vec<u16>> {
        let mut required_size = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                devices,
                interface,
                ptr::null_mut(),
                0,
                &mut required_size,
                ptr::null_mut(),
            );
        }
        if required_size < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 {
            return None;
        }

        let offset = std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
        if (required_size as usize) <= offset {
            return None;
        }
        let mut buffer = vec![0u32; (required_size as usize).div_ceil(size_of::<u32>())];
        let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        unsafe {
            (*detail).cbSize = if size_of::<usize>() == 8 { 8 } else { 6 };
        }
        let ok = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                devices,
                interface,
                detail,
                required_size,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }

        let path = unsafe { (*detail).DevicePath.as_ptr() };
        let max_u16 = (required_size as usize - offset) / size_of::<u16>();
        let mut length = 0usize;
        while length < max_u16 && unsafe { *path.add(length) } != 0 {
            length += 1;
        }
        if length == 0 {
            return None;
        }
        let mut result = unsafe { std::slice::from_raw_parts(path, length) }.to_vec();
        result.push(0);
        Some(result)
    }

    fn open_battery_device(path: &[u16]) -> Option<BatteryDevice> {
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }

        let timeout = 0u32;
        let mut tag = 0u32;
        let mut returned = 0u32;
        let tag_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_TAG,
                &timeout as *const u32 as *const _,
                size_of::<u32>() as u32,
                &mut tag as *mut u32 as *mut _,
                size_of::<u32>() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if tag_ok == 0 || tag == 0 {
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some(BatteryDevice { handle, tag })
    }

    fn query_battery_information(path: &[u16]) -> Option<BATTERY_INFORMATION> {
        let device = open_battery_device(path)?;
        let query = BATTERY_QUERY_INFORMATION {
            BatteryTag: device.tag,
            InformationLevel: BatteryInformation,
            AtRate: 0,
        };
        let mut information = BATTERY_INFORMATION::default();
        let mut returned = 0u32;
        let information_ok = unsafe {
            DeviceIoControl(
                device.handle,
                IOCTL_BATTERY_QUERY_INFORMATION,
                &query as *const BATTERY_QUERY_INFORMATION as *const _,
                size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                &mut information as *mut BATTERY_INFORMATION as *mut _,
                size_of::<BATTERY_INFORMATION>() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        (information_ok != 0).then_some(information)
    }

    pub fn battery_rate_milliwatts(information: &BatteryInformationSample) -> Option<i32> {
        let device = open_battery_device(&information.device_path)?;
        let wait_status = BATTERY_WAIT_STATUS {
            BatteryTag: device.tag,
            ..Default::default()
        };
        let mut status = BATTERY_STATUS::default();
        let mut returned = 0u32;
        let status_ok = unsafe {
            DeviceIoControl(
                device.handle,
                IOCTL_BATTERY_QUERY_STATUS,
                &wait_status as *const BATTERY_WAIT_STATUS as *const _,
                size_of::<BATTERY_WAIT_STATUS>() as u32,
                &mut status as *mut BATTERY_STATUS as *mut _,
                size_of::<BATTERY_STATUS>() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        (status_ok != 0).then_some(status.Rate)
    }

    pub fn display_snapshots() -> Result<Vec<DisplaySnapshot>, String> {
        let mut handles: Vec<HMONITOR> = Vec::new();
        let enumerated = unsafe {
            EnumDisplayMonitors(
                ptr::null_mut(),
                ptr::null(),
                Some(collect_monitor),
                &mut handles as *mut Vec<HMONITOR> as LPARAM,
            )
        };
        if enumerated == 0 {
            return Err("枚举显示器失败".into());
        }

        let config_details = display_config_details();
        let mut displays = Vec::new();
        for handle in handles {
            let Some(display) = display_snapshot(handle, displays.len() + 1, &config_details)
            else {
                continue;
            };
            displays.push(display);
        }
        displays.sort_by_key(|display| (!display.primary, display.position_x, display.position_y));
        Ok(displays)
    }

    pub fn gpu_drivers() -> HashMap<String, String> {
        let mut drivers = HashMap::new();
        let Ok(class) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(DISPLAY_CLASS_GUID) else {
            return drivers;
        };
        for key_name in class.enum_keys().flatten() {
            let Ok(device) = class.open_subkey(key_name) else {
                continue;
            };
            let Ok(description) = device.get_value::<String, _>("DriverDesc") else {
                continue;
            };
            let Ok(version) = device.get_value::<String, _>("DriverVersion") else {
                continue;
            };
            drivers.insert(normalize_name(&description), version);
        }
        drivers
    }

    unsafe extern "system" fn collect_monitor(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        let handles = unsafe { &mut *(data as *mut Vec<HMONITOR>) };
        handles.push(monitor);
        1
    }

    fn display_snapshot(
        monitor: HMONITOR,
        index: usize,
        config_details: &HashMap<String, DisplayConfigDetails>,
    ) -> Option<DisplaySnapshot> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let info_ok = unsafe {
            GetMonitorInfoW(
                monitor,
                &mut info as *mut MONITORINFOEXW as *mut MONITORINFO,
            )
        };
        if info_ok == 0 {
            return None;
        }

        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let mode_ok = unsafe {
            EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
        };
        if mode_ok == 0 {
            return None;
        }

        let (mut dpi_x, mut dpi_y) = (96, 96);
        let dpi_ok =
            unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        if dpi_ok != 0 || dpi_x == 0 {
            dpi_x = 96;
        }

        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let has_device =
            unsafe { EnumDisplayDevicesW(info.szDevice.as_ptr(), 0, &mut device, 0) } != 0;
        let adapter_name = if has_device {
            utf16_string(&device.DeviceString)
        } else {
            String::new()
        };
        let device_id = utf16_string(&info.szDevice);
        let details = config_details.get(&device_id);
        let name = details
            .and_then(|details| details.friendly_name.clone())
            .filter(|name| {
                let name = name.trim();
                !name.is_empty() && !name.eq_ignore_ascii_case("non-pnp")
            })
            .unwrap_or_else(|| {
                if adapter_name.is_empty() {
                    format!("显示器 {index}")
                } else {
                    adapter_name
                }
            });
        let max_refresh_hz = max_refresh_hz(&info.szDevice, &mode);
        let orientation = unsafe { mode.Anonymous1.Anonymous2.dmDisplayOrientation };

        Some(DisplaySnapshot {
            name,
            device_id,
            primary: info.monitorInfo.dwFlags & 1 != 0,
            width: mode.dmPelsWidth,
            height: mode.dmPelsHeight,
            refresh_hz: mode.dmDisplayFrequency,
            scale_percent: ((f64::from(dpi_x) / 96.0) * 100.0).round() as u32,
            position_x: info.monitorInfo.rcMonitor.left,
            position_y: info.monitorInfo.rcMonitor.top,
            bits_per_pixel: mode.dmBitsPerPel,
            max_refresh_hz: (max_refresh_hz > 0).then_some(max_refresh_hz),
            orientation: orientation_label(orientation).to_string(),
            output_technology: details.and_then(|details| details.output_technology.clone()),
            hdr_enabled: details.is_some_and(|details| details.hdr_enabled),
            bits_per_color: details.and_then(|details| details.bits_per_color),
            adapter_vendor: details.and_then(|details| details.adapter_vendor.clone()),
        })
    }

    type RefreshCacheKey = (String, u32, u32, u32);

    fn max_refresh_hz(device_name: &[u16], current: &DEVMODEW) -> u32 {
        static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<RefreshCacheKey, u32>>> =
            std::sync::OnceLock::new();
        let len = device_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(device_name.len());
        let key: RefreshCacheKey = (
            String::from_utf16_lossy(&device_name[..len]),
            current.dmPelsWidth,
            current.dmPelsHeight,
            current.dmBitsPerPel,
        );
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        if let Some(&cached) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return cached;
        }
        let mut maximum = current.dmDisplayFrequency;
        let mut index = 0u32;
        while index < 2048 {
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if unsafe { EnumDisplaySettingsW(device_name.as_ptr(), index, &mut mode) } == 0 {
                break;
            }
            if mode.dmPelsWidth == current.dmPelsWidth
                && mode.dmPelsHeight == current.dmPelsHeight
                && mode.dmBitsPerPel == current.dmBitsPerPel
                && mode.dmDisplayFrequency > maximum
            {
                maximum = mode.dmDisplayFrequency;
            }
            index += 1;
        }
        cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, maximum);
        maximum
    }

    fn orientation_label(orientation: u32) -> &'static str {
        match orientation {
            DMDO_90 => "portrait",
            DMDO_180 => "landscapeFlipped",
            DMDO_270 => "portraitFlipped",
            DMDO_DEFAULT => "landscape",
            _ => "landscape",
        }
    }

    fn display_config_details() -> HashMap<String, DisplayConfigDetails> {
        let Some(paths) = active_display_paths() else {
            return HashMap::new();
        };
        let mut result = HashMap::new();

        for path in paths {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
                continue;
            }
            let device_id = utf16_string(&source.viewGdiDeviceName);
            if device_id.is_empty() {
                continue;
            }

            let mut details = DisplayConfigDetails {
                output_technology: output_technology_label(path.targetInfo.outputTechnology)
                    .map(ToOwned::to_owned),
                ..Default::default()
            };

            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0 {
                let friendly_name = utf16_string(&target.monitorFriendlyDeviceName);
                if !friendly_name.trim().is_empty() {
                    details.friendly_name = Some(friendly_name);
                }
                details.output_technology =
                    output_technology_label(target.outputTechnology).map(ToOwned::to_owned);
            }

            let mut advanced_color = AdvancedColorInfo2::default();
            advanced_color.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2;
            advanced_color.header.size = size_of::<AdvancedColorInfo2>() as u32;
            advanced_color.header.adapterId = path.targetInfo.adapterId;
            advanced_color.header.id = path.targetInfo.id;
            if unsafe { DisplayConfigGetDeviceInfo(&mut advanced_color.header) } == 0 {
                details.hdr_enabled =
                    advanced_color.active_color_mode == DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR;
                details.bits_per_color = (advanced_color.bits_per_color_channel > 0)
                    .then_some(advanced_color.bits_per_color_channel);
            }

            let mut adapter = DISPLAYCONFIG_ADAPTER_NAME::default();
            adapter.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME;
            adapter.header.size = size_of::<DISPLAYCONFIG_ADAPTER_NAME>() as u32;
            adapter.header.adapterId = path.targetInfo.adapterId;
            if unsafe { DisplayConfigGetDeviceInfo(&mut adapter.header) } == 0 {
                let path = utf16_string(&adapter.adapterDevicePath);
                details.adapter_vendor = adapter_vendor_from_path(&path);
            }

            result.insert(device_id, details);
        }
        result
    }

    fn active_display_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
        for _ in 0..2 {
            let mut path_count = 0u32;
            let mut mode_count = 0u32;
            let buffer_status = unsafe {
                GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
            };
            if buffer_status != ERROR_SUCCESS {
                return None;
            }
            if path_count == 0 {
                return Some(Vec::new());
            }

            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            let status = unsafe {
                QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut path_count,
                    paths.as_mut_ptr(),
                    &mut mode_count,
                    modes.as_mut_ptr(),
                    ptr::null_mut(),
                )
            };
            if status == ERROR_SUCCESS {
                paths.truncate(path_count as usize);
                return Some(paths);
            }
            if status != ERROR_INSUFFICIENT_BUFFER {
                return None;
            }
        }
        None
    }

    fn output_technology_label(
        technology: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY,
    ) -> Option<&'static str> {
        match technology {
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED => Some("eDP"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL => Some("DisplayPort"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL => Some("USB-C / DP"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI => Some("HDMI"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI => Some("DVI"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 => Some("VGA"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS => Some("LVDS"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EXTERNAL => Some("UDI"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST => Some("Miracast"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED => Some("无线/间接输出"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL => Some("虚拟显示"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SDI => Some("SDI"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SDTVDONGLE => Some("SDTV"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO => Some("分量视频"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO => Some("复合视频"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SVIDEO => Some("S-Video"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_D_JPN => Some("D-Terminal"),
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER => None,
            _ => None,
        }
    }

    fn adapter_vendor_from_path(path: &str) -> Option<String> {
        let path = path.to_ascii_uppercase();
        if path.contains("VEN_10DE") {
            Some("NVIDIA".to_string())
        } else if path.contains("VEN_8086") {
            Some("Intel".to_string())
        } else if path.contains("VEN_1002") {
            Some("AMD".to_string())
        } else {
            None
        }
    }

    fn add_counter(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
        let path = path
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let mut counter = ptr::null_mut();
        (unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) } == ERROR_SUCCESS)
            .then_some(counter)
    }

    fn formatted_value(counter: PDH_HCOUNTER) -> Option<f64> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        let status = unsafe {
            PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, ptr::null_mut(), &mut value)
        };
        (status == ERROR_SUCCESS && value.CStatus == ERROR_SUCCESS)
            .then_some(unsafe { value.Anonymous.doubleValue })
    }

    fn formatted_items(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        let mut buffer_size = 0u32;
        let mut item_count = 0u32;
        unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                ptr::null_mut(),
            );
        }
        if buffer_size == 0 || item_count == 0 {
            return None;
        }

        let item_size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let word_size = size_of::<u64>();
        let mut buffer = vec![0u64; (buffer_size as usize).div_ceil(word_size)];
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                buffer.as_mut_ptr().cast(),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }

        let item_count = item_count as usize;
        if item_count.saturating_mul(item_size) > buffer.len().saturating_mul(word_size) {
            return None;
        }
        let items = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
                item_count,
            )
        };
        Some(
            items
                .iter()
                .filter(|item| item.FmtValue.CStatus == ERROR_SUCCESS)
                .map(|item| {
                    let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                    (wide_ptr_string(item.szName), value)
                })
                .collect(),
        )
    }

    fn wide_ptr_string(value: *const u16) -> String {
        if value.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while len < 1024 && unsafe { *value.add(len) } != 0 {
            len += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(value, len) })
    }

    fn utf16_string(value: &[u16]) -> String {
        let len = value.iter().position(|ch| *ch == 0).unwrap_or(value.len());
        String::from_utf16_lossy(&value[..len]).trim().to_string()
    }

    fn normalize_name(name: &str) -> String {
        name.trim().to_lowercase()
    }

    pub fn find_driver<'a>(drivers: &'a HashMap<String, String>, model: &str) -> Option<&'a str> {
        let model = normalize_name(model);
        drivers.get(&model).map(String::as_str).or_else(|| {
            drivers.iter().find_map(|(name, version)| {
                (name.contains(&model) || model.contains(name)).then_some(version.as_str())
            })
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn maps_output_technology_and_adapter_vendor() {
            assert_eq!(
                output_technology_label(DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI),
                Some("HDMI")
            );
            assert_eq!(
                output_technology_label(DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL),
                Some("DisplayPort")
            );
            assert_eq!(
                adapter_vendor_from_path(r"\\?\PCI#VEN_10DE&DEV_2860"),
                Some("NVIDIA".to_string())
            );
            assert_eq!(
                adapter_vendor_from_path(r"\\?\PCI#VEN_8086&DEV_A7A0"),
                Some("Intel".to_string())
            );
        }

        #[test]
        fn maps_display_orientation() {
            assert_eq!(orientation_label(DMDO_DEFAULT), "landscape");
            assert_eq!(orientation_label(DMDO_90), "portrait");
            assert_eq!(orientation_label(DMDO_180), "landscapeFlipped");
            assert_eq!(orientation_label(DMDO_270), "portraitFlipped");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::collections::HashMap;

    use super::super::{BatterySnapshot, DisplaySnapshot};

    #[derive(Debug, Clone, Copy)]
    pub struct BatteryInformationSample {
        pub design_capacity_mwh: Option<u64>,
        pub full_charge_capacity_mwh: Option<u64>,
    }

    pub struct CpuMetricSample {
        pub utility_percent: Option<f64>,
        pub current_frequency_mhz: Option<f64>,
        pub power_watts: Option<f64>,
        pub temperature_c: Option<f64>,
    }

    pub struct CpuMetricSampler;

    impl CpuMetricSampler {
        pub fn open() -> Option<Self> {
            None
        }

        pub fn sample(&mut self) -> CpuMetricSample {
            CpuMetricSample {
                utility_percent: None,
                current_frequency_mhz: None,
                power_watts: None,
                temperature_c: None,
            }
        }
    }

    pub fn battery_information() -> Option<BatteryInformationSample> {
        None
    }

    pub fn battery_rate_milliwatts(_information: &BatteryInformationSample) -> Option<i32> {
        None
    }

    pub fn battery_status(
        _information: Option<&BatteryInformationSample>,
        _power_watts: Option<f64>,
    ) -> BatterySnapshot {
        BatterySnapshot::default()
    }

    pub fn display_snapshots() -> Result<Vec<DisplaySnapshot>, String> {
        Ok(Vec::new())
    }

    pub fn gpu_drivers() -> HashMap<String, String> {
        HashMap::new()
    }

    pub fn find_driver<'a>(_drivers: &'a HashMap<String, String>, _model: &str) -> Option<&'a str> {
        None
    }
}

pub use imp::{
    battery_information, battery_rate_milliwatts, battery_status, display_snapshots, find_driver,
    gpu_drivers, BatteryInformationSample, CpuMetricSample, CpuMetricSampler,
};
