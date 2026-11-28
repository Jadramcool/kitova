//! 网络工具箱的原生 sidecar。
//!
//! 普通请求通过 JSON-RPC over stdio 处理；修改 Windows 防火墙 / QoS / DNS 的请求
//! 会启动一个带 UAC 提权的自身副本来执行。宿主本身不需要以管理员身份运行。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::ptr::{null, null_mut};
use std::str::FromStr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

mod speed_test;

#[cfg(windows)]
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetAdaptersAddresses, GetIfTable2, GetIpForwardTable2, GAA_FLAG_INCLUDE_GATEWAYS,
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
    IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH, MIB_IF_TABLE2,
    MIB_IPFORWARD_TABLE2,
};
#[cfg(windows)]
use windows_sys::Win32::NetworkManagement::Ndis::NET_IF_OPER_STATUS_UP;
#[cfg(windows)]
use windows_sys::Win32::Networking::WinSock::{
    InetNtopW, AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS,
};

const FIREWALL_GROUP: &str = "Kitova Network Toolbox";
const FIREWALL_OUT: &str = "Kitova Network Toolbox - Block Outbound";
const FIREWALL_IN: &str = "Kitova Network Toolbox - Block Inbound";
const QOS_NAME: &str = "Kitova Network Toolbox Throttle";
const MIN_THROTTLE_MBPS: f64 = 0.1;
const MAX_THROTTLE_MBPS: f64 = 10_000.0;

#[derive(Clone, Copy, Default)]
struct ControlState {
    known: bool,
    internet_blocked: bool,
    throttle_enabled: bool,
    throttle_mbps: Option<f64>,
    firewall_available: bool,
    qos_available: bool,
}

static CONTROL_STATE: OnceLock<Mutex<ControlState>> = OnceLock::new();

fn control_cache() -> &'static Mutex<ControlState> {
    CONTROL_STATE.get_or_init(|| Mutex::new(ControlState::default()))
}

fn cached_control_state() -> ControlState {
    *control_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn update_control_state(update: impl FnOnce(&mut ControlState)) {
    let mut state = control_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    update(&mut state);
}

#[cfg(windows)]
#[derive(Clone, Debug)]
struct NativeAdapter {
    index: u32,
    name: String,
    description: String,
    media_type: String,
    link_speed_mbps: Option<f64>,
    ipv4: Vec<String>,
    ipv6: Vec<String>,
    gateways: Vec<String>,
    dns: Vec<String>,
    received_bytes: u64,
    sent_bytes: u64,
    is_default: bool,
}

fn main() {
    let mut args = std::env::args_os();
    let _program = args.next();
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--elevated")) {
        let Some(request_path) = args.next() else {
            std::process::exit(2);
        };
        let Some(result_path) = args.next() else {
            std::process::exit(2);
        };
        std::process::exit(run_elevated(
            Path::new(&request_path),
            Path::new(&result_path),
        ));
    }

    serve();
}

fn serve() {
    eprintln!("[network-sidecar] 已启动，等待 JSON-RPC 请求…");
    let stdin = io::stdin();
    let stdout = Arc::new(Mutex::new(io::stdout()));
    let mut workers = Vec::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let stdout = Arc::clone(&stdout);
        workers.push(std::thread::spawn(move || {
            let Some(response) = handle_line(&line) else {
                return;
            };
            let mut out = stdout
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = writeln!(out, "{response}");
            let _ = out.flush();
        }));
    }
    for worker in workers {
        let _ = worker.join();
    }
}

fn handle_line(line: &str) -> Option<String> {
    let request: Value = serde_json::from_str(line).ok()?;
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let response = match dispatch(method, params) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": message }
        }),
    };
    Some(response.to_string())
}

fn dispatch(method: &str, params: Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!("pong")),
        "network_snapshot" => network_snapshot(),
        "refresh_control_state" => refresh_control_state(),
        "test_connectivity" => test_connectivity(),
        "set_internet_block" => set_internet_block(params),
        "set_throttle" => set_throttle(params),
        "reset_network_controls" => reset_network_controls(),
        "set_dns" => set_dns(params),
        "speed_test_start" => speed_test::start(params),
        "speed_test_poll" => speed_test::poll(),
        "speed_test_cancel" => speed_test::cancel(),
        other => Err(format!("method not found: {other}")),
    }
}

