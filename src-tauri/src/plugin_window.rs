//! 插件窗口：打开 / 聚焦插件的 WebView 窗口。
//!
//! **为什么单独成模块**：原先它在 `plugin_manager` 里，导致
//! 热键服务为了「按热键打开插件」而依赖 `plugin_manager`
//! （`service → plugin_manager`），而 `plugin_manager` 授权后又要调
//! `service::hotkey::register_all`（`plugin_manager → service`），形成模块环。
//! 窗口生命周期与「清单 / 授权 / 协议」是不同的职责，拆开后依赖只剩单向：
//! `plugin_manager`、`service/hotkey`、`toolbox/run` 都**指向**本模块。
//!
//! 本模块还持有**主线程守卫** —— 它是「在这里建窗口」这件事的配套防护，
//! 放在一起才能保证新增窗口创建路径时不会漏掉守卫。
//!
//! 另外它负责**动作通道**的宿主侧：插件声明的 `action` 被「执行」时，
//! 本质就是「打开（或聚焦）插件窗口，并告诉它跑哪个功能」。

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::ThreadId;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::core::plugin::{
    is_authorized, plugin_id_from_label, valid_plugin_id, PluginWindowChrome,
};
use crate::registry::PluginRegistry;

/// 清单里的入口路径该怎么编码：保留 RFC 3986 的 unreserved 与路径分隔符，
/// 其余（空格 / ? / # / % / 非 ASCII）一律百分号编码。
///
/// 不编码的后果是确定的：entry 含空格 → `Url::parse` 失败，插件根本打不开；
/// 含 `?` 或 `#` → 与后面追加的 `kt_action` 拼成畸形 URL，动作静默拿不到。
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'/');

// ---------------- 主线程守卫（防止「命令里建窗口」把界面卡死） ----------------

/// 主线程 ID：宿主启动时（`setup` 钩子里）登记
static MAIN_THREAD: OnceLock<ThreadId> = OnceLock::new();
static HOST_THEME_DARK: AtomicBool = AtomicBool::new(false);
/// 以窗口 label 为键串行化「查窗口 → 建窗口」的整个临界区。
static PLUGIN_CREATION_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
/// Host Shell 当前加载的 entry；窗口可能由旧版本或外部路径创建，URL 是兜底来源。
static HOST_SHELL_ENTRIES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn current_host_theme() -> &'static str {
    if HOST_THEME_DARK.load(Ordering::Relaxed) {
        "dark"
    } else {
        "light"
    }
}

fn native_theme(theme: &str) -> tauri::Theme {
    if theme == "dark" {
        tauri::Theme::Dark
    } else {
        tauri::Theme::Light
    }
}

/// 在 `setup` 里登记当前线程为主线程（只需调用一次）
pub fn mark_main_thread() {
    let _ = MAIN_THREAD.set(std::thread::current().id());
}

pub(crate) fn main_thread_id() -> Option<ThreadId> {
    MAIN_THREAD.get().copied()
}

