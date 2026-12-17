//! 快捷面板实时搜索 IPC 与 provider 投递边界。
//!
//! quick 只提交 debounce 后的 query；插件页面只接收 query/cancel/activate
//! 事件并返回 provider 结果。宿主生成 opaque key，激活时重新核验 provider
//! 注册、插件授权/启用、顶层窗口 URL、Feature scope、page token 与 query id。

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::ThreadId;
use std::time::{Duration, Instant};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capability::launcher::{
    LauncherCancellation, LauncherProviderRegistration, LauncherProviderStore,
    LauncherQueryResponse, LauncherResultInput, MAX_PAGE_TOKEN_BYTES, MAX_PAGE_URL_BYTES,
    MAX_QUERY_BYTES, QUERY_TIMEOUT,
};
use crate::capability::PluginContext;
use crate::core::permission::Permission;
use crate::core::plugin::{is_authorized, plugin_id_from_label, valid_plugin_id, PluginMeta};
use crate::feature_scope::FeatureScopeRegistry;
use crate::registry::PluginRegistry;

const QUICK_LABEL: &str = "quick";
const PLUGIN_PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'/');
const PROVIDER_WINDOW_WIDTH: f64 = 520.0;
const PROVIDER_WINDOW_HEIGHT: f64 = 460.0;
const PROVIDER_REGISTRATION_TIMEOUT: Duration = Duration::from_millis(1500);
const PROVIDER_REGISTRATION_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProviderWindowOptions {
    visible: bool,
    skip_taskbar: bool,
    decorations: bool,
    resizable: bool,
    focused: bool,
}

const PROVIDER_WINDOW_OPTIONS: ProviderWindowOptions = ProviderWindowOptions {
    visible: false,
    skip_taskbar: true,
    decorations: false,
    resizable: false,
    focused: false,
};

static LAUNCHER_MAIN_THREAD: OnceLock<ThreadId> = OnceLock::new();
static BACKGROUND_PROVIDERS_STARTED: OnceLock<()> = OnceLock::new();
static PROVIDER_CREATE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static PENDING_PROVIDER_REGISTRATIONS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static PENDING_PAGE_LOADS: OnceLock<Mutex<HashMap<String, PendingPageLoad>>> = OnceLock::new();
static NEXT_PAGE_LOAD_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderWindowAction {
    Reuse,
    Create,
}

fn creation_lock() -> &'static Mutex<()> {
    PROVIDER_CREATE_LOCK.get_or_init(|| Mutex::new(()))
}

pub(crate) fn provider_window_creation_guard() -> MutexGuard<'static, ()> {
    creation_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

fn pending_registrations() -> &'static Mutex<HashSet<String>> {
    PENDING_PROVIDER_REGISTRATIONS.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PageLoadTarget {
    scheme: String,
    host: Option<String>,
    port: Option<u16>,
    path: String,
    query: Option<String>,
}

impl PageLoadTarget {
    fn from_url(url: &tauri::Url) -> Self {
        Self {
            scheme: url.scheme().to_string(),
            host: url.host_str().map(str::to_string),
            port: url.port_or_known_default(),
            path: url.path().to_string(),
            query: url.query().map(str::to_string),
        }
    }

    fn is_plugin_origin(&self) -> bool {
        (self.scheme == "plugin" && self.host.as_deref() == Some("localhost"))
            || (matches!(self.scheme.as_str(), "http" | "https")
                && self.host.as_deref() == Some("plugin.localhost"))
    }

