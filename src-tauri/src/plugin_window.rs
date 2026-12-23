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
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::ThreadId;
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::core::plugin::{
    is_authorized, plugin_id_from_label, valid_plugin_id, PluginThemeSync, PluginWindowChrome,
    ResolvedPluginWindow,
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
const PLUGIN_PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(5);

// ---------------- 主线程守卫（防止「命令里建窗口」把界面卡死） ----------------

const MAX_THEME_TOKENS: usize = 256;
const MAX_THEME_TOKEN_VALUE_LEN: usize = 512;
const MAX_THEME_TOKENS_BYTES: usize = 64 * 1024;
const STANDALONE_OPACITY_MIN: u32 = 35;
const STANDALONE_OPACITY_MAX: u32 = 100;

/// 宿主前端上报的完整外观快照。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostAppearancePayload {
    pub theme: String,
    #[serde(default)]
    pub skin: String,
    #[serde(default)]
    pub skin_id: Option<String>,
    #[serde(default)]
    pub tokens: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub backdrop: bool,
    #[serde(default = "default_opacity")]
    pub opacity: u32,
}

fn default_true() -> bool {
    true
}

fn default_opacity() -> u32 {
    100
}

#[derive(Debug, Clone)]
struct HostAppearanceState {
    dark: bool,
    skin: String,
    skin_id: Option<String>,
    tokens: BTreeMap<String, String>,
    backdrop: bool,
    opacity: u32,
}

