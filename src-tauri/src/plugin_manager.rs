//! 插件管理：`plugin://` 协议资源服务、目录热重载、授权命令。
//!
//! 这里只保留**需要 Tauri 运行时**的部分：
//! - 扫描 / 根目录 → 已下沉到 [`crate::registry::scan`]
//! - 授权记录的读写 → 已下沉到 [`crate::registry::auth`]
//! - 打开插件窗口 + 主线程守卫 → 已拆到 [`crate::plugin_window`]
//!
//! 这样做的收益是依赖方向变干净：注册表不再需要反过来调用本模块，
//! 本模块也不再被能力层 / 热键服务 / 看板反向依赖。

use serde::Serialize;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::core::plugin::{valid_plugin_id, PluginMeta};
use crate::registry::scan;
use crate::registry::{auth, PluginRegistry};

// ---------------- 插件目录热重载 ----------------

/// 把 watcher 事件路径映射到刷新后注册表里的插件 ID。
///
/// 事件可能来自已删除目录（这时 meta 已不存在），但对应窗口会因 registry
/// 里查无此 ID 被关闭；这里只负责找出仍有效且确实被触碰的插件，供重载使用。
fn affected_plugin_ids<R: Runtime>(app: &AppHandle<R>, paths: &[PathBuf]) -> HashSet<String> {
    let paths: Vec<PathBuf> = paths
        .iter()
        .map(|path| path.canonicalize().unwrap_or_else(|_| path.clone()))
        .collect();
    app.state::<PluginRegistry>()
        .list()
        .into_iter()
        .filter(|meta| {
            let dir = meta.dir.canonicalize().unwrap_or_else(|_| meta.dir.clone());
            paths.iter().any(|path| path.starts_with(&dir))
        })
        .map(|meta| meta.id)
        .collect()
}

/// 监控**全部**插件根目录变更（增删改），抖动合并后：
/// 重注册热键 → 向所有窗口广播 `plugins-changed` 事件（前端自动刷新列表）。
///
/// 开发目录也在监控范围内 —— 配合 [`scan::DEV_DIR_ENV`] 才能做到
/// 「在仓库里改代码，宿主自动重载」，而不是每次都复制到 appdata。
pub fn start_plugins_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        use notify::{RecursiveMode, Watcher};
        use std::sync::mpsc;
        use std::time::Duration;

        let roots = scan::plugin_roots(&app);
        if roots.is_empty() {
            eprintln!("[Kitova] 没有可监控的插件目录");
            return;
        }

        let (tx, rx) = mpsc::channel();
        let mut watcher = match notify::recommended_watcher(tx) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("[Kitova] 创建文件监控失败: {e}");
                return;
            }
        };

        let mut watching = 0usize;
        for root in roots {
            let scan::PluginRoot { dir, kind } = root;
            match watcher.watch(&dir, RecursiveMode::Recursive) {
                Ok(()) => {
                    watching += 1;
                    eprintln!(
                        "[Kitova] 插件目录监控已启动（{}）: {}",
                        kind.label(),
                        dir.display()
                    );
                }
                // 系统 / 开发目录不存在是常见的（尚未物化 / 还没建），只提示不中断
                Err(e) if kind != scan::RootKind::Installed => {
                    eprintln!(
                        "[Kitova] 跳过{}插件目录监控 {}: {e}",
                        kind.label(),
                        dir.display()
                    );
                }
                Err(e) => {
                    eprintln!("[Kitova] 监控插件目录失败 {}: {e}", dir.display());
                    return;
                }
            }
        }
        if watching == 0 {
            eprintln!("[Kitova] 没有任何插件目录进入监控");
            return;
        }

        loop {
            if crate::shutdown::is_shutting_down() {
                eprintln!("[Kitova] 插件目录监控已停止（宿主退出）");
                return;
            }
            // 用带超时的 recv 而不是阻塞 recv：给它一个检查退出标志的机会。
            // 阻塞版只能随进程一起消失，退出期间还可能去读正在回收的注册表。
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Ok(first)) => {
                    let mut changed_paths = first.paths;
                    // 抖动合并：700ms 内的后续事件视为同一次变更
                    while let Ok(Ok(event)) = rx.recv_timeout(Duration::from_millis(700)) {
                        changed_paths.extend(event.paths);
                    }
                    std::thread::sleep(Duration::from_millis(250)); // 等文件写完

                    eprintln!("[Kitova] 检测到插件目录变更，重新加载...");
                    match app.state::<PluginRegistry>().refresh(&app) {
                        Ok(n) => eprintln!("[Kitova] 插件注册表已刷新：{n} 个插件"),
                        Err(e) => eprintln!("[Kitova] 插件注册表刷新失败: {e}"),
                    }
                    if let Err(e) = crate::service::hotkey::register_all(&app) {
                        eprintln!("[Kitova] 热键重注册失败: {e}");
                    }
                    let affected_ids = affected_plugin_ids(&app, &changed_paths);
                    crate::plugin_window::reconcile_plugin_windows_for(&app, &affected_ids);
                    crate::bus::plugins_changed(&app, app.state::<PluginRegistry>().len());
                }
                Ok(Err(error)) => {
                    eprintln!("[Kitova] 插件目录监控事件失败: {error}");
                    continue;
                }
                // 到这里说明 watcher 已被丢弃、通道永久断开 —— 再循环就是每 2 秒
                // 一次的空转，而且热重载本来也不会恢复了。结束线程并把原因说清楚。
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                // 到这里说明 watcher 已被丢弃、通道永久断开 —— 再循环就是空转，
                // 而且热重载本来也不会恢复了。结束线程并把原因说清楚。
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    eprintln!("[Kitova] 插件目录监控已断开，热重载停止");
                    return;
                }
            }
        }
    });
}

// ---------------- Tauri commands ----------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginListItem {
    #[serde(flatten)]
    plugin: PluginMeta,
    disabled: bool,
}

#[tauri::command]
pub fn list_plugins(app: AppHandle) -> Result<Vec<PluginListItem>, String> {
    let disabled = crate::store::plugin_state::disabled_ids(&app);
    Ok(app
        .state::<PluginRegistry>()
        .list()
        .into_iter()
        .map(|plugin| {
            let disabled = !plugin.system && disabled.iter().any(|id| id == &plugin.id);
            PluginListItem { plugin, disabled }
        })
        .collect())
}

/// 授权插件：把清单声明的权限写入授权记录
#[tauri::command]
pub fn grant_plugin(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    if !valid_plugin_id(&id) {
        return Err(format!("非法插件 ID '{id}'"));
    }
    let registry = app.state::<PluginRegistry>();
    let meta = registry
        .get(&id)
        .ok_or_else(|| format!("未找到插件 '{id}'"))?;
    if meta.system {
        return Err("系统插件由宿主提供，无需授权".into());
    }
    let mut auth_map = auth::load_auth(&app)?;
    auth_map.insert(id.clone(), meta.permissions.clone());
    auth::save_auth(&app, &auth_map)?;
    registry.set_granted(&id, meta.permissions.clone());
    crate::dynamic_features::spawn_ensure_window(app.clone(), id.clone());
    crate::native::spawn_background_sidecar(app.clone(), id.clone());

    // 授权后热键可能变化，立即刷新注册
    if let Err(e) = crate::service::hotkey::register_all(&app) {
        eprintln!("[Kitova] 授权后热键刷新失败: {e}");
    }
    crate::bus::plugins_changed(&app, registry.len());
    Ok(meta.permissions)
}

/// 插件级启用 / 停用。禁用保留授权与功能开关，只停止运行面。
#[tauri::command]
pub fn set_plugin_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    if !valid_plugin_id(&id) {
        return Err(format!("非法插件 ID '{id}'"));
    }
    let registry = app.state::<PluginRegistry>();
    let meta = registry
        .get(&id)
        .ok_or_else(|| format!("未找到插件 '{id}'"))?;
    if meta.system {
        return Err("系统插件随宿主运行，不能单独停用".into());
    }

    crate::store::plugin_state::set_disabled(&app, &id, !enabled)?;
    if !enabled {
        close_plugin_runtime(&app, &id);
    } else {
        crate::dynamic_features::spawn_ensure_window(app.clone(), id.clone());
        crate::native::spawn_background_sidecar(app.clone(), id.clone());
    }
    if let Err(e) = crate::service::hotkey::register_all(&app) {
        eprintln!("[Kitova] 插件启用状态变更后热键刷新失败: {e}");
    }
    crate::bus::plugins_changed(&app, registry.len());
    crate::bus::toolbox_changed(&app, crate::store::toolbox::load(&app).total_disabled());
    Ok(())
}