fn plugin_creation_lock(label: &str) -> Arc<Mutex<()>> {
    let locks = PLUGIN_CREATION_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    locks
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(label.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn host_shell_entries() -> &'static Mutex<HashMap<String, String>> {
    HOST_SHELL_ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_host_entry(label: &str, entry: &str) {
    host_shell_entries()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(label.to_string(), entry.to_string());
}

fn forget_host_entry(label: &str) {
    host_shell_entries()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(label);
}

/// 读取当前 Host Shell 的 entry。内存记录是首选；重启 / 外部创建时从
/// `index.html#/plugin-host?entry=...` 的 fragment 中解析，避免误判为未变化。
fn host_entry_from_fragment(fragment: &str) -> Option<String> {
    if !fragment.starts_with("/plugin-host?") {
        return None;
    }
    let query = fragment.split_once('?')?.1;
    let parsed = tauri::Url::parse(&format!("https://kitova.invalid/?{query}")).ok()?;
    parsed
        .query_pairs()
        .find_map(|(key, value)| (key == "entry").then_some(value.into_owned()))
}

fn loaded_host_entry<R: Runtime>(win: &WebviewWindow<R>, label: &str) -> Option<String> {
    if let Some(entry) = host_shell_entries()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(label)
        .cloned()
    {
        return Some(entry);
    }

    host_entry_from_fragment(win.url().ok()?.fragment()?)
}

fn commit_feature_scope<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    action: Option<&str>,
    feature: Option<&str>,
) {
    let scope = app.state::<crate::feature_scope::FeatureScopeRegistry>();
    if let Some(feature_id) = feature.or(action) {
        scope.set(label, feature_id);
    } else {
        scope.clear(label);
    }
}

/// 建窗口前的守卫：在**主线程**上调用就是「自己等自己」，界面会彻底无响应
/// （表现为弹出一个空白窗口 + 点哪都没反应，不是报错）。
///
/// 这里宁可当场 panic 也不静默卡死 —— 卡死要用户去任务管理器结束进程，
/// 而 panic 会把原因直接打在宿主控制台里。`main` 用参数传入是为了能单测。
pub(crate) fn assert_off_main_thread(what: &str, main: Option<ThreadId>) {
    assert!(
        main != Some(std::thread::current().id()),
        "{what} 不能在主线程上调用：创建窗口需要主线程继续跑事件循环，会自己等自己（界面卡死）。\
         命令层请用 `async fn` + `tauri::async_runtime::spawn_blocking`，\
         见 CONTRIBUTING.md「陷阱：命令里不要直接建窗口」"
    );
}

/// 打开（或聚焦）插件窗口。label 约定：`plugin-{id}`
///
/// **只能在非主线程调用**（见 [`assert_off_main_thread`]）：窗口创建要等主线程
/// 继续跑事件循环，在主线程里调用会自己等自己。命令层请照着 [`open_plugin`] /
/// `toolbox::run::run_feature` 用 `async` + `spawn_blocking`。
pub fn open_plugin_window<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<String, String> {
    open_plugin_window_inner(app, id, None, None, None, None)
}

/// 打开（或聚焦）插件窗口，并可顺带让它执行一个功能（`action` = 功能 ID）。
///
/// 这是**插件 `action` 的执行通道**。插件是网页，它的动作逻辑只存在于自己的页面里，
/// 宿主能做的就是「把窗口弄到前台并告诉它跑哪个功能」。两种情形走不同路径：
///
/// - **窗口不存在 / 当前入口不同** → 创建或导航到带 `kt_action` 的 URL
/// - **窗口已打开且入口相同** → 直接派发事件，**不重新加载**（插件状态不丢）
pub fn open_plugin_window_with_action<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    action: Option<&str>,
    quick_input: Option<&str>,
) -> Result<String, String> {
    open_plugin_window_inner(app, id, None, action, None, quick_input)
}

/// 打开一个 `module` 功能。
///
/// 使用 `Feature.entry` 而不是插件主入口；同一插件有多个 module 时，相同入口
/// 通过 `kitova:feature` 事件切换，不同入口才导航重载。
pub fn open_plugin_window_for_module<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    feature_id: &str,
    entry: &str,
    quick_input: Option<&str>,
) -> Result<String, String> {
    open_plugin_window_inner(app, id, Some(entry), None, Some(feature_id), quick_input)
}