#[cfg(windows)]
fn network_snapshot() -> Result<Value, String> {
    let default_id = default_route_interface_id().ok();
    let stats = interface_stats();
    let mut adapters = collect_adapters(&stats)?;
    for adapter in &mut adapters {
        adapter.is_default = default_id == Some(adapter.index);
    }
    adapters.sort_by_key(|adapter| (!adapter.is_default, adapter.index));

    let control = cached_control_state();
    let adapters: Vec<Value> = adapters
        .into_iter()
        .map(|adapter| {
            json!({
                "id": adapter.index,
                "name": adapter.name,
                "description": adapter.description,
                "status": "Up",
                "mediaType": adapter.media_type,
                "isDefault": adapter.is_default,
                "linkSpeedMbps": adapter.link_speed_mbps,
                "ipv4": adapter.ipv4,
                "ipv6": adapter.ipv6,
                "gateways": adapter.gateways,
                "dns": adapter.dns,
                "receivedBytes": adapter.received_bytes,
                "sentBytes": adapter.sent_bytes,
            })
        })
        .collect();

    Ok(json!({
        "adapters": adapters,
        "defaultAdapterId": default_id,
        "internetBlocked": control.internet_blocked,
        "throttleEnabled": control.throttle_enabled,
        "throttleMbps": control.throttle_mbps,
        "firewallAvailable": control.firewall_available,
        "qosAvailable": control.qos_available,
        "controlStateKnown": control.known,
        "sampledAtMs": now_ms(),
    }))
}

#[cfg(not(windows))]
fn network_snapshot() -> Result<Value, String> {
    Err("网络工具箱仅支持 Windows".into())
}