    fn matches(&self, url: &tauri::Url) -> bool {
        let other = Self::from_url(url);
        // Windows WebView2 会把 plugin://localhost/... 呈现为
        // http://plugin.localhost/...，两者是同一个插件页面，只比较路径与查询。
        if self.is_plugin_origin() && other.is_plugin_origin() {
            return self.path == other.path && self.query == other.query;
        }
        self == &other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageLoadOutcome {
    Loaded,
    Superseded,
}

type PageLoadCompletion = Arc<(Mutex<Option<PageLoadOutcome>>, Condvar)>;

struct PendingPageLoad {
    id: u64,
    target: PageLoadTarget,
    completion: PageLoadCompletion,
}

pub(crate) struct PageLoadWait {
    window_label: String,
    id: u64,
    completion: PageLoadCompletion,
}

fn pending_page_loads() -> &'static Mutex<HashMap<String, PendingPageLoad>> {
    PENDING_PAGE_LOADS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn complete_page_load(completion: &PageLoadCompletion, outcome: PageLoadOutcome) {
    let (state, ready) = &**completion;
    let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
    if state.is_none() {
        *state = Some(outcome);
        ready.notify_all();
    }
}

fn remove_page_load_wait(window_label: &str, id: u64) {
    let removed = {
        let mut pending = pending_page_loads()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if pending
            .get(window_label)
            .is_some_and(|pending| pending.id == id)
        {
            pending.remove(window_label)
        } else {
            None
        }
    };
    if let Some(removed) = removed {
        complete_page_load(&removed.completion, PageLoadOutcome::Superseded);
    }
}

pub(crate) fn prepare_page_load_wait(window_label: &str, target: &tauri::Url) -> PageLoadWait {
    let id = NEXT_PAGE_LOAD_ID.fetch_add(1, Ordering::Relaxed);
    let completion: PageLoadCompletion = Arc::new((Mutex::new(None), Condvar::new()));
    let pending = PendingPageLoad {
        id,
        target: PageLoadTarget::from_url(target),
        completion: completion.clone(),
    };
    let previous = pending_page_loads()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(window_label.to_string(), pending);
    if let Some(previous) = previous {
        complete_page_load(&previous.completion, PageLoadOutcome::Superseded);
    }
    PageLoadWait {
        window_label: window_label.to_string(),
        id,
        completion,
    }
}

pub(crate) fn cancel_page_load_wait(wait: PageLoadWait) {
    remove_page_load_wait(&wait.window_label, wait.id);
}

pub(crate) fn observe_page_load_finished(window_label: &str, url: &tauri::Url) {
    let completed = {
        let mut pending = pending_page_loads()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if pending
            .get(window_label)
            .is_some_and(|pending| pending.target.matches(url))
        {
            pending.remove(window_label)
        } else {
            None
        }
    };
    if let Some(completed) = completed {
        complete_page_load(&completed.completion, PageLoadOutcome::Loaded);
    }
}

pub(crate) fn wait_for_page_load(wait: PageLoadWait, timeout: Duration) -> Result<(), String> {
    let (state, ready) = &*wait.completion;
    let guard = state.lock().unwrap_or_else(|error| error.into_inner());
    let (mut guard, timed_out) = ready
        .wait_timeout_while(guard, timeout, |state| state.is_none())
        .unwrap_or_else(|error| error.into_inner());
    let outcome = guard.take();
    drop(guard);

    match outcome {
        Some(PageLoadOutcome::Loaded) => Ok(()),
        Some(PageLoadOutcome::Superseded) => Err("插件页面导航已被新的导航请求替换".to_string()),
        None => {
            remove_page_load_wait(&wait.window_label, wait.id);
            if timed_out.timed_out() {
                Err(format!(
                    "插件页面导航未在 {} ms 内完成",
                    timeout.as_millis()
                ))
            } else {
                Err("插件页面导航未完成".to_string())
            }
        }
    }
}

fn mark_provider_pending(window_label: &str) {
    pending_registrations()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(window_label.to_string());
}

fn clear_provider_pending(window_label: &str) {
    pending_registrations()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(window_label);
}

fn pending_provider_labels() -> Vec<String> {
    pending_registrations()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .iter()
        .cloned()
        .collect()
}

pub(crate) fn is_pending_provider_window(window_label: &str) -> bool {
    pending_registrations()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .contains(window_label)
}

fn assert_off_launcher_thread(what: &str, main_thread: Option<ThreadId>) {
    assert!(
        main_thread != Some(std::thread::current().id()),
        "{what} 不能在主线程上调用：创建 WebView 需要主线程继续跑事件循环，会自己等自己（界面卡死）。\
         启动与查询路径必须使用后台 worker / spawn_blocking"
    );
}

fn provider_window_action(
    meta: &PluginMeta,
    disabled: bool,
    window_exists: bool,
) -> Result<ProviderWindowAction, String> {
    if meta.is_draft() {
        return Err(format!("插件 '{}' 当前不可用", meta.id));
    }
    let provider = meta
        .launcher_provider
        .as_ref()
        .ok_or_else(|| format!("插件 '{}' 未声明 launcherProvider", meta.id))?;
    provider.validate()?;
    if !meta
        .permissions
        .iter()
        .any(|permission| permission == Permission::LauncherProvide.as_str())
    {
        return Err(format!(
            "插件 '{}' 未声明 launcher:provide 权限，不能启动后台 provider",
            meta.id
        ));
    }
    if !is_authorized(meta) {
        return Err(format!("插件 '{}' 未授权或权限已变更", meta.id));
    }
    if disabled {
        return Err(format!("插件 '{}' 已停用", meta.id));
    }
    Ok(if window_exists {
        ProviderWindowAction::Reuse
    } else {
        ProviderWindowAction::Create
    })
}

fn provider_entry_url(id: &str, entry: &str) -> Result<tauri::Url, String> {
    let url = format!(
        "plugin://localhost/{id}/{}",
        utf8_percent_encode(entry, PLUGIN_PATH_SEGMENT)
    );
    tauri::Url::parse(&url).map_err(|error| error.to_string())
}

pub(crate) fn provider_entry_matches_url(meta: &PluginMeta, id: &str, url: &tauri::Url) -> bool {
    let Some(provider) = meta.launcher_provider.as_ref() else {
        return false;
    };
    provider_entry_url(id, &provider.entry)
        .map(|expected| expected.path() == url.path())
        .unwrap_or(false)
}

fn provider_candidate_ids<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    app.state::<PluginRegistry>()
        .list()
        .into_iter()
        .filter(|meta| {
            let disabled = !meta.system && crate::store::plugin_state::is_disabled(app, &meta.id);
            provider_window_action(meta, disabled, false).is_ok()
        })
        .map(|meta| meta.id)
        .collect()
}

fn ensure_eligible_provider_windows<R: Runtime>(app: &AppHandle<R>) {
    for id in provider_candidate_ids(app) {
        if let Err(error) = ensure_provider_window(app, &id) {
            eprintln!("[Kitova] 启动后台 provider 失败（{id}）: {error}");
        }
    }
}

fn wait_for_pending_provider_registrations<R: Runtime>(app: &AppHandle<R>, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let pending = pending_provider_labels();
        if pending.is_empty() {
            return;
        }
        for label in &pending {
            if app.get_webview_window(label).is_none() {
                clear_provider_pending(label);
            }
        }
        if pending_provider_labels().is_empty() {
            return;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            for label in pending_provider_labels() {
                eprintln!("[Kitova] 后台 provider '{label}' 注册超时，已移除等待标记");
                clear_provider_pending(&label);
            }
            return;
        }
        std::thread::sleep(remaining.min(PROVIDER_REGISTRATION_POLL_INTERVAL));
    }
}