fn open_plugin_window_inner<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    entry: Option<&str>,
    action: Option<&str>,
    feature: Option<&str>,
    quick_input: Option<&str>,
) -> Result<String, String> {
    assert_off_main_thread("打开插件窗口", main_thread_id());
    if !valid_plugin_id(id) {
        return Err(format!("非法插件 ID '{id}'"));
    }
    let meta = app
        .state::<PluginRegistry>()
        .get(id)
        .ok_or_else(|| format!("未找到插件 '{id}'（请确认插件目录）"))?;
    if !meta.system && crate::store::plugin_state::is_disabled(app, id) {
        return Err(format!("插件 '{id}' 已停用，请先在插件页启用"));
    }

    // 授权门禁：granted ⊇ permissions 才允许**打开 / 唤起 / 派发动作**。
    //
    // 必须放在「窗口已存在」这条早退**之前**：窗口开着不代表授权仍然有效 ——
    // 清单升级后 granted 可能不再覆盖 permissions，而早退路径会照样把窗口
    // 推到前台并派发动作，等于绕过门禁（能力调用仍会被 require 拦住，
    // 但「未授权插件的窗口不该被宿主驱动」这条边界就破了）。
    if !is_authorized(&meta) {
        return Err(format!(
            "插件 '{id}' 未授权或权限已变更，请先在插件面板中授权"
        ));
    }

    let entry = entry.unwrap_or(&meta.entry);
    let window = meta.window.clone().unwrap_or_default().resolved();
    let host_chrome = window.chrome == PluginWindowChrome::Host;
    let host_theme = current_host_theme();
    let target = if host_chrome {
        None
    } else {
        Some(plugin_url(
            id,
            entry,
            action,
            feature,
            quick_input,
            host_theme,
        )?)
    };
    let label = format!("plugin-{id}");

    // 并发打开同一插件时，get_webview_window → build 必须整体串行；否则两个
    // worker 都会看到“不存在”，随后一个 build 成功、另一个因 label 冲突失败。
    let creation_lock = plugin_creation_lock(&label);
    let _creation_guard = creation_lock
        .lock()
        .unwrap_or_else(|error| error.into_inner());

    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.set_theme(Some(native_theme(host_theme)));
        // 主题同步失败不应阻断打开 / 切换功能；窗口仍可通过下次主题广播恢复。
        let _ = dispatch_plugin_theme(&win, host_theme);

        if host_chrome {
            // Host Shell 的 entry 存在 URL fragment 里，navigate 同一个 shell
            // 页面但换 entry 时会重建 iframe；不判断会把旧 iframe 静默留着。
            let entry_changed = loaded_host_entry(&win, &label).as_deref() != Some(entry);
            if entry_changed {
                let shell_path = host_shell_path(HostShellSpec {
                    id,
                    name: &meta.name,
                    version: &meta.version,
                    entry,
                    action,
                    feature,
                    quick_input,
                    theme: host_theme,
                });
                let url = win.url().map_err(|e| e.to_string())?;
                let target = url.join(&shell_path).map_err(|e| e.to_string())?;
                win.navigate(target).map_err(|e| e.to_string())?;
                remember_host_entry(&label, entry);
                // 只有 navigate 成功后才更新权限范围；失败时保留原 feature scope。
                commit_feature_scope(app, &label, action, feature);
                return Ok(label);
            }

            if let Some(feature_id) = action {
                dispatch_feature_event(&win, "kitova:action", feature_id)?;
            }
            if let Some(feature_id) = feature {
                dispatch_feature_event(&win, "kitova:feature", feature_id)?;
            }
            if let Some(input_id) = quick_input {
                dispatch_feature_event(&win, "kitova:input", input_id)?;
            }
            remember_host_entry(&label, entry);
            commit_feature_scope(app, &label, action, feature);
        } else {
            let target = target
                .as_ref()
                .ok_or_else(|| "缺少插件内容 URL".to_string())?;
            let same_entry = win
                .url()
                .map(|url| url.path() == target.path())
                .unwrap_or(false);
            if same_entry {
                if let Some(feature_id) = action {
                    dispatch_feature_event(&win, "kitova:action", feature_id)?;
                }
                if let Some(feature_id) = feature {
                    dispatch_feature_event(&win, "kitova:feature", feature_id)?;
                }
                if let Some(input_id) = quick_input {
                    dispatch_feature_event(&win, "kitova:input", input_id)?;
                }
                // 事件全部派发成功后才切换功能范围，避免半途失败留下错误权限。
                commit_feature_scope(app, &label, action, feature);
            } else {
                win.navigate(target.clone()).map_err(|e| e.to_string())?;
                // navigate 成功后页面会从 URL 读取新的 action / feature；失败时不改 scope。
                commit_feature_scope(app, &label, action, feature);
            }
        }
        return Ok(label);
    }

    // WebView2 profile 位于 LocalAppData；旧 Roaming 目录会在这里按需安全迁移。
    let data_dir = crate::webview_profile::plugin_profile_dir(app, id)?;

    let webview_url = if host_chrome {
        WebviewUrl::App(
            host_shell_path(HostShellSpec {
                id,
                name: &meta.name,
                version: &meta.version,
                entry,
                action,
                feature,
                quick_input,
                theme: host_theme,
            })
            .into(),
        )
    } else {
        WebviewUrl::External(target.ok_or_else(|| "缺少插件内容 URL".to_string())?)
    };

    let builder = WebviewWindowBuilder::new(app, &label, webview_url);
    // 图片工具箱需要浏览器原生 FileList 才能拖入并立即预览；
    // Tauri 默认的原生拖放处理器会先行拦截，Windows WebView2 下 drop 事件拿不到文件。
    // 只对这个插件释放 HTML5 拖放，其他插件（例如二维码）继续使用原生 path 事件。
    let builder = if uses_dom_file_drop(id) {
        builder.disable_drag_drop_handler()
    } else {
        builder
    };
    let win = builder
        .title(format!("{} v{}", meta.name, meta.version))
        .inner_size(window.width, window.height)
        .min_inner_size(window.min_width, window.min_height)
        .decorations(window.decorations)
        .resizable(window.resizable)
        .theme(Some(native_theme(host_theme)))
        // 每个插件独立 WebView2 数据目录，隔离 localStorage / IndexedDB。
        // 不改变 URL origin，避免 Tauri 把自定义协议误判为 remote URL 并拒绝 IPC。
        .data_directory(data_dir)
        .center()
        .build()
        .map_err(|e| e.to_string())?;

    // 插件窗口销毁时，回收其原生 sidecar 进程
    let app2 = app.clone();
    let id2 = id.to_string();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            use tauri::Manager as _;
            app2.state::<crate::native::NativeManager>()
                .kill_plugin(&id2);
            app2.state::<crate::feature_scope::FeatureScopeRegistry>()
                .clear(&format!("plugin-{id2}"));
            forget_host_entry(&format!("plugin-{id2}"));
        }
    });

    if host_chrome {
        remember_host_entry(&label, entry);
    }
    // build 成功后窗口已经存在，此时才提交新的权限范围。
    commit_feature_scope(app, &label, action, feature);
    Ok(win.label().to_string())
}