fn refresh_control_state() -> Result<Value, String> {
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ErrorActionPreference = 'SilentlyContinue'
$outRule = Get-NetFirewallRule -Name 'Kitova Network Toolbox - Block Outbound' | Select-Object -First 1
$inRule = Get-NetFirewallRule -Name 'Kitova Network Toolbox - Block Inbound' | Select-Object -First 1
$qos = Get-NetQosPolicy -Name 'Kitova Network Toolbox Throttle' -PolicyStore ActiveStore | Select-Object -First 1
$throttleMbps = $null
if ($qos -and $qos.ThrottleRateActionBitsPerSecond) {
  $throttleMbps = [math]::Round([double]$qos.ThrottleRateActionBitsPerSecond / 1000000, 2)
}
[pscustomobject]@{
  internetBlocked = [bool]($outRule -and $inRule -and [string]$outRule.Enabled -eq 'True' -and [string]$inRule.Enabled -eq 'True')
  throttleEnabled = [bool]$qos
  throttleMbps = $throttleMbps
  firewallAvailable = [bool](Get-Command New-NetFirewallRule -ErrorAction SilentlyContinue)
  qosAvailable = [bool](Get-Command New-NetQosPolicy -ErrorAction SilentlyContinue)
  checkedAtMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
} | ConvertTo-Json -Compress
"#;
    let text = run_powershell(script)?;
    let value: Value = serde_json::from_str(text.trim())
        .map_err(|error| format!("解析网络控制状态失败: {error}"))?;
    let internet_blocked = value
        .get("internetBlocked")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let throttle_enabled = value
        .get("throttleEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let throttle_mbps = value.get("throttleMbps").and_then(Value::as_f64);
    let firewall_available = value
        .get("firewallAvailable")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let qos_available = value
        .get("qosAvailable")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    update_control_state(|state| {
        state.known = true;
        state.internet_blocked = internet_blocked;
        state.throttle_enabled = throttle_enabled;
        state.throttle_mbps = throttle_mbps;
        state.firewall_available = firewall_available;
        state.qos_available = qos_available;
    });
    let mut response = value;
    if let Some(object) = response.as_object_mut() {
        object.insert("controlStateKnown".into(), Value::Bool(true));
    }
    Ok(response)
}

#[cfg(windows)]
fn collect_adapters(stats: &HashMap<u32, (u64, u64)>) -> Result<Vec<NativeAdapter>, String> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut buffer_size = 15_000u32;
    let mut storage = vec![0u64; (buffer_size as usize).div_ceil(8)];
    let buffer_ptr = loop {
        let mut requested = buffer_size;
        let result = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC as u32,
                flags,
                null(),
                storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut requested,
            )
        };
        if result == 0 {
            break storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        }
        if result == 111 {
            buffer_size = requested;
            storage = vec![0u64; (buffer_size as usize).div_ceil(8)];
            continue;
        }
        return Err(format!(
            "读取网络适配器失败（GetAdaptersAddresses {result}）"
        ));
    };

    let mut adapters = Vec::new();
    let mut current = buffer_ptr;
    unsafe {
        while !current.is_null() {
            let row = &*current;
            current = row.Next;
            let index = row.Anonymous1.Anonymous.IfIndex;
            if row.OperStatus != NET_IF_OPER_STATUS_UP || row.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }

            let name = wide_string(row.FriendlyName);
            let description = wide_string(row.Description);
            let mut ipv4 = Vec::new();
            let mut ipv6 = Vec::new();
            let mut addresses = row.FirstUnicastAddress;
            while !addresses.is_null() {
                let item = &*addresses;
                if let Some(address) = socket_address_to_string(&item.Address) {
                    let family = (*item.Address.lpSockaddr).sa_family;
                    if family == AF_INET {
                        ipv4.push(address);
                    } else if family == AF_INET6 {
                        ipv6.push(address);
                    }
                }
                addresses = item.Next;
            }

            let mut gateways = Vec::new();
            let mut gateway = row.FirstGatewayAddress;
            while !gateway.is_null() {
                let item = &*gateway;
                if let Some(address) = socket_address_to_string(&item.Address) {
                    gateways.push(address);
                }
                gateway = item.Next;
            }

            let mut dns = Vec::new();
            let mut dns_server = row.FirstDnsServerAddress;
            while !dns_server.is_null() {
                let item = &*dns_server;
                if let Some(address) = socket_address_to_string(&item.Address) {
                    dns.push(address);
                }
                dns_server = item.Next;
            }

            dedup_strings(&mut ipv4);
            dedup_strings(&mut ipv6);
            dedup_strings(&mut gateways);
            dedup_strings(&mut dns);
            let link_speed_bps = row.TransmitLinkSpeed.max(row.ReceiveLinkSpeed);
            let (received_bytes, sent_bytes) = stats.get(&index).copied().unwrap_or((0, 0));
            adapters.push(NativeAdapter {
                index,
                name: if name.is_empty() {
                    format!("网络接口 {index}")
                } else {
                    name
                },
                description: if description.is_empty() {
                    "Windows 网络适配器".into()
                } else {
                    description
                },
                media_type: media_type(row.IfType),
                link_speed_mbps: (link_speed_bps > 0)
                    .then_some((link_speed_bps as f64 / 1_000_000.0 * 100.0).round() / 100.0),
                ipv4,
                ipv6,
                gateways,
                dns,
                received_bytes,
                sent_bytes,
                is_default: false,
            });
        }
    }
    Ok(adapters)
}

#[cfg(windows)]
fn interface_stats() -> HashMap<u32, (u64, u64)> {
    let mut table: *mut MIB_IF_TABLE2 = null_mut();
    let result = unsafe { GetIfTable2(&mut table) };
    if result != 0 || table.is_null() {
        return HashMap::new();
    }
    let mut stats = HashMap::new();
    unsafe {
        let table_ref = &*table;
        let rows =
            std::slice::from_raw_parts(table_ref.Table.as_ptr(), table_ref.NumEntries as usize);
        for row in rows {
            stats.insert(row.InterfaceIndex, (row.InOctets, row.OutOctets));
        }
        FreeMibTable(table.cast());
    }
    stats
}

#[cfg(windows)]
fn default_route_interface_id() -> Result<u32, String> {
    let mut table: *mut MIB_IPFORWARD_TABLE2 = null_mut();
    let result = unsafe { GetIpForwardTable2(AF_INET, &mut table) };
    if result != 0 || table.is_null() {
        return Err(format!("读取默认路由失败（GetIpForwardTable2 {result}）"));
    }
    let mut best: Option<(u32, u32)> = None;
    unsafe {
        let table_ref = &*table;
        let rows =
            std::slice::from_raw_parts(table_ref.Table.as_ptr(), table_ref.NumEntries as usize);
        for row in rows {
            if row.DestinationPrefix.PrefixLength == 0 && !row.Loopback {
                let candidate = (row.Metric, row.InterfaceIndex);
                if best.is_none_or(|current| candidate.0 < current.0) {
                    best = Some(candidate);
                }
            }
        }
        FreeMibTable(table.cast());
    }
    best.map(|(_, index)| index)
        .ok_or_else(|| "未找到默认路由".to_string())
}

