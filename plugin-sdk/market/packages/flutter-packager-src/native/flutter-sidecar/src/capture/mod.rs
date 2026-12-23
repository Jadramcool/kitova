//! 真机运行时抓包管理器（独立于 Flutter 项目与 Debug VM Service）。

pub mod bridge;
pub mod ca;
pub mod device_net;
pub mod export;
pub mod proxy;
pub mod store;

use device_net::{DirtyDeviceEntry, TRANSPARENT_CHAIN};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use store::FlowStore;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub const DEFAULT_CAPTURE_PORT: u16 = 8899;

struct ActiveEngine {
    port: u16,
    bridge_port: Option<u16>,
    mode: String, // "usb-proxy" | "root-transparent"
    serial: Option<String>,
    root_mode: String,
    cert_ok: bool,
    cert_msg: String,
    proxy_set: bool,
    transparent_on: bool,
    transparent_msg: String,
    shutdown_tx: watch::Sender<bool>,
    proxy_task: JoinHandle<()>,
    bridge_task: Option<JoinHandle<()>>,
}

struct CaptureState {
    runtime: Option<Runtime>,
    store: Arc<FlowStore>,
    bridge_ports: Arc<Mutex<HashSet<u16>>>,
    engine: Option<ActiveEngine>,
    last_warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatusPayload {
    pub engine_running: bool,
    pub mode: String,
    pub port: u16,
    pub bridge_port: Option<u16>,
    pub serial: Option<String>,
    pub root_mode: String,
    pub cert_ok: bool,
    pub cert_message: String,
    pub proxy_set: bool,
    pub transparent_on: bool,
    pub transparent_message: String,
    pub flow_count: usize,
    pub dirty_devices: Vec<DirtyDeviceEntry>,
    pub ca: Option<ca::CaInfo>,
    pub warnings: Vec<String>,
}

fn manager() -> &'static Mutex<CaptureState> {
    static STATE: OnceLock<Mutex<CaptureState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(CaptureState {
            runtime: None,
            store: Arc::new(FlowStore::new(store::MAX_RECORDS)),
            bridge_ports: Arc::new(Mutex::new(HashSet::new())),
            engine: None,
            last_warnings: Vec::new(),
        })
    })
}

fn bridge_port_for(port: u16) -> u16 {
    if port < 65535 {
        port + 1
    } else {
        port - 1
    }
}

fn ensure_runtime(state: &mut CaptureState) -> Result<&Runtime, String> {
    if state.runtime.is_none() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("kitova-capture")
            .build()
            .map_err(|e| format!("初始化抓包运行时失败：{e}"))?;
        state.runtime = Some(rt);
    }
    Ok(state.runtime.as_ref().expect("runtime initialized"))
}

fn build_status(state: &CaptureState) -> CaptureStatusPayload {
    let ca_info = ca::ca_dir()
        .join("kitova-ca-cert.cer")
        .is_file()
        .then(|| ca::ensure_ca(false).ok().map(|c| c.info))
        .flatten();
    let dirty_devices = device_net::load_dirty_entries();
    let flow_count = state.store.count();
    match &state.engine {
        Some(eng) => CaptureStatusPayload {
            engine_running: true,
            mode: eng.mode.clone(),
            port: eng.port,
            bridge_port: eng.bridge_port,
            serial: eng.serial.clone(),
            root_mode: eng.root_mode.clone(),
            cert_ok: eng.cert_ok,
            cert_message: eng.cert_msg.clone(),
            proxy_set: eng.proxy_set,
            transparent_on: eng.transparent_on,
            transparent_message: eng.transparent_msg.clone(),
            flow_count,
            dirty_devices,
            ca: ca_info,
            warnings: state.last_warnings.clone(),
        },
        None => CaptureStatusPayload {
            engine_running: false,
            mode: String::new(),
            port: DEFAULT_CAPTURE_PORT,
            bridge_port: None,
            serial: None,
            root_mode: String::new(),
            cert_ok: false,
            cert_message: String::new(),
            proxy_set: false,
            transparent_on: false,
            transparent_message: String::new(),
            flow_count,
            dirty_devices,
            ca: ca_info,
            warnings: state.last_warnings.clone(),
        },
    }
}

pub fn status(_params: Value) -> Result<Value, String> {
    let guard = manager().lock().unwrap_or_else(|e| e.into_inner());
    serde_json::to_value(build_status(&guard)).map_err(|e| format!("序列化抓包状态失败：{e}"))
}

pub fn list_devices(_params: Value) -> Result<Value, String> {
    let devices = device_net::list_devices()?;
    Ok(json!({ "devices": devices }))
}