fn uses_dom_file_drop(plugin_id: &str) -> bool {
    plugin_id == "image-toolkit"
}

struct HostShellSpec<'a> {
    id: &'a str,
    name: &'a str,
    version: &'a str,
    entry: &'a str,
    action: Option<&'a str>,
    feature: Option<&'a str>,
    quick_input: Option<&'a str>,
    theme: &'a str,
}

/// 宿主 Shell 页面路径。插件内容由 Shell 内部的跨域 iframe 加载。
fn host_shell_path(spec: HostShellSpec<'_>) -> String {
    let mut query = vec![
        format!("id={}", utf8_percent_encode(spec.id, NON_ALPHANUMERIC)),
        format!("name={}", utf8_percent_encode(spec.name, NON_ALPHANUMERIC)),
        format!(
            "version={}",
            utf8_percent_encode(spec.version, NON_ALPHANUMERIC)
        ),
        format!(
            "entry={}",
            utf8_percent_encode(spec.entry, NON_ALPHANUMERIC)
        ),
        format!("kt_theme={}", spec.theme),
    ];
    if let Some(feature_id) = spec.feature {
        query.push(format!(
            "kt_feature={}",
            utf8_percent_encode(feature_id, NON_ALPHANUMERIC)
        ));
    }
    if let Some(action_id) = spec.action {
        query.push(format!(
            "kt_action={}",
            utf8_percent_encode(action_id, NON_ALPHANUMERIC)
        ));
    }
    if let Some(input_id) = spec.quick_input {
        query.push(format!(
            "kt_input={}",
            utf8_percent_encode(input_id, NON_ALPHANUMERIC)
        ));
    }
    format!("index.html#/plugin-host?{}", query.join("&"))
}

/// 构造插件入口 URL；执行通道参数统一由桥脚本消费。
fn plugin_url(
    id: &str,
    entry: &str,
    action: Option<&str>,
    feature: Option<&str>,
    quick_input: Option<&str>,
    theme: &str,
) -> Result<tauri::Url, String> {
    // Windows 会把 plugin://localhost/... 映射成 http://plugin.localhost/...；
    // host 必须保持 localhost，Tauri 才会把窗口 IPC 判定为 local 并应用插件 ACL。
    let mut url = format!(
        "plugin://localhost/{}/{}",
        id,
        utf8_percent_encode(entry, PATH_SEGMENT)
    );
    let mut query: Vec<String> = vec![format!("kt_theme={theme}")];
    if let Some(feature_id) = feature {
        query.push(format!(
            "kt_feature={}",
            utf8_percent_encode(feature_id, NON_ALPHANUMERIC)
        ));
    }
    if let Some(action_id) = action {
        query.push(format!(
            "kt_action={}",
            utf8_percent_encode(action_id, NON_ALPHANUMERIC)
        ));
    }
    if let Some(input_id) = quick_input {
        query.push(format!(
            "kt_input={}",
            utf8_percent_encode(input_id, NON_ALPHANUMERIC)
        ));
    }
    url.push('?');
    url.push_str(&query.join("&"));
    tauri::Url::parse(&url).map_err(|e| e.to_string())
}