impl Default for HostAppearanceState {
    fn default() -> Self {
        Self {
            dark: false,
            skin: "default".to_string(),
            skin_id: None,
            tokens: BTreeMap::new(),
            backdrop: true,
            opacity: 100,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginThemeSnapshot {
    theme: &'static str,
    policy: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    skin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skin_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tokens: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backdrop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity: Option<u32>,
}

/// 主线程 ID：宿主启动时（`setup` 钩子里）登记
static MAIN_THREAD: OnceLock<ThreadId> = OnceLock::new();
static HOST_THEME_DARK: AtomicBool = AtomicBool::new(false);
static HOST_APPEARANCE: OnceLock<Mutex<HostAppearanceState>> = OnceLock::new();
static PLUGIN_THEME_POLICIES: OnceLock<Mutex<HashMap<String, PluginThemeSync>>> = OnceLock::new();
/// 以窗口 label 为键串行化「查窗口 → 建窗口」的整个临界区。
static PLUGIN_CREATION_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();

fn host_appearance() -> &'static Mutex<HostAppearanceState> {
    HOST_APPEARANCE.get_or_init(|| Mutex::new(HostAppearanceState::default()))
}

fn plugin_theme_policies() -> &'static Mutex<HashMap<String, PluginThemeSync>> {
    PLUGIN_THEME_POLICIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn valid_token_key(key: &str) -> bool {
    let Some(rest) = key.strip_prefix("--kt-") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn safe_token_value(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_THEME_TOKEN_VALUE_LEN {
        return None;
    }
    if trimmed.contains([';', '{', '}', '<', '>']) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("url(") || lower.contains("expression(") || lower.contains("@import") {
        return None;
    }
    Some(trimmed.to_string())
}

fn sanitize_skin(skin: &str) -> String {
    match skin.trim().to_ascii_lowercase().as_str() {
        "acrylic" => "acrylic",
        "liquid-glass" => "liquid-glass",
        "custom" => "custom",
        _ => "default",
    }
    .to_string()
}

fn sanitize_skin_id(skin_id: Option<&str>) -> Option<String> {
    let raw = skin_id?.trim().to_ascii_lowercase();
    if raw.is_empty() || raw.len() > 48 {
        return None;
    }
    let bytes = raw.as_bytes();
    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
        return None;
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
    {
        return None;
    }
    Some(raw)
}

fn sanitize_tokens(raw: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut total_bytes = 0usize;
    for (key, value) in raw {
        if out.len() >= MAX_THEME_TOKENS {
            break;
        }
        let normalized = key.trim().to_ascii_lowercase();
        if !valid_token_key(&normalized) {
            continue;
        }
        let Some(safe) = safe_token_value(&value) else {
            continue;
        };
        let entry_bytes = normalized.len() + safe.len();
        if total_bytes + entry_bytes > MAX_THEME_TOKENS_BYTES {
            break;
        }
        total_bytes += entry_bytes;
        out.insert(normalized, safe);
    }
    out
}

fn snapshot_for_policy(
    state: &HostAppearanceState,
    policy: PluginThemeSync,
) -> PluginThemeSnapshot {
    let theme = if state.dark { "dark" } else { "light" };
    match policy {
        PluginThemeSync::ModeOnly => PluginThemeSnapshot {
            theme,
            policy: policy.as_str(),
            skin: None,
            skin_id: None,
            tokens: None,
            backdrop: None,
            opacity: None,
        },
        PluginThemeSync::FollowHost | PluginThemeSync::Custom => PluginThemeSnapshot {
            theme,
            policy: policy.as_str(),
            skin: Some(state.skin.clone()),
            skin_id: state.skin_id.clone(),
            tokens: Some(state.tokens.clone()),
            backdrop: Some(state.backdrop),
            opacity: Some(state.opacity),
        },
    }
}

fn initial_snapshot_for_window(
    state: &HostAppearanceState,
    host_chrome: bool,
    policy: PluginThemeSync,
) -> PluginThemeSnapshot {
    let effective_policy = if host_chrome {
        PluginThemeSync::FollowHost
    } else {
        policy
    };
    snapshot_for_policy(state, effective_policy)
}

fn current_appearance_state() -> HostAppearanceState {
    let mut state = host_appearance()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    state.dark = HOST_THEME_DARK.load(Ordering::Relaxed);
    state
}

fn current_host_theme() -> &'static str {
    if HOST_THEME_DARK.load(Ordering::Relaxed) {
        "dark"
    } else {
        "light"
    }
}

fn record_window_theme_policy(label: &str, policy: PluginThemeSync) {
    plugin_theme_policies()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(label.to_string(), policy);
}

fn window_theme_policy(label: &str) -> PluginThemeSync {
    plugin_theme_policies()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(label)
        .copied()
        .unwrap_or(PluginThemeSync::ModeOnly)
}

fn clear_window_theme_policy(label: &str) {
    plugin_theme_policies()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(label);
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

fn loaded_host_entry<R: Runtime>(
    app: &AppHandle<R>,
    win: &WebviewWindow<R>,
    label: &str,
) -> Option<String> {
    if let Some(entry) = app
        .state::<crate::feature_scope::FeatureScopeRegistry>()
        .get_host_entry(label)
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

fn restore_feature_scope<R: Runtime>(app: &AppHandle<R>, label: &str, previous: Option<&str>) {
    let scope = app.state::<crate::feature_scope::FeatureScopeRegistry>();
    if let Some(feature_id) = previous {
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
    open_plugin_window_inner(app, id, None, None, None, None, None)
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
    open_plugin_window_inner(app, id, None, action, None, quick_input, None)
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
    open_plugin_window_inner(
        app,
        id,
        Some(entry),
        None,
        Some(feature_id),
        quick_input,
        None,
    )
}

/// 从原生快捷搜索激活结果打开插件窗口，并把初始查询词透传给插件页面。
pub fn open_plugin_window_with_query<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    entry: Option<&str>,
    feature_id: Option<&str>,
    initial_query: Option<&str>,
) -> Result<String, String> {
    open_plugin_window_inner(app, id, entry, None, feature_id, None, initial_query)
}

fn open_plugin_window_inner<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    entry: Option<&str>,
    action: Option<&str>,
    feature: Option<&str>,
    quick_input: Option<&str>,
    initial_query: Option<&str>,
) -> Result<String, String> {
    assert_off_main_thread("打开插件窗口", main_thread_id());
    if !valid_plugin_id(id) {
        return Err(format!("非法插件 ID '{id}'"));
    }
    let meta = app
        .state::<PluginRegistry>()
        .get(id)
        .ok_or_else(|| format!("未找到插件 '{id}'（请确认插件目录）"))?;
    let _provider_creation_guard = meta
        .launcher_provider
        .is_some()
        .then(crate::launcher_provider::provider_window_creation_guard);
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
    let appearance = current_appearance_state();
    let host_theme = if appearance.dark { "dark" } else { "light" };
    let target = if host_chrome {
        None
    } else {
        Some(plugin_url_with_skin(
            id,
            entry,
            action,
            feature,
            quick_input,
            initial_query,
            host_theme,
            (window.theme_sync == PluginThemeSync::FollowHost).then_some(appearance.skin.as_str()),
        )?)
    };
    let label = format!("plugin-{id}");
    record_window_theme_policy(&label, window.theme_sync);

    // 并发打开同一插件时，get_webview_window → build 必须整体串行；否则两个
    // worker 都会看到“不存在”，随后一个 build 成功、另一个因 label 冲突失败。
    let creation_lock = plugin_creation_lock(&label);
    let _creation_guard = creation_lock
        .lock()
        .unwrap_or_else(|error| error.into_inner());

    if let Some(win) = app.get_webview_window(&label) {
        let provider_window = crate::launcher_provider::is_pending_provider_window(win.label())
            || !win.is_visible().unwrap_or(true)
            || win.url().ok().is_some_and(|url| {
                crate::launcher_provider::provider_entry_matches_url(&meta, id, &url)
            });
        if provider_window {
            // 隐藏 provider 窗口与正常插件窗口共用 label。先注销 provider，
            // 再导航到正常入口，最后才显示，避免把后台页面短暂推到前台。
            crate::launcher_provider::clear_window_provider_lifecycle(app, win.label());
            restore_plugin_window_presentation(&win, &meta, window);
        }

        let prev_scope = app
            .state::<crate::feature_scope::FeatureScopeRegistry>()
            .get(&label);
        commit_feature_scope(app, &label, action, feature);

        let result: Result<(), String> = if host_chrome {
            // Host Shell 的 entry 存在 URL fragment 里，navigate 同一个 shell
            // 页面但换 entry 时只改 fragment，不触发 WebView2 的 PageLoadEvent::Finished。
            let entry_changed = loaded_host_entry(app, &win, &label).as_deref() != Some(entry);
            if provider_window || entry_changed {
                let shell_path = host_shell_path(HostShellSpec {
                    id,
                    name: &meta.name,
                    version: &meta.version,
                    entry,
                    action,
                    feature,
                    quick_input,
                    initial_query,
                    theme: host_theme,
                    skin: &appearance.skin,
                    theme_sync: window.theme_sync,
                });
                host_shell_navigation_url(app, &shell_path)
                    .and_then(|target| navigate_plugin_page(&win, target, provider_window))
            } else {
                (|| {
                    if let Some(feature_id) = action {
                        dispatch_feature_event(app, &win, "kitova:action", feature_id)?;
                    }
                    if let Some(feature_id) = feature {
                        dispatch_feature_event(app, &win, "kitova:feature", feature_id)?;
                    }
                    if let Some(input_id) = quick_input {
                        dispatch_feature_event(app, &win, "kitova:input", input_id)?;
                    }
                    if let Some(query_text) = initial_query {
                        dispatch_open_query_event(&win, query_text)?;
                    }
                    Ok(())
                })()
            }
        } else {
            (|| {
                let target = target
                    .as_ref()
                    .ok_or_else(|| "缺少插件内容 URL".to_string())?;
                let same_entry = !provider_window
                    && win
                        .url()
                        .map(|url| url.path() == target.path())
                        .unwrap_or(false);
                if same_entry {
                    if let Some(feature_id) = action {
                        dispatch_feature_event(app, &win, "kitova:action", feature_id)?;
                    }
                    if let Some(feature_id) = feature {
                        dispatch_feature_event(app, &win, "kitova:feature", feature_id)?;
                    }
                    if let Some(input_id) = quick_input {
                        dispatch_feature_event(app, &win, "kitova:input", input_id)?;
                    }
                    if let Some(query_text) = initial_query {
                        dispatch_open_query_event(&win, query_text)?;
                    }
                    Ok(())
                } else {
                    crate::launcher_provider::clear_window_provider_lifecycle(app, win.label());
                    navigate_plugin_page(&win, target.clone(), provider_window)
                }
            })()
        };

        if let Err(error) = result {
            restore_feature_scope(app, &label, prev_scope.as_deref());
            return Err(error);
        }
        if host_chrome {
            app.state::<crate::feature_scope::FeatureScopeRegistry>()
                .set_host_entry(&label, entry);
        }
        reveal_plugin_window(&win, host_theme);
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
                initial_query,
                theme: host_theme,
                skin: &appearance.skin,
                theme_sync: window.theme_sync,
            })
            .into(),
        )
    } else {
        WebviewUrl::External(target.ok_or_else(|| "缺少插件内容 URL".to_string())?)
    };