/// 资源监控页的快捷关闭：关闭插件全部运行时窗口与 sidecar，但保留授权和启用状态。
#[tauri::command]
pub fn plugin_runtime_close(app: AppHandle, id: String) -> Result<usize, String> {
    if !valid_plugin_id(&id) {
        return Err(format!("非法插件 ID '{id}'"));
    }
    let registry = app.state::<PluginRegistry>();
    let meta = registry
        .get(&id)
        .ok_or_else(|| format!("未找到插件 '{id}'"))?;
    if meta.system {
        return Err("系统插件随宿主运行，不能单独关闭".into());
    }
    let closed = crate::plugin_window::close_plugin_all_windows(&app, &id);
    eprintln!("[Kitova] 快捷关闭插件 '{id}'：关闭 {closed} 个运行时窗口");
    crate::bus::toolbox_changed(&app, crate::store::toolbox::load(&app).total_disabled());
    Ok(closed)
}

/// 关闭插件窗口并立即回收 sidecar（窗口事件也会回收一次，重复调用是安全的）。
fn close_plugin_runtime<R: Runtime>(app: &AppHandle<R>, id: &str) {
    crate::plugin_window::close_plugin_window(app, id);
    crate::dynamic_features::clear_plugin(app, id);
}

/// 撤销授权（下次打开需重新授权）。
///
/// 系统插件不参与授权链路，因此不可撤销 —— 它本来就不需要同意，
/// 「撤销」只会得到一个人为制造的坏状态。
#[tauri::command]
pub fn revoke_plugin(app: AppHandle, id: String) -> Result<(), String> {
    if app
        .state::<PluginRegistry>()
        .get(&id)
        .map(|m| m.system)
        .unwrap_or(false)
    {
        return Err("系统插件由宿主提供，不可撤销".into());
    }
    let mut auth_map = auth::load_auth(&app)?;
    auth_map.remove(&id);
    auth::save_auth(&app, &auth_map)?;
    app.state::<PluginRegistry>().set_granted(&id, Vec::new());

    // 若插件窗口 / sidecar 还活着，立即回收
    close_plugin_runtime(&app, &id);

    // 撤销后热键立即失效
    if let Err(e) = crate::service::hotkey::register_all(&app) {
        eprintln!("[Kitova] 撤销授权后热键刷新失败: {e}");
    }
    crate::bus::plugins_changed(&app, app.state::<PluginRegistry>().len());
    Ok(())
}

/// 从已安装插件目录卸载插件。
///
/// - 系统插件 / 开发目录插件拒绝卸载；
/// - 先关闭窗口、回收 sidecar，再删除目录；
/// - 授权记录同步清除；
/// - 默认保留 `toolbox.json` 与插件存储；用户选择不保留时才删除。
#[tauri::command]
pub fn remove_plugin(app: AppHandle, id: String, keep_data: bool) -> Result<String, String> {
    if !valid_plugin_id(&id) {
        return Err(format!("非法插件 ID '{id}'"));
    }
    let meta = app
        .state::<PluginRegistry>()
        .get(&id)
        .ok_or_else(|| format!("未找到插件 '{id}'"))?;
    if meta.system {
        return Err("系统插件随宿主分发，不能卸载".into());
    }
    if meta.dev {
        return Err("这是开发目录插件，请从 KITOVA_PLUGIN_DIR 对应的源码目录移除".into());
    }

    let dest = scan::plugins_dir(&app)?.join(&id);
    close_plugin_runtime(&app, &id);

    if dest.exists() {
        fs::remove_dir_all(&dest)
            .map_err(|e| format!("删除插件目录失败 {}: {e}", dest.display()))?;
    }

    let mut auth_map = auth::load_auth(&app)?;
    if auth_map.remove(&id).is_some() {
        auth::save_auth(&app, &auth_map)?;
    }
    if let Err(e) = crate::store::plugin_state::set_disabled(&app, &id, false) {
        eprintln!("[Kitova] 清理插件停用记录失败: {e}");
    }

    let mut cleanup_error = None;
    if !keep_data {
        if let Err(e) = crate::capability::storage::remove_plugin_data(&app, &id) {
            cleanup_error = Some(e);
        }
        if let Err(e) = crate::store::toolbox::update(&app, |prefs| prefs.clear_plugin(&id)) {
            cleanup_error.get_or_insert(e);
        }
    }

    let registry = app.state::<PluginRegistry>();
    registry.refresh(&app)?;
    if let Err(e) = crate::service::hotkey::register_all(&app) {
        eprintln!("[Kitova] 卸载后热键刷新失败: {e}");
    }
    crate::bus::plugins_changed(&app, registry.len());
    crate::bus::toolbox_changed(&app, crate::store::toolbox::load(&app).total_disabled());
    if let Some(error) = cleanup_error {
        return Err(format!(
            "插件「{}」已卸载，但部分数据清理失败：{error}",
            meta.name
        ));
    }
    Ok(if keep_data {
        format!("已卸载插件「{}」，插件数据已保留", meta.name)
    } else {
        format!("已卸载插件「{}」，插件数据已删除", meta.name)
    })
}

/// 仅主窗口可调。
///
/// **ACL 已经挡住插件窗口**：`open_plugins_dir` 只授权给 `default.json` 覆盖的
/// 宿主窗口（`main` / `quick`），插件窗口调用会拿到
/// `Command 'open_plugins_dir' not allowed by ACL`（见 docs/ARCHITECTURE.md §4.1）。
///
/// 这里的 label 检查是**第二层冗余**，保留成本只有三行，但能兜住两类意外：
/// 有人把 `allow-open-plugins-dir` 加进 `plugin.json`，或加了通配 capability。
#[tauri::command]
pub fn open_plugins_dir(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("该命令仅限主窗口调用".into());
    }
    let dir = scan::plugins_dir(&app)?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

// ---------------- plugin:// 协议服务 ----------------

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