fn dispatch_plugin_theme<R: Runtime>(win: &WebviewWindow<R>, theme: &str) -> Result<(), String> {
    let detail = serde_json::json!({ "theme": theme }).to_string();
    let js =
        format!("window.dispatchEvent(new CustomEvent('kitova:theme', {{ detail: {detail} }}))");
    win.eval(&js)
        .map_err(|e| format!("同步插件窗口主题失败: {e}"))
}

#[tauri::command]
pub fn set_host_theme(app: AppHandle, dark: bool) {
    HOST_THEME_DARK.store(dark, Ordering::Relaxed);
    let theme = current_host_theme();
    for (label, win) in app.webview_windows() {
        if label.starts_with("plugin-") {
            let _ = win.set_theme(Some(native_theme(theme)));
            let _ = dispatch_plugin_theme(&win, theme);
        }
    }
}

/// 让已打开的插件窗口切换到某个 action / feature。
///
/// 用 `eval` 派发 `CustomEvent` 而不是改 `location.search` —— 后者会重新加载，
/// 插件正在编辑的内容与滚动位置全丢。ID 用 `serde_json` 序列化，避免拼出可执行代码。
fn dispatch_feature_event<R: Runtime>(
    win: &WebviewWindow<R>,
    event: &str,
    feature_id: &str,
) -> Result<(), String> {
    let detail = serde_json::json!({ "id": feature_id }).to_string();
    let event = serde_json::json!(event).to_string();
    let js = format!("window.dispatchEvent(new CustomEvent({event}, {{ detail: {detail} }}))");
    win.eval(&js)
        .map_err(|e| format!("通知插件切换功能失败: {e}"))
}

/// 关闭插件窗口并立即回收 sidecar（窗口 Destroyed 事件也会回收一次，重复调用安全）。
pub fn close_plugin_window<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let label = format!("plugin-{id}");
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }
    app.state::<crate::native::NativeManager>().kill_plugin(id);
    app.state::<crate::feature_scope::FeatureScopeRegistry>()
        .clear(&label);
    forget_host_entry(&label);
}

/// 插件目录更新后重载已打开的插件窗口，让新资源立即生效。
pub fn reload_plugin_window<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let label = format!("plugin-{id}");
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.reload();
    }
}

/// 兼容没有 watcher 事件集合的调用方：只校正窗口有效性，不主动重载。
pub fn reconcile_plugin_windows<R: Runtime>(app: &AppHandle<R>) {
    reconcile_plugin_windows_for(app, &HashSet::new());
}

/// 注册表刷新后校正窗口集合：
/// - 已删除 / 未授权 / 加载失败的插件窗口关闭并回收 sidecar；
/// - 只重载本次 watcher 实际触碰的、仍有效的插件窗口。
///
/// `affected_ids` 来自 watcher 事件路径与刷新后注册表目录的匹配。未命中的窗口
/// 不重载，避免“改 A 插件导致所有打开插件闪断”。
pub fn reconcile_plugin_windows_for<R: Runtime>(
    app: &AppHandle<R>,
    affected_ids: &HashSet<String>,
) {
    let windows = app.webview_windows();
    for (label, win) in windows {
        if !label.starts_with("plugin-") {
            continue;
        }
        let Ok(id) = plugin_id_from_label(&label) else {
            continue;
        };
        let meta = app.state::<PluginRegistry>().get(&id);
        let valid = meta
            .as_ref()
            .map(|m| {
                !m.is_draft()
                    && is_authorized(m)
                    && (m.system || !crate::store::plugin_state::is_disabled(app, &id))
            })
            .unwrap_or(false);
        if valid {
            if affected_ids.contains(&id) {
                let _ = win.reload();
            }
        } else {
            let _ = win.close();
            app.state::<crate::native::NativeManager>().kill_plugin(&id);
            app.state::<crate::feature_scope::FeatureScopeRegistry>()
                .clear(&label);
            forget_host_entry(&label);
        }
    }
}