    let initial_snapshot = initial_snapshot_for_window(&appearance, host_chrome, window.theme_sync);
    let builder = WebviewWindowBuilder::new(app, &label, webview_url)
        .initialization_script(initial_theme_script(&initial_snapshot));
    // 图片工具箱需要浏览器原生 FileList 才能拖入并立即预览；
    // Tauri 默认的原生拖放处理器会先行拦截，Windows WebView2 下 drop 事件拿不到文件。
    // 只对这个插件释放 HTML5 拖放，其他插件（例如二维码）继续使用原生 path 事件。
    let builder = if uses_dom_file_drop(id) {
        builder.disable_drag_drop_handler()
    } else {
        builder
    };
    let page_load_app = app.clone();
    let page_load_label = label.clone();
    let builder = builder.on_page_load(move |_, payload| {
        if matches!(payload.event(), PageLoadEvent::Started) {
            crate::launcher_provider::handle_page_load_started(
                &page_load_app,
                &page_load_label,
                payload.url(),
            );
        }
        if matches!(payload.event(), PageLoadEvent::Finished) {
            crate::launcher_provider::observe_page_load_finished(&page_load_label, payload.url());
        }
    });
    // 必须在 build() 之前提交权限范围，避免页面首帧脚本抢跑绕过 Feature 限制。
    commit_feature_scope(app, &label, action, feature);
    let win = match builder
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
    {
        Ok(win) => win,
        Err(error) => {
            app.state::<crate::feature_scope::FeatureScopeRegistry>()
                .clear(&label);
            return Err(error.to_string());
        }
    };