pub(crate) fn start_background_providers(_app: AppHandle) {
    let _ = LAUNCHER_MAIN_THREAD.set(std::thread::current().id());
}

/// 首次唤起快捷面板时在后台预热有资格的 provider 窗口，避免开机常驻空耗数百 MB 内存。
pub(crate) fn warm_providers_async<R: Runtime>(app: AppHandle<R>) {
    if BACKGROUND_PROVIDERS_STARTED.set(()).is_err() {
        return;
    }
    let app = app.clone();
    let spawn = std::thread::Builder::new()
        .name("launcher-provider-bootstrap".to_string())
        .spawn(move || ensure_eligible_provider_windows(&app));
    if let Err(error) = spawn {
        eprintln!("[Kitova] 后台 provider 启动线程创建失败: {error}");
    }
}

fn require_quick<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    if window.label() != QUICK_LABEL {
        return Err("该命令仅限快捷面板调用".to_string());
    }
    Ok(())
}

fn validate_query(query: &str) -> Result<(), String> {
    if query.len() > MAX_QUERY_BYTES {
        return Err(format!("query 超过 {MAX_QUERY_BYTES} 个 UTF-8 字节上限"));
    }
    Ok(())
}

fn validate_page_identity(page_token: &str, page_url: &str) -> Result<(), String> {
    if page_token.is_empty() || page_token.len() > MAX_PAGE_TOKEN_BYTES {
        return Err(format!(
            "page token 必须为 1..={MAX_PAGE_TOKEN_BYTES} 个 UTF-8 字节"
        ));
    }
    if page_url.is_empty() || page_url.len() > MAX_PAGE_URL_BYTES {
        return Err(format!(
            "page URL 必须为 1..={MAX_PAGE_URL_BYTES} 个 UTF-8 字节"
        ));
    }
    Ok(())
}