#[cfg(windows)]
unsafe fn socket_address_to_string(address: &SOCKET_ADDRESS) -> Option<String> {
    if address.lpSockaddr.is_null() {
        return None;
    }
    let sockaddr = &*address.lpSockaddr;
    let mut host = [0u16; 256];
    let result = match sockaddr.sa_family {
        AF_INET => {
            let ipv4 = &*(address.lpSockaddr.cast::<SOCKADDR_IN>());
            InetNtopW(
                AF_INET as i32,
                (&ipv4.sin_addr as *const windows_sys::Win32::Networking::WinSock::IN_ADDR)
                    .cast::<std::ffi::c_void>(),
                host.as_mut_ptr(),
                host.len(),
            )
        }
        AF_INET6 => {
            let ipv6 = &*(address.lpSockaddr.cast::<SOCKADDR_IN6>());
            InetNtopW(
                AF_INET6 as i32,
                (&ipv6.sin6_addr as *const windows_sys::Win32::Networking::WinSock::IN6_ADDR)
                    .cast::<std::ffi::c_void>(),
                host.as_mut_ptr(),
                host.len(),
            )
        }
        _ => std::ptr::null(),
    };
    if result.is_null() {
        return None;
    }
    let length = host
        .iter()
        .position(|value| *value == 0)
        .unwrap_or(host.len());
    Some(String::from_utf16_lossy(&host[..length]))
}

#[cfg(windows)]
unsafe fn wide_string(value: *const u16) -> String {
    if value.is_null() {
        return String::new();
    }
    let mut length = 0;
    while *value.add(length) != 0 {
        length += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(value, length))
}

#[cfg(windows)]
fn dedup_strings(values: &mut Vec<String>) {
    let mut seen = HashSet::new();
    values.retain(|value| seen.insert(value.clone()));
}