    // 插件窗口销毁时，按插件声明决定回收还是保活原生 sidecar 进程
    let app2 = app.clone();
    let id2 = id.to_string();
    let label2 = label.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            use tauri::Manager as _;
            clear_window_theme_policy(&label2);
            crate::launcher_provider::clear_window_provider_lifecycle(&app2, &label2);
            crate::native::handle_window_destroyed(app2.clone(), id2.clone(), label2.clone());
            let scope = app2.state::<crate::feature_scope::FeatureScopeRegistry>();
            scope.clear(&label2);
            scope.clear_host_entry(&label2);
        }
    });

    if host_chrome {
        app.state::<crate::feature_scope::FeatureScopeRegistry>()
            .set_host_entry(&label, entry);
    }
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
    initial_query: Option<&'a str>,
    theme: &'a str,
    skin: &'a str,
    theme_sync: PluginThemeSync,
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
        format!(
            "kt_skin={}",
            utf8_percent_encode(spec.skin, NON_ALPHANUMERIC)
        ),
        format!(
            "kt_theme_sync={}",
            utf8_percent_encode(spec.theme_sync.as_str(), NON_ALPHANUMERIC)
        ),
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
    if let Some(initial_query) = spec.initial_query {
        query.push(format!(
            "kt_query={}",
            utf8_percent_encode(initial_query, NON_ALPHANUMERIC)
        ));
    }
    format!("index.html#/plugin-host?{}", query.join("&"))
}

fn join_host_shell_url(base: &tauri::Url, path: &str) -> Result<tauri::Url, String> {
    base.join(path).map_err(|error| error.to_string())
}

/// 找到宿主自身页面的基地址。优先复用现有 main/quick 窗口，确保 dev server、
/// 生产 `tauri.localhost` 与自定义 https scheme 都保持一致。
fn host_app_base_url<R: Runtime>(app: &AppHandle<R>) -> Result<tauri::Url, String> {
    for label in ["main", "quick"] {
        if let Some(win) = app.get_webview_window(label) {
            if let Ok(url) = win.url() {
                if url.join("index.html").is_ok() {
                    return Ok(url);
                }
            }
        }
    }
    for (label, win) in app.webview_windows() {
        if label.starts_with("plugin-") {
            continue;
        }
        if let Ok(url) = win.url() {
            if url.join("index.html").is_ok() {
                return Ok(url);
            }
        }
    }
    #[cfg(dev)]
    if let Some(url) = app.config().build.dev_url.as_ref() {
        return Ok(url.clone());
    }
    #[cfg(not(dev))]
    if let Some(tauri::utils::config::FrontendDist::Url(url)) =
        app.config().build.frontend_dist.as_ref()
    {
        return Ok(url.clone());
    }
    let fallback = if cfg!(windows) {
        "http://tauri.localhost/"
    } else {
        "tauri://localhost/"
    };
    tauri::Url::parse(fallback).map_err(|error| error.to_string())
}

fn host_shell_navigation_url<R: Runtime>(
    app: &AppHandle<R>,
    path: &str,
) -> Result<tauri::Url, String> {
    join_host_shell_url(&host_app_base_url(app)?, path)
}