/// 动作通道脚本：插件页面引一行 `<script src="/__kitova/actions.js"></script>`
/// 即获得 `KitovaAction.onRun(cb)`。
///
/// 为什么由宿主提供而不是让插件自己写：**两个入口的差异不该泄漏给插件作者**。
/// 「宿主打开窗口要它执行某动作」有两种情形 ——
/// 窗口是新建的（动作随 URL 的 `kt_action` 一起来）还是已经开着（宿主直接派发事件）。
/// 插件只关心「有人要我跑这个功能」，把两种入口统一收在这里。
///
/// 与窗口注入的初始化脚本同一套路：动态生成、宿主升级即全体跟上，
/// 路径在保留命名空间 `__kitova/` 下。
const ACTION_BRIDGE_JS: &str = r#"/* Kitova 功能通道（宿主动态提供，勿自行缓存版本） */
(function () {
  "use strict";
  function createChannel(eventName, queryKey) {
    var handlers = [];
    var queue = [];
    function dispatch(id) {
      if (typeof id !== "string" || !id) return;
      if (!handlers.length) {
        // 处理函数还没注册：先存着，注册时补发（页面自己决定何时注册）
        queue.push(id);
        return;
      }
      for (var i = 0; i < handlers.length; i++) {
        try {
          handlers[i](id);
        } catch (e) {
          console.error("[Kitova] 功能处理失败:", e);
        }
      }
    }
    // 入口一：新建窗口 / 导航后，宿主把功能 ID 写进 URL
    try {
      var first = new URLSearchParams(location.search).get(queryKey);
      if (first) dispatch(first);
    } catch (e) {
      /* 老浏览器没有 URLSearchParams 就算了，事件入口仍然可用 */
    }
    // 入口二：窗口已经开着 —— 宿主直接派发事件（不重新加载，插件状态不丢）
    window.addEventListener(eventName, function (e) {
      if (e && e.detail) dispatch(e.detail.id);
    });
    return {
      onOpen: function (cb) {
        if (typeof cb !== "function") return;
        handlers.push(cb);
        while (queue.length) {
          try {
            cb(queue.shift());
          } catch (e) {
            console.error("[Kitova] 功能处理失败:", e);
          }
        }
      },
    };
  }

  function normalizeResult(value) {
    if (typeof value === "string") return { ok: true, message: value };
    if (value && typeof value === "object") {
      return {
        ok: value.ok !== false,
        message: typeof value.message === "string" ? value.message : null,
      };
    }
    return { ok: true, message: null };
  }

  function invokeResult(requestId, value) {
    var api = window.__TAURI__;
    if (!api || !api.core || typeof api.core.invoke !== "function") return;
    api.core
      .invoke("plugin_action_result", {
        requestId: requestId,
        result: normalizeResult(value),
      })
      .catch(function (error) {
        console.error("[Kitova] 回传动作结果失败:", error);
      });
  }

  var seenRequests = Object.create(null);

  function createActionChannel(eventName, queryKey) {
    var handlers = [];
    var queue = [];

    function dispatch(id, requestId, entryId) {
      if (typeof id !== "string" || !id) return;
      requestId = typeof requestId === "string" ? requestId : "";
      entryId = typeof entryId === "string" ? entryId : "";
      if (requestId) {
        if (seenRequests[requestId]) return;
        seenRequests[requestId] = true;
      }
      if (!handlers.length) {
        queue.push({ id: id, requestId: requestId, entryId: entryId });
        return;
      }
      runHandlers(handlers, id, requestId, entryId);
    }

    function runHandlers(list, id, requestId, entryId) {
      var values = [];
      var pending = 0;
      var settled = false;

      function finish() {
        if (settled) return;
        settled = true;
        if (!requestId) return;
        var value;
        for (var i = 0; i < values.length; i++) {
          if (values[i] !== undefined) {
            value = values[i];
            break;
          }
        }
        invokeResult(requestId, value === undefined ? { ok: true } : value);
      }

      function fail(error) {
        if (settled) return;
        settled = true;
        if (requestId) {
          invokeResult(requestId, {
            ok: false,
            message: String((error && error.message) || error),
          });
        } else {
          console.error("[Kitova] 功能处理失败:", error);
        }
      }

      for (var i = 0; i < list.length; i++) {
        try {
          var returned = list[i](id, {
            requestId: requestId,
            entryId: entryId,
            respond: function (value) {
              if (requestId) invokeResult(requestId, value);
            },
          });
          if (returned && typeof returned.then === "function") {
            pending += 1;
            (function (promise) {
              promise.then(
                function (value) {
                  values.push(value);
                  pending -= 1;
                  if (pending === 0) finish();
                },
                fail,
              );
            })(returned);
          } else if (returned !== undefined) {
            values.push(returned);
          }
        } catch (error) {
          fail(error);
          return;
        }
      }
      if (pending === 0) finish();
    }

    try {
      var params = new URLSearchParams(location.search);
      var first = params.get(queryKey);
      if (first) {
        dispatch(
          first,
          params.get("kt_request") || "",
          params.get("kt_entry") || "",
        );
      }
    } catch (e) {
      /* 老浏览器没有 URLSearchParams 就算了，事件入口仍然可用 */
    }
    window.addEventListener(eventName, function (e) {
      if (e && e.detail) {
        dispatch(
          e.detail.id,
          e.detail.requestId || "",
          e.detail.entryId || "",
        );
      }
    });

    return {
      onOpen: function (cb) {
        if (typeof cb !== "function") return;
        handlers.push(cb);
        while (queue.length) {
          var pending = queue.shift();
          runHandlers(handlers, pending.id, pending.requestId, pending.entryId);
        }
      },
      respond: function (requestId, value) {
        if (typeof requestId === "string" && requestId) {
          invokeResult(requestId, value);
        }
      },
    };
  }

  var action = createActionChannel("kitova:action", "kt_action");
  var feature = createChannel("kitova:feature", "kt_feature");
  window.KitovaAction = {
    /** 注册 action 处理函数；注册之前到达的动作会补发。headless 动作可返回结果。 */
    onRun: action.onOpen,
    /** 原始事件处理函数可手动回传 headless 动作结果。 */
    respond: action.respond,
  };
  window.KitovaFeature = {
    /** 注册 module feature 切换处理函数；注册之前的打开请求会补发 */
    onOpen: feature.onOpen,
  };
})();
"#;

/// 动态功能入口桥：后台页调用 `KitovaDynamicFeatures.register([...])` 上报条目。
///
/// 条目结构：`{ id, name, description?, icon?, featureId }`，`featureId` 必须指向
/// 本插件静态 features 中可执行的功能。
const DYNAMIC_FEATURES_BRIDGE_JS: &str = r#"/* Kitova 动态功能入口（宿主动态提供，勿自行缓存版本） */
(function () {
  "use strict";
  function invokeHost(command, payload) {
    var api = window.__TAURI__;
    if (!api || !api.core || typeof api.core.invoke !== "function") {
      return Promise.reject(new Error("Kitova 宿主能力不可用"));
    }
    return api.core.invoke(command, payload || {});
  }
  window.KitovaDynamicFeatures = {
    /** 用本次列表整体替换本插件的动态入口；传空数组即清空。 */
    register: function (entries) {
      return invokeHost("dynamic_features_register", {
        entries: Array.isArray(entries) ? entries : [],
      });
    },
    /** 清空本插件已注册的动态入口。 */
    clear: function () {
      return invokeHost("dynamic_features_register", { entries: [] });
    },
  };
})();
"#;

/// 快捷面板输入通知通道。
///
/// 只通知“有一份输入可取”，不把内容直接塞进 URL 或事件载荷。插件收到 id 后
/// 通过 `quick_input_take` 能力桥按权限、功能和窗口身份一次性取走。
const QUICK_INPUT_BRIDGE_JS: &str = r#"/* Kitova 快捷面板输入通道（宿主动态提供） */
(function () {
  "use strict";
  var handlers = [];
  var queue = [];
  function deliver(value) {
    var id = value && typeof value.id === "string" ? value.id : "";
    if (!id) return;
    if (!handlers.length) {
      queue.push(id);
      return;
    }
    for (var i = 0; i < handlers.length; i++) {
      try {
        handlers[i]({ id: id });
      } catch (e) {
        console.error("[Kitova] 快捷输入处理失败:", e);
      }
    }
  }
  try {
    var first = new URLSearchParams(location.search).get("kt_input");
    if (first) deliver({ id: first });
  } catch (e) {
    /* URLSearchParams 不可用时，Host Shell 的事件入口仍可用 */
  }
  window.addEventListener("kitova:input", function (event) {
    deliver(event && event.detail);
  });
  window.KitovaQuickInput = {
    /** 注册快捷输入处理函数；注册前到达的输入会补发。 */
    onAvailable: function (cb) {
      if (typeof cb !== "function") return;
      handlers.push(cb);
      while (queue.length) {
        try {
          cb({ id: queue.shift() });
        } catch (e) {
          console.error("[Kitova] 快捷输入处理失败:", e);
        }
      }
    },
  };
})();
"#;