#[cfg(windows)]
fn media_type(if_type: u32) -> String {
    match if_type {
        IF_TYPE_ETHERNET_CSMACD => "802.3",
        IF_TYPE_IEEE80211 => "802.11",
        IF_TYPE_TUNNEL => "Tunnel",
        _ => "Other",
    }
    .into()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn test_connectivity() -> Result<Value, String> {
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ErrorActionPreference = 'SilentlyContinue'
function Test-Tcp([string]$hostName, [int]$port, [int]$timeoutMs) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $client = [Net.Sockets.TcpClient]::new()
  try {
    $task = $client.ConnectAsync($hostName, $port)
    if (-not $task.Wait($timeoutMs)) {
      return [pscustomobject]@{ ok = $false; latencyMs = $null }
    }
    if (-not $client.Connected) {
      return [pscustomobject]@{ ok = $false; latencyMs = $null }
    }
    $sw.Stop()
    return [pscustomobject]@{ ok = $true; latencyMs = [math]::Round($sw.Elapsed.TotalMilliseconds) }
  } catch {
    return [pscustomobject]@{ ok = $false; latencyMs = $null }
  } finally {
    $client.Dispose()
  }
}
$route = @(Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object RouteMetric, ifIndex | Select-Object -First 1)
$gatewayIp = $null
$gatewayOk = $false
$gatewayLatency = $null
if ($route.Count -gt 0) {
  $cfg = Get-NetIPConfiguration -InterfaceIndex $route[0].InterfaceIndex -ErrorAction SilentlyContinue
  $gatewayIp = @($cfg.IPv4DefaultGateway | Where-Object { $_.NextHop } | Select-Object -First 1 -ExpandProperty NextHop)
  if ($gatewayIp) {
  $ping = [Net.NetworkInformation.Ping]::new()
    try {
      $reply = $ping.Send([string]$gatewayIp, 1000)
      $gatewayOk = $reply.Status -eq [Net.NetworkInformation.IPStatus]::Success
      $gatewayLatency = if ($gatewayOk) { [math]::Round($reply.RoundtripTime) } else { $null }
    } catch {
      $gatewayOk = $false
    } finally {
      $ping.Dispose()
    }
  }
}
$internet = Test-Tcp '1.1.1.1' 443 1500
$internet2 = Test-Tcp '8.8.8.8' 53 1500
$dnsSw = [Diagnostics.Stopwatch]::StartNew()
$dnsOk = $false
try {
  $null = [Net.Dns]::GetHostAddresses('www.microsoft.com')
  $dnsOk = $true
  $dnsSw.Stop()
} catch {
  $dnsOk = $false
  $dnsSw.Stop()
}
$latencies = @(
  if ($gatewayLatency -ne $null) { [double]$gatewayLatency }
  if ($internet.latencyMs -ne $null) { [double]$internet.latencyMs }
  if ($internet2.latencyMs -ne $null) { [double]$internet2.latencyMs }
)
$latency = if ($latencies.Count -gt 0) { [math]::Round(($latencies | Measure-Object -Minimum).Minimum) } else { $null }
$targets = @()
if ($gatewayIp) {
  $targets += [pscustomobject]@{ kind = 'gateway'; name = '默认网关'; host = [string]$gatewayIp; ok = $gatewayOk; latencyMs = $gatewayLatency }
}
$targets += [pscustomobject]@{ kind = 'internet'; name = '互联网 · Cloudflare'; host = '1.1.1.1:443'; ok = $internet.ok; latencyMs = $internet.latencyMs }
$targets += [pscustomobject]@{ kind = 'internet'; name = '互联网 · Google DNS'; host = '8.8.8.8:53'; ok = $internet2.ok; latencyMs = $internet2.latencyMs }
$targets += [pscustomobject]@{ kind = 'dns'; name = 'DNS 解析'; host = 'www.microsoft.com'; ok = $dnsOk; latencyMs = [math]::Round($dnsSw.Elapsed.TotalMilliseconds) }
[pscustomobject]@{
  checkedAtMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  internetOk = ($internet.ok -or $internet2.ok)
  dnsOk = $dnsOk
  gatewayOk = $gatewayOk
  latencyMs = $latency
  targets = $targets
  error = if (-not $gatewayIp) { '未找到默认网关' } else { $null }
} | ConvertTo-Json -Depth 5 -Compress
"#;
    let text = run_powershell(script)?;
    serde_json::from_str(text.trim()).map_err(|error| format!("解析网络体检结果失败: {error}"))
}

fn set_internet_block(params: Value) -> Result<Value, String> {
    let enabled = required_bool(&params, "enabled")?;
    let response = elevated_operation(json!({ "operation": "block", "enabled": enabled }))?;
    update_control_state(|state| {
        state.known = true;
        state.internet_blocked = enabled;
        state.firewall_available = true;
    });
    Ok(response)
}

fn set_throttle(params: Value) -> Result<Value, String> {
    let enabled = required_bool(&params, "enabled")?;
    let mbps = params
        .get("mbps")
        .and_then(Value::as_f64)
        .ok_or_else(|| "缺少有效的 mbps 参数".to_string())?;
    let bits = throttle_bits(mbps)?;
    let response =
        elevated_operation(json!({ "operation": "throttle", "enabled": enabled, "bits": bits }))?;
    update_control_state(|state| {
        state.known = true;
        state.throttle_enabled = enabled;
        state.throttle_mbps = enabled.then_some(bits as f64 / 1_000_000.0);
        state.qos_available = true;
    });
    Ok(response)
}

fn reset_network_controls() -> Result<Value, String> {
    let response = elevated_operation(json!({ "operation": "reset" }))?;
    update_control_state(|state| {
        state.known = true;
        state.internet_blocked = false;
        state.throttle_enabled = false;
        state.throttle_mbps = None;
    });
    Ok(response)
}