pub fn connect_device(params: Value) -> Result<Value, String> {
    let address = required_str(&params, "address")?;
    let result = device_net::connect_device(&address)?;
    serde_json::to_value(result).map_err(|e| format!("序列化连接结果失败：{e}"))
}

pub fn probe_device(params: Value) -> Result<Value, String> {
    let serial = required_str(&params, "serial")?;
    let adb = device_net::resolve_adb()?;
    let ca_hash = ca::ensure_ca(false)
        .map(|c| c.info.hash)
        .unwrap_or_default();
    let result = device_net::probe_device(&adb, &serial, &ca_hash)?;
    serde_json::to_value(result).map_err(|e| format!("序列化设备探测结果失败：{e}"))
}

pub fn cert_info(params: Value) -> Result<Value, String> {
    let regenerate = params
        .get("regenerate")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let loaded = ca::ensure_ca(regenerate)?;
    serde_json::to_value(loaded.info).map_err(|e| format!("序列化证书信息失败：{e}"))
}

pub fn cert_push(params: Value) -> Result<Value, String> {
    let serial = required_str(&params, "serial")?;
    let install_system = params
        .get("installSystem")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let adb = device_net::resolve_adb()?;
    let loaded = ca::ensure_ca(false)?;

    if install_system {
        let (root_mode, root_msg) = device_net::probe_root(&adb, &serial, true);
        if root_mode.is_empty() {
            return serde_json::to_value(device_net::CertPushResult {
                ok: false,
                mode: "failed".into(),
                message: root_msg,
            })
            .map_err(|e| format!("序列化结果失败：{e}"));
        }
        let res = device_net::install_system_cert(
            &adb,
            &serial,
            &root_mode,
            std::path::Path::new(&loaded.info.android_cert_path),
            &loaded.info.hash,
        );
        // 同步推一份 DER 证书到 Download 目录便于核查
        let _ =
            device_net::push_user_cert(&adb, &serial, std::path::Path::new(&loaded.info.cer_path));
        return serde_json::to_value(res).map_err(|e| format!("序列化结果失败：{e}"));
    }

    let remote =
        device_net::push_user_cert(&adb, &serial, std::path::Path::new(&loaded.info.cer_path))?;
    serde_json::to_value(device_net::CertPushResult {
        ok: true,
        mode: "user-file".into(),
        message: format!(
            "已推送证书至 {remote}，请在手机「设置 → 安全 → 安装 CA 证书」中手动选择安装"
        ),
    })
    .map_err(|e| format!("序列化结果失败：{e}"))
}