/// Host Chrome 通道：插件内容向宿主 Shell 提交标题栏页签、Footer 模型和关闭请求。
///
/// 由 `plugin://` 响应自动注入到每个 HTML 页面，插件无需复制脚本或直接操作宿主 DOM。
const CHROME_BRIDGE_JS: &str = r#"/* Kitova Chrome + Window + Launcher Provider（宿主动态提供） */
(function () {
  "use strict";
  var tabHandlers = [];
  var beforeCloseHandlers = [];
  var launcherHandlers = [];
  var launcherPageToken = newLauncherPageToken();
  var launcherPageUrl = String(location.href || "");
  var launcherProvider = null;
  var launcherQueryId = "";
  var launcherAbort = null;
  var launcherRequests = Object.create(null);
  var launcherRequestSequence = 0;
  var windowQueries = Object.create(null);
  var windowQuerySequence = 0;
  var inShell = window.parent && window.parent !== window;

  function newLauncherPageToken() {
    try {
      if (window.crypto && typeof window.crypto.randomUUID === "function") {
        return window.crypto.randomUUID().replace(/-/g, "");
      }
      if (window.crypto && typeof window.crypto.getRandomValues === "function") {
        var bytes = new Uint8Array(16);
        window.crypto.getRandomValues(bytes);
        return Array.prototype.map
          .call(bytes, function (byte) {
            return byte.toString(16).padStart(2, "0");
          })
          .join("");
      }
    } catch (_) {
      /* 老 WebView 回退到非安全随机值；token 不是权限凭证 */
    }
    return (
      Date.now().toString(36) +
      Math.random().toString(36).slice(2) +
      Math.random().toString(36).slice(2)
    );
  }

  function post(type, payload) {
    if (!inShell) return;
    window.parent.postMessage(
      { source: "kitova-plugin", type: type, payload: payload || null },
      "*",
    );
  }

  function invokeHost(command, payload) {
    var api = window.__TAURI__;
    if (!api || !api.core || typeof api.core.invoke !== "function") {
      return Promise.reject(new Error("Kitova 宿主能力不可用"));
    }
    return api.core.invoke(command, payload || {});
  }

  function requestHost(type, command, payload) {
    if (!inShell) return invokeHost(command, payload);
    return new Promise(function (resolve, reject) {
      var requestId = "launcher-" + ++launcherRequestSequence;
      launcherRequests[requestId] = { resolve: resolve, reject: reject };
      var request = { requestId: requestId };
      Object.keys(payload || {}).forEach(function (key) {
        request[key] = payload[key];
      });
      post(type, request);
    });
  }

  function notifyPageReady() {
    var payload = { pageToken: launcherPageToken, pageUrl: launcherPageUrl };
    if (inShell) {
      post("launcher-page-ready", payload);
      return;
    }
    invokeHost("launcher_page_ready", payload).catch(function (error) {
      console.error("[Kitova] provider 页面清理失败:", error);
    });
  }

  function cancelLauncherQuery(payload) {
    if (payload) {
      if (
        payload.pageToken !== launcherPageToken ||
        payload.queryId !== launcherQueryId ||
        !launcherProvider ||
        payload.registrationId !== launcherProvider.registrationId ||
        (payload.pageUrl && payload.pageUrl !== launcherPageUrl)
      ) {
        return;
      }
    }
    if (launcherAbort) {
      launcherAbort.abort();
      launcherAbort = null;
    }
    launcherQueryId = "";
  }

  function rotateLauncherScope() {
    cancelLauncherQuery();
    launcherProvider = null;
    launcherPageToken = newLauncherPageToken();
    launcherPageUrl = String(location.href || "");
    notifyPageReady();
  }

  // 宿主 Feature / action 切换前会调用它；旧 provider 必须先失效。
  window.__KitovaRotateLauncherScope = rotateLauncherScope;

  function deliverLauncherActivation(payload) {
    if (!payload || typeof payload.id !== "string" || !payload.id) return;
    if (payload.pageToken !== launcherPageToken) return;
    if (payload.queryId !== launcherQueryId) return;
    if (!launcherProvider || payload.registrationId !== launcherProvider.registrationId) return;
    if (payload.pageUrl && payload.pageUrl !== launcherPageUrl) return;
    for (var i = 0; i < launcherHandlers.length; i++) {
      try {
        launcherHandlers[i](payload.id);
      } catch (error) {
        console.error("[Kitova] 快捷结果激活失败:", error);
      }
    }
  }

  function postLauncherQueryResponse(queryId, registrationId, pageToken, pageUrl, items) {
    var payload = {
      queryId: queryId,
      registrationId: registrationId,
      pageToken: pageToken,
      pageUrl: pageUrl,
      items: items,
    };
    if (inShell) {
      post("launcher-query-response", payload);
    } else {
      invokeHost("launcher_query_response", payload).catch(function (error) {
        console.error("[Kitova] provider 结果提交失败:", error);
      });
    }
  }

  function postLauncherQueryError(queryId, registrationId, pageToken, pageUrl, message) {
    var payload = {
      queryId: queryId,
      registrationId: registrationId,
      pageToken: pageToken,
      pageUrl: pageUrl,
      message: String(message || "provider 查询失败"),
    };
    if (inShell) {
      post("launcher-query-error", payload);
    } else {
      invokeHost("launcher_query_error", payload).catch(function (error) {
        console.error("[Kitova] provider 错误提交失败:", error);
      });
    }
  }

  function handleLauncherQuery(payload) {
    if (!payload || typeof payload.queryId !== "string" || !payload.queryId) return;
    if (typeof payload.registrationId !== "number") return;
    if (payload.pageToken !== launcherPageToken || payload.pageUrl !== launcherPageUrl) return;
    if (typeof payload.query !== "string" || !payload.query.trim()) return;
    if (!launcherProvider) {
      postLauncherQueryError(
        payload.queryId,
        payload.registrationId,
        payload.pageToken,
        payload.pageUrl,
        "provider 未注册",
      );
      return;
    }
    if (payload.registrationId !== launcherProvider.registrationId) return;

    cancelLauncherQuery();
    var controller = new AbortController();
    var provider = launcherProvider;
    var registrationId = provider.registrationId;
    launcherAbort = controller;
    launcherQueryId = payload.queryId;
    Promise.resolve()
      .then(function () {
        return provider.search(payload.query, { signal: controller.signal });
      })
      .then(function (items) {
        if (
          launcherQueryId !== payload.queryId ||
          launcherAbort !== controller ||
          !launcherProvider ||
          launcherProvider.registrationId !== registrationId
        ) {
          return;
        }
        if (!Array.isArray(items)) {
          throw new TypeError("KitovaLauncher provider.search 必须返回结果数组");
        }
        postLauncherQueryResponse(
          payload.queryId,
          registrationId,
          payload.pageToken,
          payload.pageUrl,
          items,
        );
      })
      .catch(function (error) {
        if (
          launcherQueryId !== payload.queryId ||
          launcherAbort !== controller ||
          !launcherProvider ||
          launcherProvider.registrationId !== registrationId
        ) {
          return;
        }
        postLauncherQueryError(
          payload.queryId,
          registrationId,
          payload.pageToken,
          payload.pageUrl,
          error,
        );
      });
  }

  function registerLauncherProvider(provider) {
    if (
      !provider ||
      typeof provider.name !== "string" ||
      !provider.name.trim() ||
      typeof provider.search !== "function"
    ) {
      return Promise.reject(new TypeError("KitovaLauncher.registerProvider 需要 { name, search }"));
    }
    cancelLauncherQuery();
    var pageToken = launcherPageToken;
    var pageUrl = launcherPageUrl;
    return requestHost("launcher-register-provider", "launcher_register_provider", {
      name: provider.name,
      pageToken: pageToken,
      pageUrl: pageUrl,
    }).then(function (registrationId) {
      if (typeof registrationId !== "number") {
        throw new Error("宿主没有返回 provider registration id");
      }
      launcherProvider = {
        name: provider.name,
        search: provider.search,
        registrationId: registrationId,
        pageToken: pageToken,
        pageUrl: pageUrl,
      };
      return function dispose() {
        if (
          !launcherProvider ||
          launcherProvider.registrationId !== registrationId ||
          launcherProvider.pageToken !== pageToken
        ) {
          return Promise.resolve();
        }
        launcherProvider = null;
        cancelLauncherQuery();
        return requestHost("launcher-unregister-provider", "launcher_unregister_provider", {
          registrationId: registrationId,
          pageToken: pageToken,
        }).then(function () {
          return undefined;
        });
      };
    });
  }

  function postCloseResponse(id, allowed) {
    post("close-response", { id: id, allowed: allowed === true });
  }

  function runBeforeClose(id) {
    var index = 0;
    function next() {
      if (index >= beforeCloseHandlers.length) {
        postCloseResponse(id, true);
        return;
      }
      var handler = beforeCloseHandlers[index++];
      var result;
      try {
        result = handler({ id: id });
      } catch (error) {
        console.error("[Kitova] 关闭前检查失败:", error);
        next();
        return;
      }
      Promise.resolve(result).then(
        function (allowed) {
          if (allowed === false) {
            postCloseResponse(id, false);
            return;
          }
          next();
        },
        function (error) {
          console.error("[Kitova] 关闭前检查失败:", error);
          next();
        },
      );
    }
    next();
  }

  function currentTauriWindow() {
    try {
      var api = window.__TAURI__;
      if (api && api.window && typeof api.window.getCurrentWindow === "function") {
        return api.window.getCurrentWindow();
      }
    } catch (_) {
      /* 非 Tauri 环境 */
    }
    return null;
  }

  function invokeTauriWindow(method, args) {
    var api = window.__TAURI__;
    if (!api || !api.core || typeof api.core.invoke !== "function") {
      return Promise.reject(new Error("窗口能力不可用"));
    }
    var commands = {
      destroy: "destroy",
      minimize: "minimize",
      toggleMaximize: "toggle_maximize",
      setAlwaysOnTop: "set_always_on_top",
      isMaximized: "is_maximized",
      isAlwaysOnTop: "is_always_on_top",
    };
    return api.core.invoke("plugin:window|" + (commands[method] || method), args || {});
  }

  function callTauriWindow(method, args) {
    var win = currentTauriWindow();
    if (win && typeof win[method] === "function") {
      try {
        return Promise.resolve(win[method](args));
      } catch (error) {
        return Promise.reject(error);
      }
    }
    return invokeTauriWindow(method, args);
  }

  function hostQuery(method) {
    return new Promise(function (resolve, reject) {
      if (!inShell) {
        reject(new Error("Host 窗口能力不可用"));
        return;
      }
      var requestId = "window-" + ++windowQuerySequence;
      var timer = window.setTimeout(function () {
        delete windowQueries[requestId];
        reject(new Error("窗口状态查询超时"));
      }, 1500);
      windowQueries[requestId] = {
        resolve: function (value) {
          window.clearTimeout(timer);
          resolve(value);
        },
        reject: function (error) {
          window.clearTimeout(timer);
          reject(error);
        },
      };
      post("window-query", { requestId: requestId, method: method });
    });
  }

  function hostAction(action, extra) {
    if (!inShell) return Promise.reject(new Error("Host 窗口能力不可用"));
    var payload = { action: action };
    if (extra) {
      Object.keys(extra).forEach(function (key) {
        payload[key] = extra[key];
      });
    }
    post("request", payload);
    return Promise.resolve();
  }

    var themeHandlers = [];
    var appliedThemeTokens = [];
    var currentThemeSnapshot = normalizeThemeSnapshot(window.__KITOVA_INITIAL_THEME__);

    function isSafeThemeTokenKey(key) {
      return typeof key === "string" && /^--kt-[a-z0-9-]+$/.test(key);
    }

    function isSafeThemeTokenValue(value) {
      if (typeof value !== "string") return false;
      var trimmed = value.trim();
      if (!trimmed || trimmed.length > 512) return false;
      if (/[;{}<>]/.test(trimmed)) return false;
      var lower = trimmed.toLowerCase();
      return lower.indexOf("url(") < 0 && lower.indexOf("expression(") < 0 && lower.indexOf("@import") < 0;
    }

    function normalizeThemeSnapshot(raw) {
      if (!raw || typeof raw !== "object") return null;
      var theme = raw.theme === "dark" || raw.theme === "light" ? raw.theme : null;
      if (!theme) return null;
      var policy = raw.policy === "follow-host" || raw.policy === "custom" ? raw.policy : "mode-only";
      var snapshot = { theme: theme, policy: policy };
      if (raw.skin === "default" || raw.skin === "acrylic" || raw.skin === "liquid-glass" || raw.skin === "custom") {
        snapshot.skin = raw.skin;
      }
      if (typeof raw.skinId === "string" && raw.skinId) {
        snapshot.skinId = raw.skinId;
      }
      if (typeof raw.backdrop === "boolean") {
        snapshot.backdrop = raw.backdrop;
      }
      if (typeof raw.opacity === "number" && isFinite(raw.opacity)) {
        snapshot.opacity = Math.min(100, Math.max(35, Math.round(raw.opacity)));
      }
      if (raw.tokens && typeof raw.tokens === "object" && !Array.isArray(raw.tokens)) {
        var tokens = {};
        var count = 0;
        Object.keys(raw.tokens).forEach(function (key) {
          if (count >= 256) return;
          var normalizedKey = key.trim().toLowerCase();
          var val = raw.tokens[key];
          if (isSafeThemeTokenKey(normalizedKey) && isSafeThemeTokenValue(val)) {
            tokens[normalizedKey] = val.trim();
            count += 1;
          }
        });
        snapshot.tokens = tokens;
      }
      return snapshot;
    }

    function cloneThemeSnapshot(snapshot) {
      if (!snapshot) return null;
      var copy = Object.assign({}, snapshot);
      if (snapshot.tokens) copy.tokens = Object.assign({}, snapshot.tokens);
      return copy;
    }

    function clearHostTheme(target) {
      var el = target || document.documentElement;
      if (!el) return;
      for (var i = 0; i < appliedThemeTokens.length; i++) {
        el.style.removeProperty(appliedThemeTokens[i]);
      }
      appliedThemeTokens = [];
      delete el.dataset.skinId;
      delete el.dataset.skin;
      delete el.dataset.standaloneBackdrop;
    }

    function applyHostTheme(target, snapshot) {
      var el = target || document.documentElement;
      var data = snapshot || currentThemeSnapshot;
      if (!el || !data) return;
      clearHostTheme(el);
      el.dataset.theme = data.theme;
      el.style.colorScheme = data.theme;
      if (data.skin) el.dataset.skin = data.skin;
      if (data.skin === "custom" && data.skinId) el.dataset.skinId = data.skinId;
      if (typeof data.backdrop === "boolean") {
        el.dataset.standaloneBackdrop = data.backdrop ? "on" : "off";
      }
      if (typeof data.opacity === "number") {
        el.style.setProperty("--kt-standalone-opacity", String(data.opacity / 100));
        appliedThemeTokens.push("--kt-standalone-opacity");
      }
      if (data.tokens) {
        Object.keys(data.tokens).forEach(function (key) {
          el.style.setProperty(key, data.tokens[key]);
          if (appliedThemeTokens.indexOf(key) < 0) appliedThemeTokens.push(key);
        });
      }
    }

    function handleThemeSnapshot(raw, shouldDispatch) {
      var snapshot = normalizeThemeSnapshot(raw);
      if (!snapshot) return;
      currentThemeSnapshot = snapshot;
      if (snapshot.policy === "follow-host") {
        applyHostTheme(document.documentElement, snapshot);
      }
      for (var i = 0; i < themeHandlers.length; i++) {
        try {
          themeHandlers[i](cloneThemeSnapshot(snapshot));
        } catch (e) {
          console.error("[Kitova] 主题回调执行失败:", e);
        }
      }
      if (shouldDispatch) {
        window.dispatchEvent(
          new CustomEvent("kitova:theme", { detail: cloneThemeSnapshot(snapshot) }),
        );
      }
    }

    window.KitovaTheme = {
      get: function () {
        return cloneThemeSnapshot(currentThemeSnapshot);
      },
      onChange: function (handler) {
        if (typeof handler !== "function") return function () {};
        themeHandlers.push(handler);
        return function () {
          var index = themeHandlers.indexOf(handler);
          if (index >= 0) themeHandlers.splice(index, 1);
        };
      },
      apply: function (target) {
        applyHostTheme(target, currentThemeSnapshot);
      },
      clear: function (target) {
        clearHostTheme(target);
      },
    };

    if (currentThemeSnapshot && currentThemeSnapshot.policy === "follow-host") {
      applyHostTheme(document.documentElement, currentThemeSnapshot);
    }

    window.addEventListener("kitova:theme", function (event) {
      var detail = event && event.detail;
      if (!detail || typeof detail !== "object") return;
      var incoming = normalizeThemeSnapshot(detail);
      if (!incoming) return;
      currentThemeSnapshot = incoming;
      if (incoming.policy === "follow-host") {
        applyHostTheme(document.documentElement, incoming);
      }
    });

  window.addEventListener("message", function (event) {
    var data = event && event.data;
    if (event.source !== window.parent || !data || data.source !== "kitova-host") return;
    // 主题消息不携带 id，必须在通用 id 守卫之前处理，否则会被静默丢弃。
    if (data.type === "theme") {
      var themePayload = data.payload || {};
      var theme = themePayload.theme;
      if (theme === "light" || theme === "dark") {
        handleThemeSnapshot(themePayload, true);
      }
      return;
    }

    if (data.type === "window-query-response") {
      var queryPayload = data.payload || {};
      var pending = windowQueries[queryPayload.requestId];
      if (!pending) return;
      delete windowQueries[queryPayload.requestId];
      if (queryPayload.ok === true) pending.resolve(queryPayload.value);
      else pending.reject(new Error(queryPayload.error || "窗口状态查询失败"));
      return;
    }

    if (
      data.type === "launcher-register-provider-response" ||
      data.type === "launcher-unregister-provider-response"
    ) {
      var response = data.payload || {};
      var request = launcherRequests[response.requestId];
      if (!request) return;
      delete launcherRequests[response.requestId];
      if (response.ok === true) request.resolve(response.value);
      else request.reject(new Error(response.error || "provider 注册失败"));
      return;
    }

    if (data.type === "launcher-page-ready-request") {
      notifyPageReady();
      return;
    }
    if (data.type === "launcher-query") {
      handleLauncherQuery(data.payload);
      return;
    }
    if (data.type === "launcher-cancel") {
      cancelLauncherQuery(data.payload);
      return;
    }
    if (data.type === "launcher-activate") {
      deliverLauncherActivation(data.payload);
      return;
    }
    if (data.type === "open-query" && data.payload && typeof data.payload.query === "string") {
      window.dispatchEvent(
        new CustomEvent("kitova:open-query", { detail: { query: data.payload.query } }),
      );
      return;
    }

    var id = data.payload && data.payload.id;
    if (typeof id !== "string" || !id) return;
    if (data.type === "before-close") {
      runBeforeClose(id);
      return;
    }
    if (data.type === "action" || data.type === "feature") {
      rotateLauncherScope();
    }
    if (data.type === "action" || data.type === "feature" || data.type === "input") {
      window.dispatchEvent(
        new CustomEvent("kitova:" + data.type, { detail: { id: id } }),
      );
      return;
    }
    if (data.type !== "tab") return;
    for (var i = 0; i < tabHandlers.length; i++) {
      try {
        tabHandlers[i](id);
      } catch (e) {
        console.error("[Kitova] 标题栏页签切换失败:", e);
      }
    }
  });

  window.KitovaChrome = {
    setState: function (state) {
      post("state", state);
    },
    onTab: function (handler) {
      if (typeof handler === "function") tabHandlers.push(handler);
    },
    onBeforeClose: function (handler) {
      if (typeof handler !== "function") return function () {};
      beforeCloseHandlers.push(handler);
      return function () {
        var index = beforeCloseHandlers.indexOf(handler);
        if (index >= 0) beforeCloseHandlers.splice(index, 1);
      };
    },
    requestClose: function () {
      post("request", { action: "close" });
    },
  };

  var windowApi = {
    close: function () {
      return inShell ? hostAction("close") : callTauriWindow("destroy");
    },
    requestClose: function () {
      return windowApi.close();
    },
    destroy: function () {
      return windowApi.close();
    },
    minimize: function () {
      return inShell ? hostAction("minimize") : callTauriWindow("minimize");
    },
    toggleMaximize: function () {
      return inShell ? hostAction("toggle-maximize") : callTauriWindow("toggleMaximize");
    },
    setAlwaysOnTop: function (enabled) {
      var value = enabled === true;
      return inShell
        ? hostAction("set-always-on-top", { enabled: value })
        : callTauriWindow("setAlwaysOnTop", value);
    },
    isMaximized: function () {
      return inShell ? hostQuery("is-maximized") : callTauriWindow("isMaximized");
    },
    isAlwaysOnTop: function () {
      return inShell ? hostQuery("is-always-on-top") : callTauriWindow("isAlwaysOnTop");
    },
    toggleAlwaysOnTop: function () {
      return windowApi.isAlwaysOnTop().then(function (value) {
        return windowApi.setAlwaysOnTop(!value);
      });
    },
  };

  window.KitovaWindow = windowApi;

  window.addEventListener("kitova:launcher-query", function (event) {
    handleLauncherQuery(event && event.detail);
  });
  window.addEventListener("kitova:launcher-cancel", function (event) {
    cancelLauncherQuery(event && event.detail);
  });
  window.addEventListener("kitova:launcher-activate", function (event) {
    deliverLauncherActivation(event && event.detail);
  });

  window.KitovaLauncher = {
    registerProvider: function (provider) {
      return registerLauncherProvider(provider);
    },
    onActivate: function (handler) {
      if (typeof handler !== "function") return function () {};
      launcherHandlers.push(handler);
      return function () {
        var index = launcherHandlers.indexOf(handler);
        if (index >= 0) launcherHandlers.splice(index, 1);
      };
    },
  };

  notifyPageReady();

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () {
      post("ready");
    }, { once: true });
  } else {
    post("ready");
  }
})();
"#;