fn set_dns(params: Value) -> Result<Value, String> {
    let interface_index = params
        .get("interfaceIndex")
        .and_then(Value::as_u64)
        .ok_or_else(|| "缺少有效的 interfaceIndex 参数".to_string())?;
    if interface_index == 0 {
        return Err("interfaceIndex 不能为 0".into());
    }
    let mode = params
        .get("mode")
        .and_then(Value::as_str)
        .ok_or_else(|| "缺少 mode 参数".to_string())?;
    let (mode, addresses) = match mode {
        "automatic" => ("automatic", Vec::new()),
        "static" => {
            let values = params
                .get("addresses")
                .and_then(Value::as_array)
                .ok_or_else(|| "static 模式必须提供 addresses".to_string())?;
            let addresses: Result<Vec<String>, String> = values
                .iter()
                .map(|value| {
                    let address = value
                        .as_str()
                        .ok_or_else(|| "DNS 地址必须是字符串".to_string())?;
                    IpAddr::from_str(address)
                        .map(|parsed| parsed.to_string())
                        .map_err(|_| format!("DNS 地址格式无效: {address}"))
                })
                .collect();
            let addresses = addresses?;
            if addresses.is_empty() || addresses.len() > 4 {
                return Err("请提供 1–4 个 DNS 地址".into());
            }
            ("static", addresses)
        }
        other => return Err(format!("不支持的 DNS 模式: {other}")),
    };
    elevated_operation(json!({
        "operation": "dns",
        "interfaceIndex": interface_index,
        "mode": mode,
        "addresses": addresses,
    }))
}

fn required_bool(params: &Value, key: &str) -> Result<bool, String> {
    params
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("缺少有效的 {key} 参数"))
}

fn throttle_bits(mbps: f64) -> Result<u64, String> {
    if !mbps.is_finite() || !(MIN_THROTTLE_MBPS..=MAX_THROTTLE_MBPS).contains(&mbps) {
        return Err(format!(
            "限速范围必须为 {MIN_THROTTLE_MBPS}–{MAX_THROTTLE_MBPS} Mbps"
        ));
    }
    Ok((mbps * 1_000_000.0).round() as u64)
}

fn elevated_operation(request: Value) -> Result<Value, String> {
    let dir = temp_dir()?;
    fs::create_dir_all(&dir).map_err(|error| format!("创建提权临时目录失败: {error}"))?;
    let request_path = dir.join("request.json");
    let result_path = dir.join("result.json");
    fs::write(
        &request_path,
        serde_json::to_vec(&request).map_err(|error| format!("序列化提权请求失败: {error}"))?,
    )
    .map_err(|error| format!("写入提权请求失败: {error}"))?;

    let exe = std::env::current_exe().map_err(|error| format!("获取 sidecar 路径失败: {error}"))?;
    let launch_script = format!(
        r#"
$ErrorActionPreference = 'Stop'
try {{
  $process = Start-Process -FilePath {} -ArgumentList @('--elevated', {}, {}) -Verb RunAs -Wait -PassThru -WindowStyle Hidden
  exit $process.ExitCode
}} catch {{
  Write-Error $_
  exit 1
}}
"#,
        ps_quote(&exe.to_string_lossy()),
        ps_argument(&request_path.to_string_lossy()),
        ps_argument(&result_path.to_string_lossy()),
    );
    let launch_output = run_powershell_output(&launch_script)?;
    let result = fs::read_to_string(&result_path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());

    let outcome = match result {
        Some(value) if value.get("ok").and_then(Value::as_bool) == Some(true) => Ok(value),
        Some(value) => Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("提权操作失败")
            .to_string()),
        None if launch_output.status.success() => {
            Err("管理员操作已返回，但没有生成结果文件".into())
        }
        None => Err(elevation_error(&launch_output)),
    };

    let _ = fs::remove_file(&request_path);
    let _ = fs::remove_file(&result_path);
    let _ = fs::remove_file(dir.join("launch.ps1"));
    let _ = fs::remove_dir(&dir);
    outcome
}

fn run_elevated(request_path: &Path, result_path: &Path) -> i32 {
    let outcome = fs::read_to_string(request_path)
        .map_err(|error| format!("读取提权请求失败: {error}"))
        .and_then(|text| {
            serde_json::from_str::<Value>(&text)
                .map_err(|error| format!("解析提权请求失败: {error}"))
        })
        .and_then(dispatch_elevated);
    let result = match outcome {
        Ok(value) => value,
        Err(error) => json!({ "ok": false, "error": error }),
    };
    let code = if result.get("ok").and_then(Value::as_bool) == Some(true) {
        0
    } else {
        1
    };
    let bytes = serde_json::to_vec(&result).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
    let _ = fs::write(result_path, bytes);
    code
}

