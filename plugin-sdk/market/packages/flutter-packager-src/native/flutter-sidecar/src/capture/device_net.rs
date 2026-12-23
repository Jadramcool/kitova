//! Android 设备网络编排：adb reverse、全局代理、Root 探测、系统 CA（含 Android 14+ APEX）、iptables 透明重定向与异常残留自愈。

use crate::adb::{self, AdbTool};
use crate::capture::ca::capture_data_dir;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const TRANSPARENT_CHAIN: &str = "kitova_cap_redir";
pub const SYSTEM_CACERTS: &str = "/system/etc/security/cacerts";
pub const APEX_CACERTS: &str = "/apex/com.android.conscrypt/cacerts";
pub const DEVICE_USER_CERT_PATH: &str = "/sdcard/Download/kitova-ca.cer";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirtyDeviceEntry {
    pub serial: String,
    pub proxy_port: u16,
    pub bridge_port: Option<u16>,
    pub chain_name: String,
    pub proxy_set: bool,
    pub modified_at_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureDeviceItem {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub network: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectDeviceResult {
    pub ok: bool,
    pub address: String,
    pub message: String,
    pub output: String,
    pub devices: Vec<CaptureDeviceItem>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProbeResult {
    pub serial: String,
    pub brand: String,
    pub model: String,
    pub release: String,
    pub sdk: u32,
    pub root_mode: String, // "adbd" | "su" | ""
    pub root_message: String,
    pub has_apex_cacerts: bool,
    pub has_system_cert: bool,
    pub current_proxy: String,
    pub has_transparent_chain: bool,
    pub active_reverses: Vec<u16>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub ok: bool,
    pub cleared_proxy: bool,
    pub removed_reverses: Vec<u16>,
    pub dropped_chain: bool,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertPushResult {
    pub ok: bool,
    pub mode: String, // "system-apex" | "system" | "user-file" | "failed"
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectHooksStatus {
    pub project_path: String,
    pub has_network_security_config: bool,
    pub has_debug_manifest_attr: bool,
    pub has_dart_proxy_hook: bool,
    pub config_path: Option<String>,
}

// ---------------------------------------------------------------------------
// 持久化残留记录（capture-dirty.json）
// ---------------------------------------------------------------------------

pub fn dirty_file_path() -> PathBuf {
    capture_data_dir().join("capture-dirty.json")
}

pub fn diag_log_path() -> PathBuf {
    capture_data_dir().join("cert-install.log")
}

pub fn load_dirty_entries() -> Vec<DirtyDeviceEntry> {
    load_dirty_entries_from(&dirty_file_path())
}

pub fn load_dirty_entries_from(path: &Path) -> Vec<DirtyDeviceEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<DirtyDeviceEntry>>(&raw).unwrap_or_default()
}

pub fn save_dirty_entry(entry: DirtyDeviceEntry) -> Result<(), String> {
    save_dirty_entry_at(&dirty_file_path(), entry)
}

pub fn save_dirty_entry_at(path: &Path, entry: DirtyDeviceEntry) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建抓包数据目录失败：{e}"))?;
    }
    let mut list = load_dirty_entries_from(path);
    list.retain(|item| item.serial != entry.serial);
    list.push(entry);
    let text =
        serde_json::to_string_pretty(&list).map_err(|e| format!("序列化代理残留记录失败：{e}"))?;
    fs::write(path, text).map_err(|e| format!("写入代理残留记录失败：{e}"))
}

pub fn remove_dirty_entry(serial: &str) {
    remove_dirty_entry_at(&dirty_file_path(), serial);
}

pub fn remove_dirty_entry_at(path: &Path, serial: &str) {
    let mut list = load_dirty_entries_from(path);
    let before = list.len();
    list.retain(|item| item.serial != serial);
    if list.len() == before {
        return;
    }
    if list.is_empty() {
        let _ = fs::remove_file(path);
    } else if let Ok(text) = serde_json::to_string_pretty(&list) {
        let _ = fs::write(path, text);
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn append_cert_diag(serial: &str, ok: bool, detail: &str) {
    let path = diag_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = now_ms() / 1000;
        let status = if ok { "OK" } else { "FAIL" };
        let _ = writeln!(file, "[{ts}] {status} serial={serial} | {detail}");
    }
}

pub fn read_diag_log_tail(max_lines: usize) -> String {
    let Ok(text) = fs::read_to_string(diag_log_path()) else {
        return String::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

// ---------------------------------------------------------------------------
// 纯函数辅助（便于单元测试）
// ---------------------------------------------------------------------------

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn has_root_uid(output: &str) -> bool {
    output.contains("uid=0")
}

pub fn ls_shows_cert(output: &str, hash: &str) -> bool {
    if hash.is_empty()
        || output.trim().is_empty()
        || output.contains("No such file")
        || output.contains("No such directory")
        || output.contains("Permission denied")
    {
        return false;
    }
    output.contains(hash)
}

pub fn parse_device_props(output: &str) -> (String, String, String, u32) {
    let lines: Vec<&str> = output.lines().map(str::trim).collect();
    let brand = lines.first().copied().unwrap_or_default().to_string();
    let model = lines.get(1).copied().unwrap_or_default().to_string();
    let release = lines.get(2).copied().unwrap_or_default().to_string();
    let sdk = lines
        .get(3)
        .and_then(|s| {
            s.chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .ok()
        })
        .unwrap_or(0);
    (brand, model, release, sdk)
}

pub fn parse_reverse_ports(output: &str) -> Vec<u16> {
    let mut ports = Vec::new();
    for line in output.lines() {
        for token in line.split_whitespace() {
            if let Some(port_str) = token.strip_prefix("tcp:") {
                if let Ok(port) = port_str.parse::<u16>() {
                    if !ports.contains(&port) {
                        ports.push(port);
                    }
                    break;
                }
            }
        }
    }
    ports
}

pub fn build_transparent_commands(redirect_port: u16, ports: &[u16]) -> Vec<String> {
    let c = TRANSPARENT_CHAIN;
    let mut cmds = vec![
        format!("iptables -t nat -N {c} 2>/dev/null || true"),
        format!("iptables -t nat -F {c}"),
        format!("iptables -t nat -A {c} -d 127.0.0.0/8 -j RETURN"),
    ];
    for p in ports {
        cmds.push(format!(
            "iptables -t nat -A {c} -p tcp --dport {p} -j REDIRECT --to-ports {redirect_port}"
        ));
    }
    cmds.push(format!(
        "iptables -t nat -C OUTPUT -j {c} 2>/dev/null || iptables -t nat -I OUTPUT 1 -j {c}"
    ));
    cmds
}

pub fn build_drop_chain_command() -> String {
    let c = TRANSPARENT_CHAIN;
    format!(
        "while iptables -t nat -D OUTPUT -j {c} 2>/dev/null; do :; done; \
         iptables -t nat -F {c} 2>/dev/null; \
         iptables -t nat -X {c} 2>/dev/null; true"
    )
}

pub fn build_cert_overlay_inner_command(target_dir: &str, work_dir: &str) -> String {
    format!(
        "mount -t tmpfs tmpfs {target_dir} && cp {work_dir}/* {target_dir}/ && \
         chmod 644 {target_dir}/* && chown root:root {target_dir}/*; \
         chcon u:object_r:system_file:s0 {target_dir}/* 2>/dev/null; true"
    )
}

pub fn compact_text(raw: &str, limit: usize) -> String {
    let joined = raw
        .replace('\r', "")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if joined.chars().count() <= limit {
        joined
    } else {
        let mut s: String = joined.chars().take(limit.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

// ---------------------------------------------------------------------------
// ADB 执行封装
// ---------------------------------------------------------------------------

pub fn resolve_adb() -> Result<AdbTool, String> {
    adb::resolve_adb_global().ok_or_else(|| {
        "未找到可用的 adb 工具，请设置 ADB / ANDROID_SDK_ROOT 环境变量或安装 Android platform-tools。"
            .to_string()
    })
}

pub fn list_devices() -> Result<Vec<CaptureDeviceItem>, String> {
    let adb = resolve_adb()?;
    list_devices_with(&adb)
}

pub fn list_devices_with(adb: &AdbTool) -> Result<Vec<CaptureDeviceItem>, String> {
    let output = adb::run_adb(adb, &["devices", "-l"])?;
    let text = adb::output_text(&output);
    let devices = adb::parse_devices(&text)
        .into_iter()
        .map(|d| CaptureDeviceItem {
            model: d
                .model
                .or(d.device)
                .or(d.product)
                .unwrap_or_else(|| d.serial.clone()),
            serial: d.serial,
            state: d.state,
            network: d.network,
        })
        .collect();
    Ok(devices)
}

pub fn classify_connect_message(address: &str, raw_output: &str) -> Result<String, String> {
    let text = raw_output.trim();
    let lower = text.to_ascii_lowercase();
    if lower.contains("already connected to") {
        return Ok(format!("已连接 {address}"));
    }
    if lower.contains("connected to") {
        return Ok(format!("已连接 {address}"));
    }
    if text.is_empty() {
        return Err(format!("ADB 连接 {address} 未返回结果"));
    }
    Err(format!("连接 {address} 失败：{text}"))
}

pub fn connect_device(address: &str) -> Result<ConnectDeviceResult, String> {
    let addr = address.trim();
    adb::validate_endpoint(addr)?;
    let adb = resolve_adb()?;
    let result = adb::run_adb_timeout(&adb, &["connect", addr], std::time::Duration::from_secs(6))?;
    let output = adb::action_output("ADB 连接", &result)?;
    let message = classify_connect_message(addr, &output)?;
    std::thread::sleep(std::time::Duration::from_millis(180));
    let devices = list_devices_with(&adb)?;
    Ok(ConnectDeviceResult {
        ok: true,
        address: addr.to_string(),
        message,
        output,
        devices,
    })
}

fn shell(
    adb: &AdbTool,
    serial: &str,
    cmd: &str,
    root_mode: &str,
) -> Result<(bool, String), String> {
    adb::validate_device_serial(serial)?;
    let wrapped = if root_mode == "su" {
        format!("su -c {}", shell_quote(cmd))
    } else {
        cmd.to_string()
    };
    let output = adb::run_adb(adb, &["-s", serial, "shell", &wrapped])?;
    let text = adb::output_text(&output);
    Ok((output.status.success(), text))
}

pub fn probe_root(adb: &AdbTool, serial: &str, try_adb_root: bool) -> (String, String) {
    if let Ok((_, out)) = shell(adb, serial, "id", "") {
        if has_root_uid(&out) {
            return ("adbd".to_string(), "adbd 已具有 root 权限".to_string());
        }
    }
    if try_adb_root {
        if let Ok(output) = adb::run_adb(adb, &["-s", serial, "root"]) {
            let txt = adb::output_text(&output);
            if output.status.success()
                && (txt.contains("restarting adbd as root")
                    || txt.contains("already running as root"))
            {
                std::thread::sleep(std::time::Duration::from_millis(900));
                let _ = adb::run_adb(adb, &["-s", serial, "wait-for-device"]);
                std::thread::sleep(std::time::Duration::from_millis(500));
                if let Ok((_, out)) = shell(adb, serial, "id", "") {
                    if has_root_uid(&out) {
                        return ("adbd".to_string(), "adb root 成功".to_string());
                    }
                }
            }
        }
    }
    if let Ok((_, out)) = shell(adb, serial, "su -c id", "") {
        if has_root_uid(&out) {
            return ("su".to_string(), "检测到 su root 可用".to_string());
        }
    }
    (
        String::new(),
        "未获取到 root 权限（未 Root 零售机属正常现象，将使用 USB 代理模式）".to_string(),
    )
}

pub fn probe_device(
    adb: &AdbTool,
    serial: &str,
    cert_hash: &str,
) -> Result<DeviceProbeResult, String> {
    adb::validate_device_serial(serial)?;
    let (_, props_out) = shell(
        adb,
        serial,
        "getprop ro.product.brand; getprop ro.product.model; getprop ro.build.version.release; getprop ro.build.version.sdk",
        "",
    )?;
    let (brand, model, release, sdk) = parse_device_props(&props_out);
    let (root_mode, root_message) = probe_root(adb, serial, false);

    let has_apex = shell(
        adb,
        serial,
        "ls /apex/com.android.conscrypt 2>/dev/null",
        "",
    )
    .map(|(_, out)| out.contains("cacerts"))
    .unwrap_or(false);

    let has_system_cert = if cert_hash.is_empty() {
        false
    } else {
        let dir = if has_apex {
            APEX_CACERTS
        } else {
            SYSTEM_CACERTS
        };
        let cmd = format!("ls {dir}/{cert_hash}.0 2>/dev/null");
        shell(adb, serial, &cmd, &root_mode)
            .map(|(_, out)| ls_shows_cert(&out, cert_hash))
            .unwrap_or(false)
    };

    let current_proxy = shell(adb, serial, "settings get global http_proxy", "")
        .map(|(_, out)| {
            let trimmed = out.trim();
            if trimmed.is_empty() || trimmed == "null" || trimmed == ":0" {
                String::new()
            } else {
                trimmed.to_string()
            }
        })
        .unwrap_or_default();

    let has_transparent_chain = if !root_mode.is_empty() {
        shell(
            adb,
            serial,
            "iptables -t nat -L OUTPUT -n 2>/dev/null",
            &root_mode,
        )
        .map(|(_, out)| out.contains(TRANSPARENT_CHAIN))
        .unwrap_or(false)
    } else {
        false
    };

    let active_reverses = adb::run_adb(adb, &["-s", serial, "reverse", "--list"])
        .map(|out| parse_reverse_ports(&adb::output_text(&out)))
        .unwrap_or_default();

    Ok(DeviceProbeResult {
        serial: serial.to_string(),
        brand,
        model,
        release,
        sdk,
        root_mode,
        root_message,
        has_apex_cacerts: has_apex,
        has_system_cert,
        current_proxy,
        has_transparent_chain,
        active_reverses,
    })
}

pub fn add_reverse(adb: &AdbTool, serial: &str, port: u16) -> Result<(), String> {
    adb::validate_device_serial(serial)?;
    let spec = format!("tcp:{port}");
    let out = adb::run_adb(adb, &["-s", serial, "reverse", &spec, &spec])?;
    let text = adb::output_text(&out);
    if !out.status.success() || text.to_lowercase().contains("error") {
        return Err(format!(
            "adb reverse tcp:{port} 失败：{}",
            compact_text(&text, 120)
        ));
    }
    Ok(())
}

pub fn remove_reverse(adb: &AdbTool, serial: &str, port: u16) {
    let spec = format!("tcp:{port}");
    let _ = adb::run_adb(adb, &["-s", serial, "reverse", "--remove", &spec]);
}

pub fn set_proxy(adb: &AdbTool, serial: &str, host: &str, port: u16) -> Result<(), String> {
    let target = format!("{host}:{port}");
    shell(
        adb,
        serial,
        &format!("settings put global http_proxy {target}"),
        "",
    )?;
    let (_, got) = shell(adb, serial, "settings get global http_proxy", "")?;
    if !got.contains(&target) {
        return Err(format!(
            "设置全局代理失败（当前返回：{}）",
            compact_text(&got, 80)
        ));
    }
    Ok(())
}

pub fn clear_proxy(adb: &AdbTool, serial: &str) -> Result<(), String> {
    let _ = shell(adb, serial, "settings put global http_proxy :0", "");
    for key in [
        "http_proxy",
        "global_http_proxy_host",
        "global_http_proxy_port",
        "global_http_proxy_exclusion_list",
        "global_proxy_pac_url",
    ] {
        let _ = shell(adb, serial, &format!("settings delete global {key}"), "");
    }
    Ok(())
}

pub fn enable_transparent_redirect(
    adb: &AdbTool,
    serial: &str,
    root_mode: &str,
    bridge_port: u16,
) -> Result<String, String> {
    if root_mode.is_empty() {
        return Err("未获取 root 权限，无法写入 iptables 规则".to_string());
    }
    let _ = shell(adb, serial, &build_drop_chain_command(), root_mode);
    for cmd in build_transparent_commands(bridge_port, &[80, 443]) {
        let (ok, txt) = shell(adb, serial, &cmd, root_mode)?;
        if !ok {
            let _ = shell(adb, serial, &build_drop_chain_command(), root_mode);
            return Err(format!(
                "写入 iptables 规则失败：{}",
                compact_text(&txt, 100)
            ));
        }
    }
    let (_, chk) = shell(
        adb,
        serial,
        &format!("iptables -t nat -L {TRANSPARENT_CHAIN} -n"),
        root_mode,
    )?;
    let (_, out_list) = shell(adb, serial, "iptables -t nat -L OUTPUT -n", root_mode)?;
    if !chk.to_uppercase().contains("REDIRECT") || !out_list.contains(TRANSPARENT_CHAIN) {
        let _ = shell(adb, serial, &build_drop_chain_command(), root_mode);
        return Err(format!(
            "iptables 规则校验未通过：{}",
            compact_text(&chk, 90)
        ));
    }
    Ok(format!(
        "iptables REDIRECT 80/443 → 127.0.0.1:{bridge_port}"
    ))
}

pub fn disable_transparent_redirect(adb: &AdbTool, serial: &str, root_mode: &str) {
    if !root_mode.is_empty() {
        let _ = shell(adb, serial, &build_drop_chain_command(), root_mode);
    }
}

pub fn push_user_cert(adb: &AdbTool, serial: &str, cer_path: &Path) -> Result<String, String> {
    adb::validate_device_serial(serial)?;
    let local = cer_path.to_string_lossy();
    let out = adb::run_adb(adb, &["-s", serial, "push", &local, DEVICE_USER_CERT_PATH])?;
    let text = adb::output_text(&out);
    if !out.status.success() || text.to_lowercase().contains("error") {
        return Err(format!("推送证书到手机失败：{}", compact_text(&text, 100)));
    }
    Ok(DEVICE_USER_CERT_PATH.to_string())
}

pub fn install_system_cert(
    adb: &AdbTool,
    serial: &str,
    root_mode: &str,
    android_cert_path: &Path,
    hash: &str,
) -> CertPushResult {
    if root_mode.is_empty() {
        let msg = "未获取 root 权限，无法安装系统证书".to_string();
        append_cert_diag(serial, false, &msg);
        return CertPushResult {
            ok: false,
            mode: "failed".into(),
            message: msg,
        };
    }

    let remote_tmp = format!("/data/local/tmp/{hash}.0");
    let local = android_cert_path.to_string_lossy();
    match adb::run_adb(adb, &["-s", serial, "push", &local, &remote_tmp]) {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let msg = format!(
                "推送系统证书临时文件失败：{}",
                compact_text(&adb::output_text(&out), 100)
            );
            append_cert_diag(serial, false, &msg);
            return CertPushResult {
                ok: false,
                mode: "failed".into(),
                message: msg,
            };
        }
        Err(err) => {
            append_cert_diag(serial, false, &err);
            return CertPushResult {
                ok: false,
                mode: "failed".into(),
                message: err,
            };
        }
    }
    let _ = shell(adb, serial, &format!("chmod 644 {remote_tmp}"), root_mode);

    let has_apex = shell(
        adb,
        serial,
        "ls /apex/com.android.conscrypt 2>/dev/null",
        "",
    )
    .map(|(_, out)| out.contains("cacerts"))
    .unwrap_or(false);

    if has_apex {
        let (ok, detail) = overlay_cacerts_dir(
            adb,
            serial,
            root_mode,
            APEX_CACERTS,
            "apex",
            hash,
            &remote_tmp,
        );
        let _ = install_legacy_cert(adb, serial, root_mode, hash, &remote_tmp);
        append_cert_diag(serial, ok, &format!("APEX: {detail}"));
        if ok {
            return CertPushResult {
                ok: true,
                mode: "system-apex".into(),
                message: format!("系统证书已安装（APEX：{detail}）"),
            };
        }
        return CertPushResult {
            ok: false,
            mode: "failed".into(),
            message: format!("APEX 系统证书安装失败：{detail}"),
        };
    }

    let (ok, detail) = install_legacy_cert(adb, serial, root_mode, hash, &remote_tmp);
    append_cert_diag(serial, ok, &format!("LEGACY: {detail}"));
    CertPushResult {
        ok,
        mode: if ok { "system".into() } else { "failed".into() },
        message: if ok {
            format!("系统证书已安装：{detail}")
        } else {
            format!("系统证书安装失败：{detail}")
        },
    }
}

fn install_legacy_cert(
    adb: &AdbTool,
    serial: &str,
    root_mode: &str,
    hash: &str,
    remote_tmp: &str,
) -> (bool, String) {
    let dst = format!("{SYSTEM_CACERTS}/{hash}.0");
    if shell(adb, serial, &format!("ls -l {dst} 2>/dev/null"), root_mode)
        .map(|(_, out)| ls_shows_cert(&out, hash))
        .unwrap_or(false)
    {
        return (true, format!("已存在 {dst}"));
    }

    let cp_cmd = format!(
        "cp {remote_tmp} {dst} && chmod 644 {dst} && chown root:root {dst}; \
         chcon u:object_r:system_file:s0 {dst} 2>/dev/null; ls -l {dst}"
    );
    if shell(adb, serial, &cp_cmd, root_mode)
        .map(|(_, out)| ls_shows_cert(&out, hash))
        .unwrap_or(false)
    {
        return (true, dst);
    }

    let _ = adb::run_adb(adb, &["-s", serial, "remount"]);
    for remount in [
        "mount -o rw,remount /system",
        "mount -o remount,rw /system",
        "mount -o rw,remount /",
    ] {
        let _ = shell(adb, serial, remount, root_mode);
    }
    if shell(adb, serial, &cp_cmd, root_mode)
        .map(|(_, out)| ls_shows_cert(&out, hash))
        .unwrap_or(false)
    {
        return (true, format!("{dst}（重新挂载后写入）"));
    }

    overlay_cacerts_dir(
        adb,
        serial,
        root_mode,
        SYSTEM_CACERTS,
        "sys",
        hash,
        remote_tmp,
    )
}

fn overlay_cacerts_dir(
    adb: &AdbTool,
    serial: &str,
    root_mode: &str,
    target_dir: &str,
    tag: &str,
    hash: &str,
    remote_tmp: &str,
) -> (bool, String) {
    let work = format!("/data/local/tmp/kitova_cacerts_{tag}");
    let dst = format!("{target_dir}/{hash}.0");
    let prepare = format!(
        "rm -rf {work}; mkdir -p {work}; \
         cp {target_dir}/* {work}/ 2>/dev/null; \
         cp {remote_tmp} {work}/{hash}.0 && chmod 644 {work}/{hash}.0; \
         chown root:root {work}/{hash}.0 2>/dev/null; \
         chcon u:object_r:system_file:s0 {work}/{hash}.0 2>/dev/null; \
         ls {work}/{hash}.0"
    );
    let prepared = shell(adb, serial, &prepare, root_mode)
        .map(|(_, out)| ls_shows_cert(&out, hash))
        .unwrap_or(false);
    if !prepared {
        return (false, format!("准备临时证书目录 {work} 失败"));
    }

    let inner = build_cert_overlay_inner_command(target_dir, &work);
    let r1 = shell(adb, serial, &inner, root_mode);
    let self_ok = shell(adb, serial, &format!("ls -l {dst} 2>/dev/null"), root_mode)
        .map(|(_, out)| ls_shows_cert(&out, hash))
        .unwrap_or(false);

    let zids_out = shell(adb, serial, "pidof zygote64; pidof zygote", root_mode)
        .map(|(_, out)| out)
        .unwrap_or_default();
    let mut zids: Vec<String> = Vec::new();
    for tok in zids_out.split_whitespace() {
        if tok.chars().all(|c| c.is_ascii_digit()) && !zids.contains(&tok.to_string()) {
            zids.push(tok.to_string());
        }
    }

    if self_ok {
        let directly_visible = zids.iter().any(|pid| {
            shell(
                adb,
                serial,
                &format!("ls /proc/{pid}/root{dst} 2>/dev/null"),
                root_mode,
            )
            .map(|(_, out)| ls_shows_cert(&out, hash))
            .unwrap_or(false)
        });
        if directly_visible {
            return (
                true,
                format!("tmpfs 覆盖 {target_dir}，zygote/App 可直接可见（重启后失效）"),
            );
        }
    }

    let mut synced = 0usize;
    for pid in &zids {
        let ns_cmd = format!(
            "nsenter --mount=/proc/{pid}/ns/mnt sh -c {}",
            shell_quote(&inner)
        );
        let _ = shell(adb, serial, &ns_cmd, root_mode);
        let check = shell(
            adb,
            serial,
            &format!("nsenter --mount=/proc/{pid}/ns/mnt ls {dst} 2>/dev/null"),
            root_mode,
        )
        .map(|(_, out)| ls_shows_cert(&out, hash))
        .unwrap_or(false);
        if check {
            synced += 1;
        }
    }

    if synced > 0 {
        return (
            true,
            format!(
                "tmpfs 覆盖 {target_dir}，已同步至 {synced} 个 zygote（重启后失效，需重开 App）"
            ),
        );
    }
    if self_ok && zids.is_empty() {
        return (true, format!("tmpfs 覆盖 {target_dir}（重启后失效）"));
    }
    if self_ok {
        return (
            false,
            format!("tmpfs 已覆盖 {target_dir}，但 zygote 命名空间不可见（nsenter 不可用或被 SELinux 拦截）"),
        );
    }
    let err = r1.map(|(_, t)| compact_text(&t, 90)).unwrap_or_default();
    (false, format!("tmpfs 覆盖 {target_dir} 失败：{err}"))
}

pub fn cleanup_device(adb: &AdbTool, serial: &str) -> CleanupResult {
    if let Err(err) = adb::validate_device_serial(serial) {
        return CleanupResult {
            ok: false,
            cleared_proxy: false,
            removed_reverses: vec![],
            dropped_chain: false,
            message: err,
        };
    }
    let dirty = load_dirty_entries()
        .into_iter()
        .find(|item| item.serial == serial);

    let cleared_proxy = clear_proxy(adb, serial).is_ok();
    let mut removed_reverses = Vec::new();
    let mut ports_to_remove: Vec<u16> = Vec::new();
    if let Some(d) = &dirty {
        ports_to_remove.push(d.proxy_port);
        if let Some(bp) = d.bridge_port {
            ports_to_remove.push(bp);
        }
    }
    if let Ok(out) = adb::run_adb(adb, &["-s", serial, "reverse", "--list"]) {
        for p in parse_reverse_ports(&adb::output_text(&out)) {
            if ports_to_remove.is_empty() || ports_to_remove.contains(&p) {
                if !ports_to_remove.contains(&p) {
                    ports_to_remove.push(p);
                }
            }
        }
    }
    for port in ports_to_remove {
        remove_reverse(adb, serial, port);
        removed_reverses.push(port);
    }

    let (root_mode, _) = probe_root(adb, serial, false);
    let dropped_chain = if !root_mode.is_empty() {
        disable_transparent_redirect(adb, serial, &root_mode);
        true
    } else {
        false
    };

    remove_dirty_entry(serial);
    CleanupResult {
        ok: cleared_proxy,
        cleared_proxy,
        removed_reverses,
        dropped_chain,
        message: "已清理设备全局代理、adb reverse 与透明重定向规则".to_string(),
    }
}

pub fn check_project_hooks(project_path: &str) -> ProjectHooksStatus {
    let root = Path::new(project_path);
    let nsc_path = root.join("android/app/src/debug/res/xml/network_security_config.xml");
    let has_nsc = fs::read_to_string(&nsc_path)
        .map(|s| s.contains("certificates") && s.contains("user"))
        .unwrap_or(false);

    let debug_manifest = root.join("android/app/src/debug/AndroidManifest.xml");
    let has_manifest = fs::read_to_string(&debug_manifest)
        .map(|s| s.contains("networkSecurityConfig"))
        .unwrap_or(false);

    let main_dart = root.join("lib/main.dart");
    let has_dart = fs::read_to_string(&main_dart)
        .map(|s| s.contains("KITOVA_HTTP_PROXY") || s.contains("HttpOverrides"))
        .unwrap_or(false);

    ProjectHooksStatus {
        project_path: project_path.to_string(),
        has_network_security_config: has_nsc,
        has_debug_manifest_attr: has_manifest,
        has_dart_proxy_hook: has_dart,
        config_path: has_nsc.then(|| crate::adb::display_path(&nsc_path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_posix_shell_strings_safely() {
        assert_eq!(shell_quote("abc"), "'abc'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn detects_cert_in_ls_output_without_false_positive_on_error() {
        assert!(!ls_shows_cert(
            "ls: /apex/com.android.conscrypt/cacerts/a1b2c3d4.0: No such file or directory",
            "a1b2c3d4"
        ));
        assert!(ls_shows_cert(
            "-rw-r--r-- 1 root root 1234 /apex/com.android.conscrypt/cacerts/a1b2c3d4.0",
            "a1b2c3d4"
        ));
    }

    #[test]
    fn builds_idempotent_transparent_iptables_commands() {
        let cmds = build_transparent_commands(8900, &[80, 443]);
        assert!(cmds.iter().any(|c| c.contains(TRANSPARENT_CHAIN)));
        assert!(cmds.iter().any(|c| c.contains("127.0.0.0/8 -j RETURN")));
        assert!(cmds
            .iter()
            .any(|c| c.contains("--dport 80 -j REDIRECT --to-ports 8900")));
        assert!(cmds
            .iter()
            .any(|c| c.contains("--dport 443 -j REDIRECT --to-ports 8900")));
        assert!(build_drop_chain_command().contains(TRANSPARENT_CHAIN));
    }

    #[test]
    fn parses_device_props_and_reverse_ports() {
        let (brand, model, release, sdk) = parse_device_props("OnePlus\nPJZ110\n15\n35\n");
        assert_eq!(brand, "OnePlus");
        assert_eq!(model, "PJZ110");
        assert_eq!(release, "15");
        assert_eq!(sdk, 35);

        let rev = parse_reverse_ports("UsbFfs tcp:8899 tcp:8899\nUsbFfs tcp:8900 tcp:8900\n");
        assert_eq!(rev, vec![8899, 8900]);
    }

    #[test]
    fn persists_and_removes_dirty_entries() {
        let path =
            std::env::temp_dir().join(format!("kitova-dirty-test-{}.json", std::process::id()));
        let _ = fs::remove_file(&path);
        save_dirty_entry_at(
            &path,
            DirtyDeviceEntry {
                serial: "ABC123".into(),
                proxy_port: 8899,
                bridge_port: Some(8900),
                chain_name: TRANSPARENT_CHAIN.into(),
                proxy_set: true,
                modified_at_ms: 42,
            },
        )
        .unwrap();
        let list = load_dirty_entries_from(&path);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].serial, "ABC123");
        remove_dirty_entry_at(&path, "ABC123");
        assert!(load_dirty_entries_from(&path).is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn classifies_adb_connect_messages() {
        assert_eq!(
            classify_connect_message("192.168.1.46:5555", "connected to 192.168.1.46:5555")
                .unwrap(),
            "已连接 192.168.1.46:5555"
        );
        assert_eq!(
            classify_connect_message(
                "192.168.1.46:5555",
                "already connected to 192.168.1.46:5555"
            )
            .unwrap(),
            "已连接 192.168.1.46:5555"
        );
        let err = classify_connect_message(
            "192.168.1.46:5555",
            "cannot connect to 192.168.1.46:5555: refused",
        )
        .unwrap_err();
        assert!(err.contains("192.168.1.46:5555"));
    }
}