/// 插件右键菜单能力：接管 WebView2 默认菜单，并暴露：接管 WebView2 默认菜单，并暴露
/// `window.KitovaContextMenu.use/show/close` 给插件。
const CONTEXT_MENU_BRIDGE_JS: &str = include_str!("../plugin-context-menu.js");

fn inject_script_once(html: &mut String, lower: &mut String, script_path: &str) {
    // `lower` 由调用方在整个 HTML 响应内只计算一次；每个脚本只做一次
    // 大小写不敏感的存在性检查，避免同一段 HTML 被反复完整小写化。
    if lower.contains(script_path) {
        return;
    }
    let tag = format!(r#"<script src="{script_path}"></script>"#);
    let marker = lower.rfind("</head>").or_else(|| lower.rfind("</body>"));
    if let Some(index) = marker {
        html.insert_str(index, &tag);
        lower.insert_str(index, &tag);
    } else {
        html.push_str(&tag);
        lower.push_str(&tag);
    }
}

fn inject_runtime_bridges(mut html: String, plugin_id: &str) -> String {
    let paths = [
        format!("/{plugin_id}/__kitova/context-menu.js"),
        format!("/{plugin_id}/__kitova/chrome.js"),
        format!("/{plugin_id}/__kitova/quick-input.js"),
    ];
    let mut lower = html.to_ascii_lowercase();
    for path in &paths {
        inject_script_once(&mut html, &mut lower, path);
    }
    html
}

/// 返回保留命名空间中的宿主桥脚本。
fn builtin_bridge_asset(path: &str) -> Option<&'static str> {
    match path {
        "__kitova/actions.js" => Some(ACTION_BRIDGE_JS),
        "__kitova/dynamic-features.js" => Some(DYNAMIC_FEATURES_BRIDGE_JS),
        "__kitova/chrome.js" => Some(CHROME_BRIDGE_JS),
        "__kitova/quick-input.js" => Some(QUICK_INPUT_BRIDGE_JS),
        "__kitova/context-menu.js" => Some(CONTEXT_MENU_BRIDGE_JS),
        _ => None,
    }
}