fn dispatch_elevated(request: Value) -> Result<Value, String> {
    let operation = request
        .get("operation")
        .and_then(Value::as_str)
        .ok_or_else(|| "缺少提权操作类型".to_string())?;
    match operation {
        "block" => {
            let enabled = request
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| "缺少 enabled".to_string())?;
            let script = firewall_script(enabled);
            run_powershell(&script)?;
            Ok(json!({ "ok": true, "enabled": enabled }))
        }
        "throttle" => {
            let enabled = request
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| "缺少 enabled".to_string())?;
            let bits = request
                .get("bits")
                .and_then(Value::as_u64)
                .ok_or_else(|| "缺少 bits".to_string())?;
            let script = throttle_script(enabled, bits);
            run_powershell(&script)?;
            Ok(json!({ "ok": true, "enabled": enabled, "bits": bits }))
        }
        "reset" => {
            run_powershell(&reset_script())?;
            Ok(json!({ "ok": true, "enabled": false }))
        }
        "dns" => {
            let interface_index = request
                .get("interfaceIndex")
                .and_then(Value::as_u64)
                .ok_or_else(|| "缺少 interfaceIndex".to_string())?;
            let mode = request
                .get("mode")
                .and_then(Value::as_str)
                .ok_or_else(|| "缺少 mode".to_string())?;
            let addresses: Vec<String> = request
                .get("addresses")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let script = dns_script(interface_index, mode, &addresses)?;
            run_powershell(&script)?;
            Ok(json!({ "ok": true, "interfaceIndex": interface_index, "mode": mode }))
        }
        other => Err(format!("不支持的提权操作: {other}")),
    }
}

fn firewall_script(enabled: bool) -> String {
    if !enabled {
        return format!(
            r#"
$ErrorActionPreference = 'Stop'
Remove-NetFirewallRule -Group '{FIREWALL_GROUP}' -ErrorAction SilentlyContinue
"#
        );
    }
    format!(
        r#"
$ErrorActionPreference = 'Stop'
Remove-NetFirewallRule -Group '{FIREWALL_GROUP}' -ErrorAction SilentlyContinue
New-NetFirewallRule -Name '{FIREWALL_OUT}' -DisplayName '{FIREWALL_OUT}' -Group '{FIREWALL_GROUP}' -Direction Outbound -Action Block -Profile Any -Enabled True -Protocol Any | Out-Null
New-NetFirewallRule -Name '{FIREWALL_IN}' -DisplayName '{FIREWALL_IN}' -Group '{FIREWALL_GROUP}' -Direction Inbound -Action Block -Profile Any -Enabled True -Protocol Any | Out-Null
"#
    )
}

fn throttle_script(enabled: bool, bits: u64) -> String {
    let create = if enabled {
        format!(
            "New-NetQosPolicy -Name '{QOS_NAME}' -Default -PolicyStore ActiveStore -NetworkProfile All -ThrottleRateActionBitsPerSecond {bits} | Out-Null"
        )
    } else {
        String::new()
    };
    format!(
        r#"
$ErrorActionPreference = 'Stop'
Get-NetQosPolicy -Name '{QOS_NAME}' -PolicyStore ActiveStore -ErrorAction SilentlyContinue | Remove-NetQosPolicy -PolicyStore ActiveStore -Confirm:$false -ErrorAction SilentlyContinue
{create}
"#
    )
}

fn reset_script() -> String {
    format!(
        r#"
$ErrorActionPreference = 'Stop'
Remove-NetFirewallRule -Group '{FIREWALL_GROUP}' -ErrorAction SilentlyContinue
Get-NetQosPolicy -Name '{QOS_NAME}' -PolicyStore ActiveStore -ErrorAction SilentlyContinue | Remove-NetQosPolicy -PolicyStore ActiveStore -Confirm:$false -ErrorAction SilentlyContinue
"#
    )
}