pub fn start(params: Value) -> Result<Value, String> {
    let requested_mode = params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("auto")
        .to_string();
    let serial = params
        .get("serial")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let port = params
        .get("port")
        .and_then(Value::as_u64)
        .map(|v| v.clamp(1024, 65535) as u16)
        .unwrap_or(DEFAULT_CAPTURE_PORT);
    let install_system_cert = params
        .get("installSystemCert")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let push_user_cert_flag = params
        .get("pushUserCert")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    // 若已在运行先平滑停止
    stop_internal(None);

    let loaded_ca = ca::ensure_ca(false)?;
    let mut warnings = Vec::new();
    let mut root_mode = String::new();
    let mut cert_ok = false;
    let mut cert_msg = String::new();
    let mut proxy_set = false;
    let mut transparent_on = false;
    let mut transparent_msg = String::new();
    let mut actual_mode = "usb-proxy".to_string();
    let mut bridge_port: Option<u16> = None;

    // 1) 在锁内绑定 hudsucker 与（按需）透明桥监听器
    let (shutdown_tx, proxy_task, bridge_task) = {
        let mut guard = manager().lock().unwrap_or_else(|e| e.into_inner());
        let store = Arc::clone(&guard.store);
        let bridge_ports = Arc::clone(&guard.bridge_ports);
        let rt = ensure_runtime(&mut guard)?;
        let proxy_listener = rt
            .block_on(TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))))
            .map_err(|e| format!("绑定抓包端口 127.0.0.1:{port} 失败（可能被占用）：{e}"))?;

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let ca_clone = loaded_ca.clone();
        let proxy_shutdown = shutdown_rx.clone();
        let proxy_bridge_ports = Arc::clone(&bridge_ports);

        let proxy_task = rt.spawn(async move {
            let _ = proxy::run_proxy(
                proxy_listener,
                ca_clone,
                store,
                proxy_bridge_ports,
                proxy_shutdown,
            )
            .await;
        });

        let want_bridge = requested_mode == "auto" || requested_mode == "root-transparent";
        let bridge_task = if want_bridge && serial.is_some() {
            let bp = bridge_port_for(port);
            match rt.block_on(TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], bp)))) {
                Ok(listener) => {
                    bridge_port = Some(bp);
                    let ports_ref = Arc::clone(&bridge_ports);
                    Some(rt.spawn(async move {
                        bridge::run_bridge(listener, port, ports_ref, shutdown_rx).await;
                    }))
                }
                Err(err) => {
                    warnings.push(format!(
                        "透明重定向桥端口 {bp} 绑定失败（{err}），仅使用 USB 代理"
                    ));
                    None
                }
            }
        } else {
            None
        };

        (shutdown_tx, proxy_task, bridge_task)
    };

    // 2) 配置 Android 设备（如果指定了在线设备）
    if let Some(serial_ref) = serial.as_deref() {
        let adb = device_net::resolve_adb()?;
        let (probed_root, root_hint) = device_net::probe_root(
            &adb,
            serial_ref,
            requested_mode == "auto" || requested_mode == "root-transparent",
        );
        root_mode = probed_root;

        let try_transparent = (requested_mode == "auto" || requested_mode == "root-transparent")
            && !root_mode.is_empty()
            && bridge_port.is_some();

        if requested_mode == "root-transparent" && root_mode.is_empty() {
            warnings.push(format!("{root_hint}；已自动降级为 USB 代理模式"));
        }

        // 先写残留保护记录，再修改设备网络
        let _ = device_net::save_dirty_entry(DirtyDeviceEntry {
            serial: serial_ref.to_string(),
            proxy_port: port,
            bridge_port: try_transparent.then_some(bridge_port).flatten(),
            chain_name: TRANSPARENT_CHAIN.to_string(),
            proxy_set: true,
            modified_at_ms: device_net::now_ms(),
        });

        // 证书处理
        if !root_mode.is_empty() && install_system_cert {
            let res = device_net::install_system_cert(
                &adb,
                serial_ref,
                &root_mode,
                std::path::Path::new(&loaded_ca.info.android_cert_path),
                &loaded_ca.info.hash,
            );
            cert_ok = res.ok;
            cert_msg = res.message;
            if !cert_ok {
                warnings.push(cert_msg.clone());
            }
        } else if push_user_cert_flag {
            match device_net::push_user_cert(
                &adb,
                serial_ref,
                std::path::Path::new(&loaded_ca.info.cer_path),
            ) {
                Ok(remote) => {
                    cert_msg = format!("未 Root · 已推送用户证书至 {remote}");
                }
                Err(err) => {
                    cert_msg = err.clone();
                    warnings.push(err);
                }
            }
        }

        // adb reverse + 全局代理
        device_net::add_reverse(&adb, serial_ref, port)?;
        device_net::set_proxy(&adb, serial_ref, "127.0.0.1", port)?;
        proxy_set = true;

        // Root 透明重定向
        if try_transparent {
            if let Some(bp) = bridge_port {
                match device_net::add_reverse(&adb, serial_ref, bp) {
                    Ok(()) => match device_net::enable_transparent_redirect(
                        &adb, serial_ref, &root_mode, bp,
                    ) {
                        Ok(msg) => {
                            transparent_on = true;
                            transparent_msg = msg;
                            actual_mode = "root-transparent".to_string();
                        }
                        Err(err) => {
                            device_net::remove_reverse(&adb, serial_ref, bp);
                            warnings.push(format!("{err}；已降级为 USB 代理"));
                        }
                    },
                    Err(err) => {
                        warnings.push(format!("{err}；已降级为 USB 代理"));
                    }
                }
            }
        } else if root_mode.is_empty() {
            warnings.push(
                "当前设备未 Root · 仅开启 USB 系统代理；Flutter dart:io 需在 Debug 模式注入代理参数".to_string(),
            );
        }
    }

    let mut guard = manager().lock().unwrap_or_else(|e| e.into_inner());
    guard.last_warnings = warnings;
    guard.engine = Some(ActiveEngine {
        port,
        bridge_port,
        mode: actual_mode,
        serial,
        root_mode,
        cert_ok,
        cert_msg,
        proxy_set,
        transparent_on,
        transparent_msg,
        shutdown_tx,
        proxy_task,
        bridge_task,
    });
    serde_json::to_value(build_status(&guard)).map_err(|e| format!("序列化抓包状态失败：{e}"))
}

pub fn stop(params: Value) -> Result<Value, String> {
    let serial = params
        .get("serial")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let warnings = stop_internal(serial.as_deref());
    let mut guard = manager().lock().unwrap_or_else(|e| e.into_inner());
    guard.last_warnings = warnings;
    serde_json::to_value(build_status(&guard)).map_err(|e| format!("序列化抓包状态失败：{e}"))
}