/// 构造插件入口 URL；执行通道参数统一由桥脚本消费。
fn plugin_url(
    id: &str,
    entry: &str,
    action: Option<&str>,
    feature: Option<&str>,
    quick_input: Option<&str>,
    initial_query: Option<&str>,
    theme: &str,
) -> Result<tauri::Url, String> {
    plugin_url_with_skin(
        id,
        entry,
        action,
        feature,
        quick_input,
        initial_query,
        theme,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn plugin_url_with_skin(
    id: &str,
    entry: &str,
    action: Option<&str>,
    feature: Option<&str>,
    quick_input: Option<&str>,
    initial_query: Option<&str>,
    theme: &str,
    skin: Option<&str>,
) -> Result<tauri::Url, String> {
    // Windows 会把 plugin://localhost/... 映射成 http://plugin.localhost/...；
    // host 必须保持 localhost，Tauri 才会把窗口 IPC 判定为 local 并应用插件 ACL。
    let mut url = format!(
        "plugin://localhost/{}/{}",
        id,
        utf8_percent_encode(entry, PATH_SEGMENT)
    );
    let mut query: Vec<String> = vec![format!("kt_theme={theme}")];
    if let Some(skin_name) = skin {
        query.push(format!(
            "kt_skin={}",
            utf8_percent_encode(skin_name, NON_ALPHANUMERIC)
        ));
    }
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
    if let Some(initial_query) = initial_query {
        query.push(format!(
            "kt_query={}",
            utf8_percent_encode(initial_query, NON_ALPHANUMERIC)
        ));
    }
    url.push('?');
    url.push_str(&query.join("&"));
    tauri::Url::parse(&url).map_err(|e| e.to_string())
}

/// 无头动作窗口的内容 URL：带上 `kt_action` 与 `kt_request`，桥脚本据此执行
/// 并回传结果。隐藏窗口直接加载插件页面，不经过 Host Chrome。
pub(crate) fn headless_action_url(
    id: &str,
    entry: &str,
    action: &str,
    request_id: &str,
    quick_input: Option<&str>,
    dynamic_entry: Option<&str>,
) -> Result<tauri::Url, String> {
    let url = plugin_url(
        id,
        entry,
        Some(action),
        None,
        quick_input,
        None,
        current_host_theme(),
    )?;
    let mut joined = format!(
        "{url}&kt_request={}",
        utf8_percent_encode(request_id, NON_ALPHANUMERIC)
    );
    if let Some(entry_id) = dynamic_entry {
        joined.push_str(&format!(
            "&kt_entry={}",
            utf8_percent_encode(entry_id, NON_ALPHANUMERIC)
        ));
    }
    tauri::Url::parse(&joined).map_err(|error| error.to_string())
}

fn initial_theme_script(snapshot: &PluginThemeSnapshot) -> String {
    let serialized = serde_json::to_string(snapshot).unwrap_or_else(|_| "{}".to_string());
    format!("window.__KITOVA_INITIAL_THEME__ = {serialized};")
}

fn dispatch_plugin_snapshot<R: Runtime>(
    win: &WebviewWindow<R>,
    snapshot: &PluginThemeSnapshot,
) -> Result<(), String> {
    let detail = serde_json::to_string(snapshot).map_err(|e| format!("序列化主题快照失败: {e}"))?;
    let js = format!(
        "window.__KITOVA_INITIAL_THEME__ = {detail}; window.dispatchEvent(new CustomEvent('kitova:theme', {{ detail: {detail} }}))"
    );
    win.eval(&js)
        .map_err(|e| format!("同步插件窗口主题失败: {e}"))
}

fn reveal_plugin_window<R: Runtime>(win: &WebviewWindow<R>, theme: &str) {
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
    let _ = win.set_theme(Some(native_theme(theme)));
    let state = current_appearance_state();
    let policy = window_theme_policy(win.label());
    let is_host_shell = win
        .url()
        .ok()
        .and_then(|url| url.fragment().map(|f| f.starts_with("/plugin-host")))
        .unwrap_or(false);
    let effective_policy = if is_host_shell {
        PluginThemeSync::FollowHost
    } else {
        policy
    };
    let snapshot = snapshot_for_policy(&state, effective_policy);
    let _ = dispatch_plugin_snapshot(win, &snapshot);
}

fn restore_plugin_window_presentation<R: Runtime>(
    win: &WebviewWindow<R>,
    meta: &crate::core::plugin::PluginMeta,
    window: ResolvedPluginWindow,
) {
    let _ = win.set_title(&format!("{} v{}", meta.name, meta.version));
    let _ = win.set_size(tauri::LogicalSize::new(window.width, window.height));
    let _ = win.set_min_size(Some(tauri::LogicalSize::new(
        window.min_width,
        window.min_height,
    )));
    let _ = win.set_decorations(window.decorations);
    let _ = win.set_resizable(window.resizable);
    let _ = win.set_skip_taskbar(false);
    let _ = win.center();
}

fn navigate_plugin_page<R: Runtime>(
    win: &WebviewWindow<R>,
    target: tauri::Url,
    wait_for_load: bool,
) -> Result<(), String> {
    let target = crate::webview_navigation::navigation_url(&target)?;
    if !wait_for_load {
        return win.navigate(target).map_err(|error| error.to_string());
    }

    let wait = crate::launcher_provider::prepare_page_load_wait(win.label(), &target);
    if let Err(error) = win.navigate(target) {
        crate::launcher_provider::cancel_page_load_wait(wait);
        return Err(error.to_string());
    }
    crate::launcher_provider::wait_for_page_load(wait, PLUGIN_PAGE_LOAD_TIMEOUT)
}

fn broadcast_appearance(app: &AppHandle, state: &HostAppearanceState) {
    let theme = if state.dark { "dark" } else { "light" };
    for (label, win) in app.webview_windows() {
        if label.starts_with("plugin-") {
            let _ = win.set_theme(Some(native_theme(theme)));
            let is_host_shell = win
                .url()
                .ok()
                .and_then(|url| url.fragment().map(|f| f.starts_with("/plugin-host")))
                .unwrap_or(false);
            let policy = if is_host_shell {
                PluginThemeSync::FollowHost
            } else {
                window_theme_policy(&label)
            };
            let snapshot = snapshot_for_policy(state, policy);
            let _ = dispatch_plugin_snapshot(&win, &snapshot);
        }
    }
}

#[tauri::command]
pub fn set_host_theme(app: AppHandle, dark: bool) {
    HOST_THEME_DARK.store(dark, Ordering::Relaxed);
    let state = {
        let mut guard = host_appearance()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        guard.dark = dark;
        guard.clone()
    };
    broadcast_appearance(&app, &state);
}

#[tauri::command]
pub fn set_host_appearance(app: AppHandle, appearance: HostAppearancePayload) {
    let dark = appearance.theme == "dark";
    HOST_THEME_DARK.store(dark, Ordering::Relaxed);
    let skin = sanitize_skin(&appearance.skin);
    let skin_id = if skin == "custom" {
        sanitize_skin_id(appearance.skin_id.as_deref())
    } else {
        None
    };
    let tokens = sanitize_tokens(appearance.tokens);
    let opacity = appearance
        .opacity
        .clamp(STANDALONE_OPACITY_MIN, STANDALONE_OPACITY_MAX);
    let state = {
        let mut guard = host_appearance()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        guard.dark = dark;
        guard.skin = skin;
        guard.skin_id = skin_id;
        guard.tokens = tokens;
        guard.backdrop = appearance.backdrop;
        guard.opacity = opacity;
        guard.clone()
    };
    broadcast_appearance(&app, &state);
}

/// 让已打开的插件窗口切换到某个 action / feature。
///
/// 用 `eval` 派发 `CustomEvent` 而不是改 `location.search` —— 后者会重新加载，
/// 插件正在编辑的内容与滚动位置全丢。ID 用 `serde_json` 序列化，避免拼出可执行代码。
fn feature_event_changes_scope(event: &str) -> bool {
    matches!(event, "kitova:action" | "kitova:feature")
}

fn dispatch_open_query_event<R: Runtime>(
    win: &WebviewWindow<R>,
    query: &str,
) -> Result<(), String> {
    let detail = serde_json::json!({ "query": query }).to_string();
    let js = format!(
        "window.dispatchEvent(new CustomEvent('kitova:open-query', {{ detail: {detail} }}))"
    );
    win.eval(&js)
        .map_err(|e| format!("通知插件填充搜索词失败: {e}"))
}

fn dispatch_feature_event<R: Runtime>(
    app: &AppHandle<R>,
    win: &WebviewWindow<R>,
    event: &str,
    feature_id: &str,
) -> Result<(), String> {
    let rotates_scope = feature_event_changes_scope(event);
    if rotates_scope {
        // Feature / action 变化表示当前页面作用域已切换；先注销旧 provider。
        crate::launcher_provider::clear_window_provider(app, win.label());
    }
    let detail = serde_json::json!({ "id": feature_id }).to_string();
    let event = serde_json::json!(event).to_string();
    let rotate_script = if rotates_scope {
        // 页内 token 必须先轮换，旧 provider 的响应/激活才会被页面拒绝。
        "try { if (typeof window.__KitovaRotateLauncherScope === 'function') window.__KitovaRotateLauncherScope(); } catch (_) {}\n"
    } else {
        ""
    };
    let js = format!(
        "{rotate_script}window.dispatchEvent(new CustomEvent({event}, {{ detail: {detail} }}))"
    );
    win.eval(&js)
        .map_err(|e| format!("通知插件切换功能失败: {e}"))
}

/// 关闭插件窗口并立即回收 sidecar（窗口 Destroyed 事件也会回收一次，重复调用安全）。
pub fn close_plugin_window<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let label = format!("plugin-{id}");
    crate::launcher_provider::clear_window_provider_lifecycle(app, &label);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }
    app.state::<crate::native::NativeManager>().kill_plugin(id);
    let scope = app.state::<crate::feature_scope::FeatureScopeRegistry>();
    scope.clear(&label);
    scope.clear_host_entry(&label);
    crate::dynamic_features::clear_plugin(app, id);
}