fn dns_script(interface_index: u64, mode: &str, addresses: &[String]) -> Result<String, String> {
    if mode == "automatic" {
        return Ok(format!(
            r#"
$ErrorActionPreference = 'Stop'
Set-DnsClientServerAddress -InterfaceIndex {interface_index} -ResetServerAddresses
"#
        ));
    }
    if addresses.is_empty() {
        return Err("static DNS 地址不能为空".into());
    }
    let list = addresses
        .iter()
        .map(|address| ps_quote(address))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!(
        r#"
$ErrorActionPreference = 'Stop'
Set-DnsClientServerAddress -InterfaceIndex {interface_index} -ServerAddresses @({list})
"#
    ))
}

fn run_powershell(script: &str) -> Result<String, String> {
    let output = run_powershell_output(script)?;
    if !output.status.success() {
        return Err(powershell_error(&output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn run_powershell_output(script: &str) -> Result<Output, String> {
    let mut command = Command::new("powershell.exe");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .output()
        .map_err(|error| format!("启动 PowerShell 失败: {error}"))
}

fn powershell_error(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let message = if !stderr.is_empty() { stderr } else { stdout };
    if message.is_empty() {
        "PowerShell 执行失败".into()
    } else {
        message
    }
}

fn elevation_error(output: &Output) -> String {
    let message = powershell_error(output);
    if message.contains("canceled")
        || message.contains("cancelled")
        || message.contains("取消")
        || message.contains("拒绝")
    {
        "管理员授权已取消，系统设置未改变".into()
    } else {
        format!("需要管理员授权：{message}")
    }
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn ps_argument(value: &str) -> String {
    ps_quote(&format!("\"{value}\""))
}

fn temp_dir() -> Result<PathBuf, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("获取系统时间失败: {error}"))?
        .as_nanos();
    Ok(std::env::temp_dir().join(format!(
        "kitova-network-toolbox-{}-{nonce}",
        std::process::id()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_bits_validates_and_converts() {
        assert_eq!(throttle_bits(10.0).unwrap(), 10_000_000);
        assert!(throttle_bits(0.0).is_err());
        assert!(throttle_bits(10_001.0).is_err());
        assert!(throttle_bits(f64::NAN).is_err());
    }

    #[test]
    fn dns_script_builds_safe_static_and_automatic_commands() {
        assert!(dns_script(8, "static", &[]).is_err());
        let script = dns_script(8, "static", &["1.1.1.1".into(), "1.0.0.1".into()]).unwrap();
        assert!(script.contains("-ServerAddresses @('1.1.1.1', '1.0.0.1')"));
        assert!(dns_script(8, "automatic", &[])
            .unwrap()
            .contains("ResetServerAddresses"));
    }

    #[test]
    fn set_dns_rejects_invalid_input_before_requesting_uac() {
        let invalid_ip = set_dns(json!({
            "interfaceIndex": 8,
            "mode": "static",
            "addresses": ["1.1.1.1", "not-an-ip"]
        }))
        .unwrap_err();
        assert!(invalid_ip.contains("DNS 地址格式无效"));

        let invalid_index = set_dns(json!({
            "interfaceIndex": 0,
            "mode": "automatic",
            "addresses": []
        }))
        .unwrap_err();
        assert!(invalid_index.contains("不能为 0"));

        let too_many = set_dns(json!({
            "interfaceIndex": 8,
            "mode": "static",
            "addresses": ["1.1.1.1", "1.0.0.1", "8.8.8.8", "8.8.4.4", "9.9.9.9"]
        }))
        .unwrap_err();
        assert!(too_many.contains("1–4"));
    }

    #[test]
    fn firewall_scripts_use_a_dedicated_group() {
        let on = firewall_script(true);
        assert!(on.contains(FIREWALL_GROUP));
        assert!(on.contains(FIREWALL_OUT));
        assert!(on.contains(FIREWALL_IN));
        let off = firewall_script(false);
        assert!(off.contains("Remove-NetFirewallRule"));
    }

    #[test]
    fn powershell_quoting_escapes_single_quotes() {
        assert_eq!(ps_quote("C:\\Temp\\it's here"), "'C:\\Temp\\it''s here'");
        assert_eq!(
            ps_argument("C:\\Temp with spaces\\request.json"),
            "'\"C:\\Temp with spaces\\request.json\"'"
        );
    }
}