// ---------------- Tauri commands ----------------

/// 打开插件窗口。
///
/// **必须声明为 async 命令**：Tauri 的非 async 命令在主线程执行，而创建窗口
/// 需要主线程处理事件循环 → 在同步命令里建窗口会自己等自己，造成死锁。
/// 这里用 `spawn_blocking` 把阻塞的窗口创建挪到工作线程。
#[tauri::command]
pub async fn open_plugin(app: AppHandle, id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || open_plugin_window(&app, &id))
        .await
        .map_err(|e| format!("任务调度失败: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_url_carries_action_and_feature_without_losing_entry() {
        let url = plugin_url(
            "hello",
            "pages/main page.html?draft=1",
            Some("run"),
            Some("module-a"),
            Some("qi-42"),
            "dark",
        )
        .unwrap();
        assert_eq!(url.host_str(), Some("localhost"));
        assert_eq!(url.path(), "/hello/pages/main%20page.html%3Fdraft%3D1");
        let query = url.query().unwrap();
        assert!(query.contains("kt_feature=module%2Da"));
        assert!(query.contains("kt_action=run"));
        assert!(query.contains("kt_input=qi%2D42"));
        assert!(query.contains("kt_theme=dark"));
    }

    #[test]
    fn plain_plugin_url_still_carries_window_theme() {
        let url = plugin_url("hello", "index.html", None, None, None, "light").unwrap();
        assert_eq!(url.path(), "/hello/index.html");
        assert_eq!(url.query(), Some("kt_theme=light"));
    }

    #[test]
    fn current_host_shell_entry_is_read_from_fragment_query() {
        assert_eq!(
            host_entry_from_fragment(
                "/plugin-host?id=hello&entry=pages%2Fmain%2Ehtml&kt_theme=dark"
            )
            .as_deref(),
            Some("pages/main.html")
        );
        assert_eq!(host_entry_from_fragment("plugin-host?entry=x"), None);
        assert_eq!(host_entry_from_fragment("/plugin-host?id=hello"), None);
    }

    #[test]
    fn host_shell_path_carries_plugin_identity_and_initial_events() {
        let path = host_shell_path(HostShellSpec {
            id: "hello",
            name: "Hello 插件",
            version: "0.1.0",
            entry: "pages/main.html",
            action: Some("run"),
            feature: Some("module-a"),
            quick_input: Some("qi-42"),
            theme: "dark",
        });
        assert!(path.starts_with("index.html#/plugin-host?"));
        assert!(path.contains("id=hello"));
        assert!(path.contains("name=Hello%20%E6%8F%92%E4%BB%B6"));
        assert!(path.contains("entry=pages%2Fmain%2Ehtml"));
        assert!(path.contains("kt_feature=module%2Da"));
        assert!(path.contains("kt_action=run"));
        assert!(path.contains("kt_input=qi%2D42"));
        assert!(path.contains("kt_theme=dark"));
    }

    /// 在登记过的主线程上建窗口 → 必须当场报错，而不是让界面静默卡死
    #[test]
    #[should_panic(expected = "不能在主线程上调用")]
    fn main_thread_window_creation_is_rejected_loudly() {
        assert_off_main_thread("打开插件窗口", Some(std::thread::current().id()));
    }

    /// 没登记主线程（理论上不会发生）或跑在工作线程上 → 放行
    #[test]
    fn worker_thread_and_unregistered_pass_the_guard() {
        assert_off_main_thread("打开插件窗口", None);
        // 另一个线程的 ID：这里用子线程来拿一个真实但不同的 ThreadId
        let other = std::thread::spawn(|| std::thread::current().id())
            .join()
            .unwrap();
        assert_ne!(other, std::thread::current().id());
        assert_off_main_thread("打开插件窗口", Some(other));
    }

    #[test]
    fn only_image_toolkit_uses_dom_file_drop() {
        assert!(uses_dom_file_drop("image-toolkit"));
        assert!(!uses_dom_file_drop("qrcode"));
        assert!(!uses_dom_file_drop("file-toolkit"));
    }
}