fn validate_provider_registration(
    app: &AppHandle,
    window: &WebviewWindow,
    registration: &LauncherProviderRegistration,
) -> Result<(), String> {
    let Some(meta) = app.state::<PluginRegistry>().get(&registration.plugin_id) else {
        return Err(format!("插件 '{}' 已卸载", registration.plugin_id));
    };
    if meta.is_draft() {
        return Err(format!("插件 '{}' 当前不可用", registration.plugin_id));
    }
    let ctx = PluginContext::from_window(app, window)?;
    ctx.require(Permission::LauncherProvide)?;

    let current_window_url = window.url().map_err(|error| error.to_string())?.to_string();
    if current_window_url != registration.window_url {
        return Err("插件窗口已导航，provider 已失效".to_string());
    }
    let current_feature = app.state::<FeatureScopeRegistry>().get(window.label());
    if current_feature != registration.feature_id {
        return Err("插件功能页面已切换，provider 已失效".to_string());
    }
    Ok(())
}

fn current_registration(
    app: &AppHandle,
    window: &WebviewWindow,
    registration_id: u64,
    page_token: &str,
    page_url: &str,
) -> Result<LauncherProviderRegistration, String> {
    let registration = app
        .state::<LauncherProviderStore>()
        .registration_for_window(window.label())
        .ok_or_else(|| "provider 未注册或已注销".to_string())?;
    if registration.registration_id != registration_id
        || registration.page_token != page_token
        || registration.page_url != page_url
    {
        return Err("provider 页面身份已变化".to_string());
    }
    validate_provider_registration(app, window, &registration)?;
    Ok(registration)
}

fn dispatch_query(
    app: &AppHandle,
    registration: &LauncherProviderRegistration,
    query_id: &str,
    query: &str,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window(&registration.window_label) else {
        return Err("provider 窗口已关闭".to_string());
    };
    let detail = json!({
        "queryId": query_id,
        "query": query,
        "registrationId": registration.registration_id,
        "pageToken": registration.page_token,
        "pageUrl": registration.page_url,
    })
    .to_string();
    let script = format!(
        "window.dispatchEvent(new CustomEvent('kitova:launcher-query', {{ detail: {detail} }}))"
    );
    window.eval(&script).map_err(|error| error.to_string())
}

fn dispatch_cancel<R: Runtime>(app: &AppHandle<R>, cancellation: &LauncherCancellation) {
    let Some(window) = app.get_webview_window(&cancellation.window_label) else {
        return;
    };
    let detail = json!({
        "queryId": cancellation.query_id,
        "registrationId": cancellation.registration_id,
        "pageToken": cancellation.page_token,
        "pageUrl": cancellation.page_url,
    })
    .to_string();
    let script = format!(
        "window.dispatchEvent(new CustomEvent('kitova:launcher-cancel', {{ detail: {detail} }}))"
    );
    let _ = window.eval(&script);
}

fn dispatch_cancellations<R: Runtime>(app: &AppHandle<R>, cancellations: &[LauncherCancellation]) {
    for cancellation in cancellations {
        dispatch_cancel(app, cancellation);
    }
}

pub fn clear_window_provider<R: Runtime>(app: &AppHandle<R>, window_label: &str) {
    let cancellation = app
        .state::<LauncherProviderStore>()
        .clear_window(window_label);
    if let Some(cancellation) = cancellation {
        dispatch_cancel(app, &cancellation);
    }
}

pub fn clear_window_provider_lifecycle<R: Runtime>(app: &AppHandle<R>, window_label: &str) {
    clear_provider_pending(window_label);
    clear_window_provider(app, window_label);
}

pub(crate) fn cancel_pending_provider_window(window_label: &str) {
    clear_provider_pending(window_label);
}

/// 任何插件页面开始加载时都先失效旧 provider；如果加载目标仍是后台 provider
/// entry，则把该窗口标记为“等待注册”，供下一次查询做有界等待。
pub(crate) fn handle_page_load_started<R: Runtime>(
    app: &AppHandle<R>,
    window_label: &str,
    url: &tauri::Url,
) {
    clear_window_provider(app, window_label);
    let Some(id) = plugin_id_from_label(window_label).ok() else {
        clear_provider_pending(window_label);
        return;
    };
    let Some(meta) = app.state::<PluginRegistry>().get(&id) else {
        clear_provider_pending(window_label);
        return;
    };
    let disabled = !meta.system && crate::store::plugin_state::is_disabled(app, &id);
    if provider_window_action(&meta, disabled, true).is_ok()
        && provider_entry_matches_url(&meta, &id, url)
    {
        mark_provider_pending(window_label);
    } else {
        clear_provider_pending(window_label);
    }
}