fn stop_internal(override_serial: Option<&str>) -> Vec<String> {
    let mut warnings = Vec::new();
    let engine = {
        let mut guard = manager().lock().unwrap_or_else(|e| e.into_inner());
        guard.engine.take()
    };
    let Some(eng) = engine else {
        return warnings;
    };

    let target_serial = override_serial.map(str::to_string).or(eng.serial);
    if let Some(serial) = target_serial.as_deref() {
        match device_net::resolve_adb() {
            Ok(adb) => {
                if eng.transparent_on || !eng.root_mode.is_empty() {
                    device_net::disable_transparent_redirect(&adb, serial, &eng.root_mode);
                }
                if let Some(bp) = eng.bridge_port {
                    device_net::remove_reverse(&adb, serial, bp);
                }
                if eng.proxy_set {
                    let _ = device_net::clear_proxy(&adb, serial);
                }
                device_net::remove_reverse(&adb, serial, eng.port);
                device_net::remove_dirty_entry(serial);
            }
            Err(err) => warnings.push(format!("停止时未找到 adb，设备代理可能未清理：{err}")),
        }
    }

    let _ = eng.shutdown_tx.send(true);
    eng.proxy_task.abort();
    if let Some(bt) = eng.bridge_task {
        bt.abort();
    }
    if let Ok(mut guard) = manager().lock() {
        if let Ok(mut ports) = guard.bridge_ports.lock() {
            ports.clear();
        }
        let _ = &mut guard;
    }
    warnings
}

pub fn cleanup_device(params: Value) -> Result<Value, String> {
    let serial = required_str(&params, "serial")?;
    let adb = device_net::resolve_adb()?;
    let res = device_net::cleanup_device(&adb, &serial);
    serde_json::to_value(res).map_err(|e| format!("序列化清理结果失败：{e}"))
}

pub fn poll(params: Value) -> Result<Value, String> {
    let since_seq = params.get("sinceSeq").and_then(Value::as_u64);
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(500) as usize;
    let store = {
        let guard = manager().lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&guard.store)
    };
    serde_json::to_value(store.poll(since_seq, limit))
        .map_err(|e| format!("序列化抓包记录失败：{e}"))
}

pub fn detail(params: Value) -> Result<Value, String> {
    let id = params
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| "缺少请求 id".to_string())?;
    let store = {
        let guard = manager().lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&guard.store)
    };
    let detail = store
        .detail(id)
        .ok_or_else(|| format!("未找到请求记录 #{id}"))?;
    serde_json::to_value(detail).map_err(|e| format!("序列化请求详情失败：{e}"))
}

pub fn clear(_params: Value) -> Result<Value, String> {
    let store = {
        let guard = manager().lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&guard.store)
    };
    store.clear();
    Ok(json!({ "ok": true }))
}

pub fn export_flows(params: Value) -> Result<Value, String> {
    let format = params
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("har");
    let redact = params
        .get("redact")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let ids: Option<Vec<u64>> = params
        .get("ids")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_u64).collect());

    let store = {
        let guard = manager().lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&guard.store)
    };
    let records = store.snapshot_records(ids.as_deref());
    if records.is_empty() {
        return Err("没有可导出的抓包记录".to_string());
    }

    let ext = if format == "json" { "json" } else { "har" };
    let default_name = format!(
        "kitova-capture-{}{}.{}",
        device_net::now_ms() / 1000,
        if redact { "-redacted" } else { "" },
        ext
    );

    let out_path = if let Some(raw) = params.get("path").and_then(Value::as_str) {
        PathBuf::from(raw)
    } else {
        let picked = rfd::FileDialog::new()
            .set_title(if redact {
                "导出脱敏抓包文件"
            } else {
                "导出抓包文件"
            })
            .set_file_name(&default_name)
            .add_filter(
                if ext == "har" {
                    "HAR 文件"
                } else {
                    "JSON 文件"
                },
                &[ext],
            )
            .save_file();
        match picked {
            Some(path) => path,
            None => return Ok(json!({ "cancelled": true })),
        }
    };

    let result = export::export_to_file(&records, format, &out_path, redact)?;
    serde_json::to_value(result).map_err(|e| format!("序列化导出结果失败：{e}"))
}

pub fn check_project_hooks(params: Value) -> Result<Value, String> {
    let project_path = required_str(&params, "projectPath")?;
    let status = device_net::check_project_hooks(&project_path);
    serde_json::to_value(status).map_err(|e| format!("序列化检测结果失败：{e}"))
}

pub fn diag_log(_params: Value) -> Result<Value, String> {
    Ok(json!({
        "path": crate::adb::display_path(&device_net::diag_log_path()),
        "content": device_net::read_diag_log_tail(120),
    }))
}

pub fn cleanup() {
    let _ = stop_internal(None);
}

fn required_str(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("缺少 {key}"))
}