fn response(status: u16, body: Vec<u8>, mime: &str) -> tauri::http::Response<Cow<'static, [u8]>> {
    response_with_csp(status, body, mime, plugin_csp(false, false))
}

fn response_for_plugin(
    status: u16,
    body: Vec<u8>,
    mime: &str,
    plugin_id: &str,
) -> tauri::http::Response<Cow<'static, [u8]>> {
    response_with_csp(
        status,
        body,
        mime,
        plugin_csp(
            plugin_id == "flutter-packager",
            plugin_id == "image-toolkit",
        ),
    )
}

fn response_with_csp(
    status: u16,
    body: Vec<u8>,
    mime: &str,
    csp: String,
) -> tauri::http::Response<Cow<'static, [u8]>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", csp)
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| tauri::http::Response::new(Cow::<[u8]>::Borrowed(b"")))
}

fn plugin_csp(allow_loopback_frames: bool, allow_blob_images: bool) -> String {
    // 插件页面 CSP：默认只允许同源资源；脚本允许内联（插件为简单 HTML 模式）；
    // connect-src 放行 Tauri IPC（invoke 走宿主能力桥）。Flutter 工作台额外允许
    // 嵌入本机 DevTools；其他插件继续保持仅同源 frame。
    let img_src = if allow_blob_images {
        "img-src 'self' data: blob:"
    } else {
        "img-src 'self' data:"
    };
    let frame_src = if allow_loopback_frames {
        format!(
            "frame-src 'self' http://127.0.0.1:* http://localhost:*; \
        script-src 'self' 'unsafe-inline'; \
        style-src 'self' 'unsafe-inline'; \
        {img_src}; \
        font-src 'self' data:; \
        connect-src ipc: http://ipc.localhost"
        )
    } else {
        format!(
            "frame-src 'self'; \
        script-src 'self' 'unsafe-inline'; \
        style-src 'self' 'unsafe-inline'; \
        {img_src}; \
        font-src 'self' data:; \
        connect-src ipc: http://ipc.localhost"
        )
    };
    format!("default-src 'self'; {frame_src}")
}