/// 若 `plugin-{id}` 窗口不存在，用同一 label 创建隐藏 provider WebView。
///
/// 只能在后台线程调用。窗口存在时绝不新建第二个窗口：正常插件页面与后台
/// provider 页面共用同一个 WebView，后续 `open_plugin_window` 通过导航复用。
pub(crate) fn ensure_provider_window<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
) -> Result<(), String> {
    assert_off_launcher_thread(
        "创建后台 provider 窗口",
        LAUNCHER_MAIN_THREAD.get().copied(),
    );
    if !valid_plugin_id(id) {
        return Err(format!("非法插件 ID '{id}'"));
    }

    let _creation_guard = provider_window_creation_guard();
    let meta = app
        .state::<PluginRegistry>()
        .get(id)
        .ok_or_else(|| format!("未找到插件 '{id}'"))?;
    let disabled = !meta.system && crate::store::plugin_state::is_disabled(app, id);
    let label = format!("plugin-{id}");
    let window_exists = app.get_webview_window(&label).is_some();
    provider_window_action(&meta, disabled, window_exists)?;
    let provider = meta
        .launcher_provider
        .as_ref()
        .ok_or_else(|| format!("插件 '{id}' 未声明 launcherProvider"))?;
    let target = provider_entry_url(id, &provider.entry)?;

    // 复用唯一的 plugin-{id} WebView。可见窗口视为用户正常插件窗口；
    // 隐藏窗口若被导航到别处，则导航回 provider entry 而不是新建第二个窗口。
    if let Some(win) = app.get_webview_window(&label) {
        if win.is_visible().unwrap_or(true) {
            return Ok(());
        }
        app.state::<FeatureScopeRegistry>().clear(&label);
        let provider_url = win
            .url()
            .ok()
            .is_some_and(|url| provider_entry_matches_url(&meta, id, &url));
        if provider_url {
            return Ok(());
        }
        let target = crate::webview_navigation::navigation_url(&target)?;
        mark_provider_pending(&label);
        win.navigate(target).map_err(|error| error.to_string())?;
        return Ok(());
    }

    let data_dir = crate::webview_profile::plugin_profile_dir(app, id)?;
    app.state::<FeatureScopeRegistry>().clear(&label);

    let page_load_app = app.clone();
    let page_load_label = label.clone();
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target))
        .on_page_load(move |_, payload| {
            if matches!(payload.event(), PageLoadEvent::Started) {
                handle_page_load_started(&page_load_app, &page_load_label, payload.url());
            }
            if matches!(payload.event(), PageLoadEvent::Finished) {
                observe_page_load_finished(&page_load_label, payload.url());
            }
        });

    mark_provider_pending(&label);
    let win = match builder
        .title(format!("{} provider", meta.name))
        .inner_size(PROVIDER_WINDOW_WIDTH, PROVIDER_WINDOW_HEIGHT)
        .decorations(PROVIDER_WINDOW_OPTIONS.decorations)
        .resizable(PROVIDER_WINDOW_OPTIONS.resizable)
        .visible(PROVIDER_WINDOW_OPTIONS.visible)
        .skip_taskbar(PROVIDER_WINDOW_OPTIONS.skip_taskbar)
        .focused(PROVIDER_WINDOW_OPTIONS.focused)
        .data_directory(data_dir)
        .build()
    {
        Ok(win) => win,
        Err(error) => {
            clear_provider_pending(&label);
            return Err(error.to_string());
        }
    };

    let destroy_app = app.clone();
    let destroy_label = label.clone();
    let destroy_id = id.to_string();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            use tauri::Manager as _;
            clear_window_provider_lifecycle(&destroy_app, &destroy_label);
            destroy_app
                .state::<crate::native::NativeManager>()
                .kill_plugin(&destroy_id);
            let scope = destroy_app.state::<FeatureScopeRegistry>();
            scope.clear(&destroy_label);
            scope.clear_host_entry(&destroy_label);
        }
    });

    // 建窗期间用户可能刚好停用 / 撤权 / 卸载插件；建完后重新做一次门禁，
    // 避免一个已经不合法的隐藏 WebView 在清理命令之后才出现。
    let still_valid = app
        .state::<PluginRegistry>()
        .get(id)
        .map(|meta| {
            let disabled = !meta.system && crate::store::plugin_state::is_disabled(app, id);
            provider_window_action(&meta, disabled, true).is_ok()
        })
        .unwrap_or(false);
    if !still_valid {
        clear_window_provider_lifecycle(app, &label);
        let _ = win.close();
    }

    Ok(())
}

pub fn clear_plugin_provider<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) {
    clear_provider_pending(&format!("plugin-{plugin_id}"));
    let cancellations = app.state::<LauncherProviderStore>().clear_plugin(plugin_id);
    dispatch_cancellations(app, &cancellations);
}