/// 关闭插件的全部运行时窗口（可见窗口 / provider / 动态入口后台页 / 无头动作），
/// 并回收 sidecar。与 `close_plugin_window` 不同：不改变授权与启用状态，
/// provider 会在下一次快捷面板查询时按需重建。
pub fn close_plugin_all_windows<R: Runtime>(app: &AppHandle<R>, id: &str) -> usize {
    let exact = format!("plugin-{id}");
    let prefix = format!("plugin-{id}:");
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|label| *label == &exact || label.starts_with(&prefix))
        .cloned()
        .collect();
    let mut closed = 0;
    for label in &labels {
        crate::launcher_provider::clear_window_provider_lifecycle(app, label);
        let scope = app.state::<crate::feature_scope::FeatureScopeRegistry>();
        scope.clear(label);
        scope.clear_host_entry(label);
        if let Some(win) = app.get_webview_window(label) {
            if win.close().is_ok() {
                closed += 1;
            }
        }
    }
    // 窗口遍历已覆盖动态后台页；显式清理条目在窗口不存在时也能保持状态一致。
    crate::dynamic_features::clear_plugin(app, id);
    app.state::<crate::native::NativeManager>().kill_plugin(id);
    closed
}

/// 插件目录更新后重载已打开的插件窗口，让新资源立即生效。
pub fn reload_plugin_window<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let label = format!("plugin-{id}");
    crate::launcher_provider::clear_window_provider(app, &label);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.reload();
    }
    crate::dynamic_features::reload_plugin(app, id);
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
        if crate::core::plugin::is_headless_action_label(&label) {
            // 无头动作窗口是短生命周期子窗口，由动作执行本身回收。
            continue;
        }
        if crate::core::plugin::is_dynamic_window_label(&label) {
            let meta = app.state::<PluginRegistry>().get(&id);
            let valid = meta
                .as_ref()
                .map(|m| {
                    !m.is_draft()
                        && is_authorized(m)
                        && (m.system || !crate::store::plugin_state::is_disabled(app, &id))
                        && m.dynamic_features.is_some()
                })
                .unwrap_or(false);
            if valid {
                if affected_ids.contains(&id) {
                    let _ = win.reload();
                }
            } else {
                let _ = win.close();
                app.state::<crate::dynamic_features::DynamicFeatureStore>()
                    .clear(&id);
                app.state::<crate::feature_scope::FeatureScopeRegistry>()
                    .clear(&label);
            }
            continue;
        }
        let meta = app.state::<PluginRegistry>().get(&id);
        let hidden_provider = !win.is_visible().unwrap_or(true);
        let valid = meta
            .as_ref()
            .map(|m| {
                !m.is_draft()
                    && is_authorized(m)
                    && (m.system || !crate::store::plugin_state::is_disabled(app, &id))
                    && (!hidden_provider || m.launcher_provider.is_some())
            })
            .unwrap_or(false);
        if valid {
            if affected_ids.contains(&id) {
                crate::launcher_provider::clear_window_provider(app, &label);
                let _ = win.reload();
            }
        } else {
            crate::launcher_provider::clear_window_provider_lifecycle(app, &label);
            let _ = win.close();
            app.state::<crate::native::NativeManager>().kill_plugin(&id);
            let scope = app.state::<crate::feature_scope::FeatureScopeRegistry>();
            scope.clear(&label);
            scope.clear_host_entry(&label);
        }
    }
    crate::native::reconcile_background_sidecars(app, affected_ids);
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