/// 解析 `plugin://localhost/{插件ID}/{文件路径}` 请求路径。
///
/// 返回 Err(HTTP 状态码) 表示拒绝：403=非法 ID，404=路径格式错误。
/// 独立成纯函数以便单元测试（这是安全边界）。
fn split_request_path(raw_path: &str) -> Result<(String, String), u16> {
    let decoded = percent_encoding::percent_decode_str(raw_path)
        .decode_utf8_lossy()
        .to_string();
    let trimmed = decoded.trim_start_matches('/');

    let (id, rel) = trimmed
        .split_once('/')
        .filter(|(id, _)| !id.is_empty())
        .ok_or(404u16)?;
    if !valid_plugin_id(id) {
        return Err(403);
    }
    if rel.is_empty() {
        return Err(404);
    }
    Ok((id.to_string(), rel.to_string()))
}

/// 当前窗口是否就是该插件自己的窗口。
///
/// 这是 `plugin://` 静态资源的第二道身份校验：即使某个页面猜到另一个插件的
/// 路径，也不能从自己的窗口读取它的文件。
fn request_allowed_for_window(webview_label: &str, plugin_id: &str) -> bool {
    if webview_label == format!("plugin-{plugin_id}") {
        return true;
    }
    // 无头动作 / 动态入口后台页等子窗口使用 `plugin-<id>:<kind>` 形式；
    // 插件 ID 不允许 ':'，因此前缀匹配不会跨插件。
    webview_label.starts_with(&format!("plugin-{plugin_id}:"))
}

/// 在**指定插件目录**内解析资源路径。
///
/// 返回 Err(HTTP 状态码)：404=穿越 / 不存在 / 不是文件。
/// 独立成纯函数以便单元测试（穿越防护是安全边界，必须有测试覆盖）。
/// 插件目录的规范化结果缓存。
///
/// 每个静态资源请求都要把插件目录 canonicalize 一次（路径解析 + 若干 syscall），
/// 而它在一次运行内是稳定的。**目标文件仍然每次规范化** —— 那才是穿越防护的依据，
/// 缓存它等于放弃对符号链接的检查。
fn canon_dirs() -> &'static Mutex<HashMap<PathBuf, PathBuf>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, PathBuf>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn canonical_plugin_dir(plugin_dir: &Path) -> Result<PathBuf, u16> {
    // 锁中毒不该让所有资源请求永久失败：取回内层继续用
    let mut cache = canon_dirs().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cache.get(plugin_dir) {
        return Ok(hit.clone());
    }
    let canon = plugin_dir.canonicalize().map_err(|_| 404u16)?;
    cache.insert(plugin_dir.to_path_buf(), canon.clone());
    Ok(canon)
}

fn is_windows_reserved_device_name(seg: &str) -> bool {
    let trimmed = seg.trim_end_matches(['.', ' ']);
    let stem = trimmed.split('.').next().unwrap_or("");
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn validate_relative_asset_path(rel: &str) -> Result<PathBuf, u16> {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') || rel.contains(':') {
        return Err(404);
    }
    let mut safe_rel = PathBuf::new();
    for component in Path::new(rel).components() {
        match component {
            std::path::Component::Normal(seg) => {
                let s = seg.to_str().ok_or(404u16)?;
                if is_windows_reserved_device_name(s) {
                    return Err(404);
                }
                safe_rel.push(seg);
            }
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => return Err(404),
        }
    }
    if safe_rel.as_os_str().is_empty() {
        return Err(404);
    }
    Ok(safe_rel)
}

fn resolve_plugin_asset(plugin_dir: &Path, rel: &str) -> Result<PathBuf, u16> {
    let safe_rel = validate_relative_asset_path(rel)?;
    let target = plugin_dir.join(&safe_rel);
    let canon_target = target.canonicalize().map_err(|_| 404u16)?;
    let canon_dir = canonical_plugin_dir(plugin_dir)?;
    if !canon_target.starts_with(&canon_dir) || !canon_target.is_file() {
        return Err(404);
    }
    Ok(canon_target)
}

/// 插件 ID → 它**实际所在**的目录（注册表为准）。
///
/// 不能用「已安装目录 + ID」拼路径：插件可能来自开发目录
/// （`KITOVA_PLUGIN_DIR`）或系统插件根，拼错目录会让这些插件的
/// `plugin://` 资源全部 404 —— 表现为「窗口打开了但页面空白」。
///
/// 走注册表的 `plugin_dir` 专用访问器（只克隆一个 `PathBuf`），
/// 而不是 `get(id)` 再取 `.dir`（那会把整个 `PluginMeta` 连同 features 一起克隆）。
fn plugin_dir_of<R: Runtime>(app: &AppHandle<R>, id: &str) -> Option<PathBuf> {
    app.state::<PluginRegistry>().plugin_dir(id)
}

pub fn serve_plugin_asset<R: Runtime>(
    ctx: tauri::UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Cow<'static, [u8]>> {
    let app: &AppHandle<R> = ctx.app_handle();

    if request.uri().host() != Some("localhost") {
        return response(403, b"invalid plugin host".to_vec(), "text/plain");
    }

    let (id, rel) = match split_request_path(request.uri().path()) {
        Ok(parts) => parts,
        Err(status) => {
            return response(
                status,
                format!("denied ({status})").into_bytes(),
                "text/plain",
            )
        }
    };
    if !request_allowed_for_window(ctx.webview_label(), &id) {
        return response(403, b"window/plugin mismatch".to_vec(), "text/plain");
    }

    let Some(plugin_dir) = plugin_dir_of(app, &id) else {
        return response(404, b"unknown plugin".to_vec(), "text/plain");
    };

    // 宿主内置资源优先于插件文件：`__kitova/` 是唯一保留命名空间。
    if let Some(bridge) = builtin_bridge_asset(&rel) {
        return response(
            200,
            bridge.as_bytes().to_vec(),
            "text/javascript; charset=utf-8",
        );
    }

    let canon_file = match resolve_plugin_asset(&plugin_dir, &rel) {
        Ok(f) => f,
        Err(status) => {
            return response(
                status,
                format!("denied ({status})").into_bytes(),
                "text/plain",
            )
        }
    };

    match fs::read(&canon_file) {
        Ok(bytes) => {
            let mime = mime_of(&canon_file);
            let body = if mime == "text/html; charset=utf-8" {
                match String::from_utf8(bytes) {
                    Ok(html) => inject_runtime_bridges(html, &id).into_bytes(),
                    Err(error) => error.into_bytes(),
                }
            } else {
                bytes
            };
            response_for_plugin(200, body, mime, &id)
        }
        Err(e) => response(500, format!("read failed: {e}").into_bytes(), "text/plain"),
    }
}