#[tauri::command]
pub async fn launcher_register_provider(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
    page_token: String,
    page_url: String,
) -> Result<u64, String> {
    validate_page_identity(&page_token, &page_url)?;
    let ctx = PluginContext::from_window(&app, &window)?;
    ctx.require(Permission::LauncherProvide)?;
    let meta = ctx.meta()?;
    let window_url = window.url().map_err(|error| error.to_string())?.to_string();
    let feature_id = app.state::<FeatureScopeRegistry>().get(window.label());
    let registration = LauncherProviderRegistration {
        registration_id: 0,
        plugin_id: ctx.id,
        plugin_name: meta.name,
        provider_name: name,
        window_label: window.label().to_string(),
        page_url,
        window_url,
        feature_id,
        page_token,
    };
    let (registration_id, cancellation) = app
        .state::<LauncherProviderStore>()
        .register_provider_with_cancel(registration)?;
    cancel_pending_provider_window(window.label());
    if let Some(cancellation) = cancellation {
        dispatch_cancel(&app, &cancellation);
    }
    Ok(registration_id)
}

#[tauri::command]
pub async fn launcher_unregister_provider(
    app: AppHandle,
    window: WebviewWindow,
    registration_id: u64,
    page_token: String,
) -> Result<(), String> {
    let ctx = PluginContext::from_window(&app, &window)?;
    ctx.require(Permission::LauncherProvide)?;
    let cancellation = app.state::<LauncherProviderStore>().unregister_provider(
        window.label(),
        registration_id,
        &page_token,
    );
    if let Some(cancellation) = cancellation {
        dispatch_cancel(&app, &cancellation);
    }
    Ok(())
}

#[tauri::command]
pub async fn launcher_page_ready(
    app: AppHandle,
    window: WebviewWindow,
    page_token: String,
    page_url: String,
) -> Result<(), String> {
    validate_page_identity(&page_token, &page_url)?;
    // page-ready 只清自己的旧页面；不需要 provider 权限，否则撤权后的 iframe
    // 导航会留下无法清理的旧注册。
    let _ = PluginContext::from_window(&app, &window)?;
    let cancellation =
        app.state::<LauncherProviderStore>()
            .page_ready(window.label(), &page_token, &page_url);
    if let Some(cancellation) = cancellation {
        dispatch_cancel(&app, &cancellation);
    }
    Ok(())
}

#[tauri::command]
pub async fn launcher_query_response(
    app: AppHandle,
    window: WebviewWindow,
    query_id: String,
    registration_id: u64,
    page_token: String,
    page_url: String,
    items: Vec<LauncherResultInput>,
) -> Result<(), String> {
    let _registration =
        current_registration(&app, &window, registration_id, &page_token, &page_url)?;
    app.state::<LauncherProviderStore>().complete_provider(
        &query_id,
        registration_id,
        &page_token,
        &page_url,
        items,
    )
}

#[tauri::command]
pub async fn launcher_query_error(
    app: AppHandle,
    window: WebviewWindow,
    query_id: String,
    registration_id: u64,
    page_token: String,
    page_url: String,
    message: String,
) -> Result<(), String> {
    let _registration =
        current_registration(&app, &window, registration_id, &page_token, &page_url)?;
    app.state::<LauncherProviderStore>().fail_provider(
        &query_id,
        registration_id,
        &page_token,
        &page_url,
        message,
    )
}

fn launcher_query_blocking(
    app: AppHandle,
    window: WebviewWindow,
    query: String,
) -> Result<LauncherQueryResponse, String> {
    require_quick(&window)?;
    validate_query(&query)?;
    if query.trim().is_empty() {
        let cancellations = app.state::<LauncherProviderStore>().clear_active_query();
        dispatch_cancellations(&app, &cancellations);
        return Ok(LauncherQueryResponse::default());
    }

    // 启动线程可能尚未完成，或 provider 窗口刚被关闭。查询路径必须再 ensure
    // 一次；若本次确实新建了隐藏窗口，等待其注册最多 1.5s 后继续原查询。
    ensure_eligible_provider_windows(&app);
    wait_for_pending_provider_registrations(&app, PROVIDER_REGISTRATION_TIMEOUT);

    let store = app.state::<LauncherProviderStore>();
    let mut providers = Vec::new();
    for registration in store.provider_snapshot() {
        let Some(provider_window) = app.get_webview_window(&registration.window_label) else {
            clear_window_provider(&app, &registration.window_label);
            continue;
        };
        match validate_provider_registration(&app, &provider_window, &registration) {
            Ok(()) => providers.push(registration),
            Err(_) => clear_window_provider(&app, &registration.window_label),
        }
    }

    let (query_id, cancellations) = store.begin_query(query.clone(), providers.clone());
    dispatch_cancellations(&app, &cancellations);
    for registration in providers {
        if let Err(error) = dispatch_query(&app, &registration, &query_id, &query) {
            let _ = store.fail_provider(
                &query_id,
                registration.registration_id,
                &registration.page_token,
                &registration.page_url,
                error,
            );
        }
    }

    match store.wait_for_query(&query_id, QUERY_TIMEOUT) {
        crate::capability::launcher::LauncherWaitOutcome::Done(response)
        | crate::capability::launcher::LauncherWaitOutcome::Timeout(response) => Ok(response),
        crate::capability::launcher::LauncherWaitOutcome::Superseded(_)
        | crate::capability::launcher::LauncherWaitOutcome::Cleared => {
            Ok(LauncherQueryResponse::default())
        }
    }
}