fn open_native_activation_window(
    app: &AppHandle,
    plugin_id: &str,
    feature_id: Option<&str>,
    initial_query: Option<&str>,
) -> Result<(), String> {
    let meta = app
        .state::<PluginRegistry>()
        .get(plugin_id)
        .ok_or_else(|| format!("未找到插件 '{plugin_id}'"))?;
    let (resolved_feature, entry) = match feature_id {
        Some(fid) => {
            let feature = meta
                .features
                .iter()
                .find(|item| item.id == fid)
                .ok_or_else(|| format!("插件 '{plugin_id}' 未声明功能 '{fid}'"))?;
            let entry = feature.entry.clone();
            (Some(feature.id.clone()), entry)
        }
        None => (None, None),
    };
    open_plugin_window_with_query(
        app,
        plugin_id,
        entry.as_deref(),
        resolved_feature.as_deref(),
        initial_query,
    )
    .map(|_| ())
}

#[tauri::command]
pub async fn launcher_activate_result(
    app: AppHandle,
    window: WebviewWindow,
    key: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        match crate::launcher_provider::launcher_activate_result_dispatch(&app, &window, &key)? {
            None | Some((_, crate::launcher_provider::NativeActivationAction::Handled)) => Ok(()),
            Some((
                plugin_id,
                crate::launcher_provider::NativeActivationAction::OpenWindow {
                    feature_id,
                    initial_query,
                },
            )) => open_native_activation_window(
                &app,
                &plugin_id,
                feature_id.as_deref(),
                initial_query.as_deref(),
            ),
        }
    })
    .await
    .map_err(|error| format!("任务调度失败: {error}"))?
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
            None,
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
        let url = plugin_url("hello", "index.html", None, None, None, None, "light").unwrap();
        assert_eq!(url.path(), "/hello/index.html");
        assert_eq!(url.query(), Some("kt_theme=light"));

        let with_query = plugin_url(
            "hello",
            "index.html",
            None,
            None,
            None,
            Some("report 2026"),
            "dark",
        )
        .unwrap();
        assert!(with_query
            .query()
            .unwrap()
            .contains("kt_query=report%202026"));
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
            initial_query: None,
            theme: "dark",
            skin: "liquid-glass",
            theme_sync: PluginThemeSync::FollowHost,
        });
        assert!(path.starts_with("index.html#/plugin-host?"));
        assert!(path.contains("id=hello"));
        assert!(path.contains("name=Hello%20%E6%8F%92%E4%BB%B6"));
        assert!(path.contains("entry=pages%2Fmain%2Ehtml"));
        assert!(path.contains("kt_feature=module%2Da"));
        assert!(path.contains("kt_action=run"));
        assert!(path.contains("kt_input=qi%2D42"));
        assert!(path.contains("kt_theme=dark"));
        assert!(path.contains("kt_skin=liquid%2Dglass"));
        assert!(path.contains("kt_theme_sync=follow%2Dhost"));
    }

    #[test]
    fn sanitizes_theme_tokens_and_respects_policy_projection() {
        let mut raw = BTreeMap::new();
        raw.insert("--kt-bg".to_string(), "#101820".to_string());
        raw.insert("--kt-accent".to_string(), "url(https://evil)".to_string());
        raw.insert("--other-var".to_string(), "red".to_string());
        raw.insert(
            "--kt-surface".to_string(),
            "rgba(0,0,0,0.5);bad".to_string(),
        );
        let tokens = sanitize_tokens(raw);
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens.get("--kt-bg").map(String::as_str), Some("#101820"));

        let state = HostAppearanceState {
            dark: true,
            skin: "liquid-glass".to_string(),
            skin_id: None,
            tokens,
            backdrop: true,
            opacity: 82,
        };
        let mode_only = snapshot_for_policy(&state, PluginThemeSync::ModeOnly);
        assert_eq!(mode_only.theme, "dark");
        assert!(mode_only.skin.is_none());
        assert!(mode_only.tokens.is_none());
        assert!(mode_only.backdrop.is_none());
        assert!(mode_only.opacity.is_none());

        let follow = snapshot_for_policy(&state, PluginThemeSync::FollowHost);
        assert_eq!(follow.theme, "dark");
        assert_eq!(follow.skin.as_deref(), Some("liquid-glass"));
        assert_eq!(follow.backdrop, Some(true));
        assert_eq!(follow.opacity, Some(82));
        assert_eq!(
            follow
                .tokens
                .as_ref()
                .and_then(|m| m.get("--kt-bg"))
                .map(String::as_str),
            Some("#101820")
        );

        let host_shell = initial_snapshot_for_window(&state, true, PluginThemeSync::ModeOnly);
        assert_eq!(host_shell.policy, "follow-host");
        assert_eq!(host_shell.skin.as_deref(), Some("liquid-glass"));
        assert_eq!(host_shell.opacity, Some(82));
        assert_eq!(
            host_shell
                .tokens
                .as_ref()
                .and_then(|m| m.get("--kt-bg"))
                .map(String::as_str),
            Some("#101820")
        );

        let native_mode_only =
            initial_snapshot_for_window(&state, false, PluginThemeSync::ModeOnly);
        assert_eq!(native_mode_only.policy, "mode-only");
        assert!(native_mode_only.skin.is_none());
        assert!(native_mode_only.tokens.is_none());
    }

    #[test]
    fn provider_window_reuses_host_origin_when_navigating_to_plugin_shell() {
        let dev = tauri::Url::parse("http://localhost:1420/").unwrap();
        let dev_target = join_host_shell_url(&dev, "index.html#/plugin-host?id=hello").unwrap();
        assert_eq!(dev_target.host_str(), Some("localhost"));
        assert_eq!(dev_target.path(), "/index.html");
        assert_eq!(dev_target.fragment(), Some("/plugin-host?id=hello"));

        let production = tauri::Url::parse("http://tauri.localhost/").unwrap();
        let production_target =
            join_host_shell_url(&production, "index.html#/plugin-host?id=hello").unwrap();
        assert_eq!(production_target.host_str(), Some("tauri.localhost"));
        assert_eq!(production_target.path(), "/index.html");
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
    fn only_scope_changing_events_rotate_launcher_page_token() {
        assert!(feature_event_changes_scope("kitova:action"));
        assert!(feature_event_changes_scope("kitova:feature"));
        assert!(!feature_event_changes_scope("kitova:input"));
        assert!(!feature_event_changes_scope("kitova:tab"));
    }

    #[test]
    fn only_image_toolkit_uses_dom_file_drop() {
        assert!(uses_dom_file_drop("image-toolkit"));
        assert!(!uses_dom_file_drop("qrcode"));
        assert!(!uses_dom_file_drop("file-toolkit"));
    }
}