// ---------------- 单元测试（安全边界必须覆盖） ----------------

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"test-content").unwrap();
    }

    // ---------- plugin:// 协议路径解析与穿越防护 ----------

    #[test]
    fn request_path_splits_id_and_relative_path() {
        assert_eq!(
            split_request_path("/hello/index.html"),
            Ok(("hello".to_string(), "index.html".to_string()))
        );
        assert_eq!(
            split_request_path("/hello/js/app.js"),
            Ok(("hello".to_string(), "js/app.js".to_string()))
        );
        assert_eq!(split_request_path("/"), Err(404));
        assert_eq!(split_request_path("/hello"), Err(404));
        assert_eq!(split_request_path("/hello/"), Err(404));
        assert_eq!(split_request_path("/HELLO/index.html"), Err(403));
        assert_eq!(split_request_path("/../secret/key.txt"), Err(403));
        assert_eq!(
            split_request_path("/hello/index%2Ehtml"),
            Ok(("hello".to_string(), "index.html".to_string()))
        );
        assert_eq!(
            split_request_path("/hello/%2E%2E/secret/key.txt"),
            Ok(("hello".to_string(), "../secret/key.txt".to_string()))
        );
    }

    #[test]
    fn runtime_bridges_are_injected_once_before_head() {
        let html = "<html><head><title>x</title></head><body></body></html>";
        let injected = inject_runtime_bridges(html.to_string(), "qrcode");
        assert_eq!(injected.matches("/qrcode/__kitova/chrome.js").count(), 1);
        assert_eq!(
            injected.matches("/qrcode/__kitova/context-menu.js").count(),
            1
        );
        assert_eq!(
            injected.matches("/qrcode/__kitova/quick-input.js").count(),
            1
        );
        assert!(injected.contains(
            "/qrcode/__kitova/context-menu.js\"></script><script src=\"/qrcode/__kitova/chrome.js\"></script><script src=\"/qrcode/__kitova/quick-input.js\"></script></head>"
        ));

        let twice = inject_runtime_bridges(injected.clone(), "qrcode");
        assert_eq!(twice, injected);
    }

    #[test]
    fn chrome_bridge_exposes_close_guard_handshake() {
        assert!(CHROME_BRIDGE_JS.contains("onBeforeClose"));
        assert!(CHROME_BRIDGE_JS.contains("before-close"));
        assert!(CHROME_BRIDGE_JS.contains("close-response"));
        assert!(CHROME_BRIDGE_JS.contains("allowed === false"));
        assert!(CHROME_BRIDGE_JS.contains("window.KitovaWindow"));
        assert!(CHROME_BRIDGE_JS.contains("plugin:window|"));
        assert!(CHROME_BRIDGE_JS.contains("window-query-response"));
        assert!(CHROME_BRIDGE_JS.contains("return inShell ? hostAction(\"close\")"));
    }

    #[test]
    fn chrome_bridge_exposes_launcher_provider_contract() {
        assert!(CHROME_BRIDGE_JS.contains("window.KitovaLauncher"));
        assert!(CHROME_BRIDGE_JS.contains("registerProvider"));
        assert!(CHROME_BRIDGE_JS.contains("launcher_register_provider"));
        assert!(CHROME_BRIDGE_JS.contains("launcher_unregister_provider"));
        assert!(CHROME_BRIDGE_JS.contains("launcher_page_ready"));
        assert!(CHROME_BRIDGE_JS.contains("launcher_query_response"));
        assert!(CHROME_BRIDGE_JS.contains("launcher_query_error"));
        assert!(CHROME_BRIDGE_JS.contains("launcher-page-ready-request"));
        assert!(CHROME_BRIDGE_JS.contains("onActivate"));
        assert!(CHROME_BRIDGE_JS.contains("kitova:launcher-query"));
        assert!(CHROME_BRIDGE_JS.contains("kitova:launcher-cancel"));
        assert!(CHROME_BRIDGE_JS.contains("kitova:launcher-activate"));
        assert!(CHROME_BRIDGE_JS.contains("__KitovaRotateLauncherScope"));
        assert!(CHROME_BRIDGE_JS.contains("rotateLauncherScope();"));
        assert!(CHROME_BRIDGE_JS.contains("payload.pageToken !== launcherPageToken"));
        assert!(CHROME_BRIDGE_JS.contains("payload.queryId !== launcherQueryId"));
        assert!(
            CHROME_BRIDGE_JS.contains("payload.registrationId !== launcherProvider.registrationId")
        );
        assert!(CHROME_BRIDGE_JS.contains("registrationId: registrationId"));
    }

    #[test]
    fn chrome_bridge_handles_theme_before_id_guard() {
        let theme_branch = CHROME_BRIDGE_JS
            .find("data.type === \"theme\"")
            .expect("CHROME_BRIDGE_JS 必须包含 theme 分支");
        let theme_dispatch = CHROME_BRIDGE_JS
            .find("new CustomEvent(\"kitova:theme\"")
            .expect("theme 分支必须派发 kitova:theme");
        let id_guard = CHROME_BRIDGE_JS
            .find("typeof id !== \"string\"")
            .expect("CHROME_BRIDGE_JS 必须保留 id 守卫");
        assert!(theme_branch < id_guard);
        assert!(theme_dispatch < id_guard);
    }

    #[test]
    fn runtime_bridge_injection_is_idempotent_with_case_insensitive_markers() {
        let original = "<html><head></head><BODY></BODY></html>";
        let injected = inject_runtime_bridges(original.to_string(), "qrcode");
        assert_eq!(injected.matches("/qrcode/__kitova/chrome.js").count(), 1);
        assert_eq!(
            injected.matches("/qrcode/__kitova/quick-input.js").count(),
            1
        );
        assert_eq!(inject_runtime_bridges(injected.clone(), "qrcode"), injected);
    }

    #[test]
    fn asset_request_only_comes_from_matching_plugin_window() {
        assert!(request_allowed_for_window("plugin-hello", "hello"));
        assert!(request_allowed_for_window(
            "plugin-clip-board_2",
            "clip-board_2"
        ));
        assert!(request_allowed_for_window("plugin-hello:action-1", "hello"));
        assert!(!request_allowed_for_window(
            "plugin-hello:action-1",
            "other"
        ));
        assert!(!request_allowed_for_window("plugin-other", "hello"));
        assert!(!request_allowed_for_window("main", "hello"));
        assert!(!request_allowed_for_window("plugin-hello-suffix", "hello"));
    }

    #[test]
    fn asset_resolution_serves_normal_files() {
        let tmp = std::env::temp_dir().join("kitova-test-assets-1");
        let _ = fs::remove_dir_all(&tmp);
        let dir = tmp.join("plugins").join("hello");
        touch(&dir.join("index.html"));
        touch(&dir.join("js").join("app.js"));

        let f = resolve_plugin_asset(&dir, "index.html").unwrap();
        assert!(f.ends_with("index.html"));
        assert!(resolve_plugin_asset(&dir, "js/app.js").is_ok());
        // 注册表里的目录可以不是「已安装目录 + ID」——开发目录 / 系统插件根同理
        assert!(resolve_plugin_asset(&dir, "./index.html").is_ok());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn asset_resolution_blocks_traversal() {
        let tmp = std::env::temp_dir().join("kitova-test-assets-2");
        let _ = fs::remove_dir_all(&tmp);
        let dir = tmp.join("plugins").join("hello");
        touch(&dir.join("index.html"));
        touch(&tmp.join("plugins").join("secret").join("key.txt"));

        // ../ 逃出插件目录 → 拒绝
        assert_eq!(resolve_plugin_asset(&dir, "../secret/key.txt"), Err(404));
        assert_eq!(
            resolve_plugin_asset(&dir, "js/../../secret/key.txt"),
            Err(404)
        );
        // URL 编码的穿越（在 split 之前已解码，这里直接给解码后的形式）
        assert_eq!(
            resolve_plugin_asset(&dir, "%2E%2E/secret/key.txt"),
            Err(404)
        );
        // Windows UNC / 设备路径 / 驱动器路径 / 保留设备名必须在 canonicalize 前直接 404
        assert_eq!(
            resolve_plugin_asset(&dir, r"\\attacker.com\share\a"),
            Err(404)
        );
        assert_eq!(resolve_plugin_asset(&dir, r"\\.\pipe\test"), Err(404));
        assert_eq!(resolve_plugin_asset(&dir, r"C:\Windows\win.ini"), Err(404));
        assert_eq!(resolve_plugin_asset(&dir, "CON"), Err(404));
        assert_eq!(resolve_plugin_asset(&dir, "sub/NUL.txt"), Err(404));
        let (_, decoded_rel) = split_request_path("/hello/%5C%5Cattacker.com%5Cs%5Cx").unwrap();
        assert_eq!(resolve_plugin_asset(&dir, &decoded_rel), Err(404));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn asset_resolution_rejects_missing_and_directories() {
        let tmp = std::env::temp_dir().join("kitova-test-assets-3");
        let _ = fs::remove_dir_all(&tmp);
        let dir = tmp.join("plugins").join("hello");
        touch(&dir.join("index.html"));

        assert_eq!(resolve_plugin_asset(&dir, "nope.js"), Err(404));
        assert_eq!(resolve_plugin_asset(&dir, "js"), Err(404)); // 目录不是文件
        assert_eq!(
            resolve_plugin_asset(&tmp.join("plugins").join("ghost"), "index.html"),
            Err(404)
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn only_flutter_plugin_can_frame_loopback_devtools() {
        let flutter = plugin_csp(true, false);
        assert!(flutter.contains("frame-src 'self' http://127.0.0.1:* http://localhost:*"));
        assert!(!flutter.contains("connect-src http://127.0.0.1"));

        let generic = plugin_csp(false, false);
        assert!(generic.contains("frame-src 'self';"));
        assert!(!generic.contains("http://127.0.0.1:*"));
    }

    #[test]
    fn only_image_plugins_can_load_blob_images() {
        let image = plugin_csp(false, true);
        assert!(image.contains("img-src 'self' data: blob:;"));
        assert!(image.contains("frame-src 'self';"));

        let generic = plugin_csp(false, false);
        assert!(generic.contains("img-src 'self' data:;"));
        assert!(!generic.contains("data: blob:"));
    }
}