#[tauri::command]
pub async fn launcher_query(
    app: AppHandle,
    window: WebviewWindow,
    query: String,
) -> Result<LauncherQueryResponse, String> {
    tauri::async_runtime::spawn_blocking(move || launcher_query_blocking(app, window, query))
        .await
        .map_err(|error| format!("任务调度失败: {error}"))?
}

#[tauri::command]
pub async fn launcher_clear(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require_quick(&window)?;
    let cancellations = app.state::<LauncherProviderStore>().clear_active_query();
    dispatch_cancellations(&app, &cancellations);
    Ok(())
}

fn launcher_activate_result_blocking(
    app: AppHandle,
    window: WebviewWindow,
    key: String,
) -> Result<(), String> {
    require_quick(&window)?;
    if key.is_empty() {
        return Err("缺少结果 key".to_string());
    }

    let store = app.state::<LauncherProviderStore>();
    let target = store
        .activation_target(&key)
        .ok_or_else(|| "结果已过期或已被新查询替换".to_string())?;
    if !store.is_current_query(&target.query_id) {
        return Err("结果已过期或已被新查询替换".to_string());
    }

    let provider_window = app
        .get_webview_window(&target.window_label)
        .ok_or_else(|| "发布结果的插件窗口已关闭".to_string())?;
    let registration = current_registration(
        &app,
        &provider_window,
        target.registration_id,
        &target.page_token,
        &target.page_url,
    )?;
    if registration.registration_id != target.registration_id
        || registration.page_token != target.page_token
        || registration.page_url != target.page_url
        || store.activation_target(&key).as_ref() != Some(&target)
        || !store.is_current_query(&target.query_id)
    {
        return Err("结果已过期或已被新查询替换".to_string());
    }

    let detail = json!({
        "id": target.item_id,
        "queryId": target.query_id,
        "registrationId": target.registration_id,
        "pageToken": target.page_token,
        "pageUrl": target.page_url,
    })
    .to_string();
    let script = format!(
        "window.dispatchEvent(new CustomEvent('kitova:launcher-activate', {{ detail: {detail} }}))"
    );
    // 只定向 eval 到原插件窗口；不 show/focus/unminimize，不执行路径。
    provider_window
        .eval(&script)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn launcher_activate_result(
    app: AppHandle,
    window: WebviewWindow,
    key: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        launcher_activate_result_blocking(app, window, key)
    })
    .await
    .map_err(|error| format!("任务调度失败: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::plugin::{LauncherProviderConfig, PLUGIN_API_VERSION};
    use std::path::PathBuf;

    fn provider_meta(
        permissions: &[&str],
        granted: &[&str],
        provider_entry: Option<&str>,
    ) -> PluginMeta {
        PluginMeta {
            id: "search".to_string(),
            name: "Search".to_string(),
            version: "0.1.0".to_string(),
            description: String::new(),
            api_version: PLUGIN_API_VERSION,
            min_host_version: None,
            entry: "index.html".to_string(),
            launcher_provider: provider_entry.map(|entry| LauncherProviderConfig {
                entry: entry.to_string(),
            }),
            dynamic_features: None,
            hotkey: None,
            dir: PathBuf::new(),
            permissions: permissions.iter().map(|value| value.to_string()).collect(),
            granted: granted.iter().map(|value| value.to_string()).collect(),
            native: None,
            window: None,
            features: Vec::new(),
            dev: false,
            system: false,
            disabled_features: Vec::new(),
            load_error: None,
        }
    }

    #[test]
    fn launcher_commands_are_named_for_provider_semantics() {
        assert_eq!(QUICK_LABEL, "quick");
        assert!(QUERY_TIMEOUT.as_millis() == 1500);
        assert_eq!(PROVIDER_REGISTRATION_TIMEOUT.as_millis(), 1500);
        assert_eq!(
            PROVIDER_WINDOW_OPTIONS,
            ProviderWindowOptions {
                visible: false,
                skip_taskbar: true,
                decorations: false,
                resizable: false,
                focused: false,
            }
        );
        assert!(validate_query(&"x".repeat(MAX_QUERY_BYTES)).is_ok());
        assert!(validate_query(&"x".repeat(MAX_QUERY_BYTES + 1)).is_err());
    }

    #[test]
    fn provider_window_action_requires_permission_authorization_and_enabled_state() {
        let eligible = provider_meta(
            &["storage", "launcher:provide"],
            &["storage", "launcher:provide"],
            Some("provider.html"),
        );
        assert_eq!(
            provider_window_action(&eligible, false, false),
            Ok(ProviderWindowAction::Create)
        );
        assert_eq!(
            provider_window_action(&eligible, false, true),
            Ok(ProviderWindowAction::Reuse)
        );
        assert!(provider_window_action(&eligible, true, false).is_err());

        let missing_permission = provider_meta(
            &["storage"],
            &["storage", "launcher:provide"],
            Some("provider.html"),
        );
        assert!(provider_window_action(&missing_permission, false, false).is_err());

        let unauthorized = provider_meta(
            &["storage", "launcher:provide"],
            &["storage"],
            Some("provider.html"),
        );
        assert!(provider_window_action(&unauthorized, false, false).is_err());

        let draft = PluginMeta {
            load_error: Some("broken".to_string()),
            ..eligible
        };
        assert!(provider_window_action(&draft, false, false).is_err());
    }

    #[test]
    fn page_load_target_matches_final_origin_path_and_query() {
        let target = tauri::Url::parse(
            "http://plugin.localhost/search/index.html?kt_theme=dark&kt_action=open",
        )
        .unwrap();
        let expected = PageLoadTarget::from_url(&target);

        assert!(expected.matches(&target));
        assert!(expected.matches(
            &tauri::Url::parse(
                "http://plugin.localhost/search/index.html?kt_theme=dark&kt_action=open#result"
            )
            .unwrap()
        ));
        assert!(!expected.matches(
            &tauri::Url::parse(
                "http://plugin.localhost/search/provider.html?kt_theme=dark&kt_action=open"
            )
            .unwrap()
        ));
        assert!(!expected.matches(
            &tauri::Url::parse("http://plugin.localhost/search/index.html?kt_theme=light").unwrap()
        ));
    }

    #[test]
    fn page_load_target_matches_windows_plugin_origin_mapping() {
        let target =
            tauri::Url::parse("plugin://localhost/hello/action.html?kt_action=demo&kt_request=1")
                .unwrap();
        let expected = PageLoadTarget::from_url(&target);

        assert!(expected.matches(
            &tauri::Url::parse(
                "http://plugin.localhost/hello/action.html?kt_action=demo&kt_request=1"
            )
            .unwrap()
        ));
        assert!(!expected.matches(
            &tauri::Url::parse(
                "http://plugin.localhost/hello/action.html?kt_action=demo&kt_request=2"
            )
            .unwrap()
        ));
    }

    #[test]
    fn provider_entry_url_matches_only_the_configured_hidden_entry() {
        let meta = provider_meta(
            &["launcher:provide"],
            &["launcher:provide"],
            Some("provider pages/search.html"),
        );
        let provider_url = provider_entry_url("search", "provider pages/search.html").unwrap();
        assert_eq!(provider_url.path(), "/search/provider%20pages/search.html");
        assert_eq!(provider_url.query(), None);
        assert!(provider_entry_matches_url(&meta, "search", &provider_url));

        let final_url = crate::webview_navigation::navigation_url(&provider_url).unwrap();
        assert!(provider_entry_matches_url(&meta, "search", &final_url));

        let normal = tauri::Url::parse("plugin://localhost/search/index.html").unwrap();
        assert!(!provider_entry_matches_url(&meta, "search", &normal));
    }

    #[test]
    #[should_panic(expected = "不能在主线程上调用")]
    fn provider_window_creation_is_rejected_on_main_thread() {
        assert_off_launcher_thread("创建后台 provider 窗口", Some(std::thread::current().id()));
    }
}
