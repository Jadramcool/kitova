//! 全局热键服务：主窗显隐、输入面板、插件热键、功能快捷键。
//!
//! 热键在 `config.json`（设置页可视化配置）定义；`register_all` 幂等，可重复调用。
//!
//! # 为什么是「差异注册」而不是每次全销重来
//!
//! 全量的做法是 `unregister_all()` 再挨个注册。这有两个问题：
//!
//! 1. **中间有时间窗**，期间所有热键都不生效。热重载（插件目录一变就重扫）
//!    会频繁走到这里，用户正在用的热键被反复摘掉又挂上。
//! 2. 更要紧的是**局部失败会扩散**：某个热键此刻被别的程序临时占用，
//!    全量重注册会让它失败 —— 而它本来也没变，不该被碰。
//!
//! 所以改成：拿「上次注册成功的集合」与本次目标比对，只动**新增 / 变化 / 消失**的。
//! 比对本身是纯函数（[`diff_registrations`]），有单测。

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Listener, Manager, Runtime, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use super::Service;
use crate::core::plugin::{is_authorized, PluginMeta};
use crate::plugin_window::open_plugin_window;
use crate::registry::PluginRegistry;
use crate::store::config::{load_config, upsert_feature_hotkey};
use crate::store::plugin_state::PluginState;
use crate::store::toolbox::ToolboxPrefs;
use crate::toolbox::FeatureRef;

const QUICK_LABEL: &str = "quick";

/// 首次唤起时只允许一个线程创建快捷面板，避免连续热键触发重复建窗。
static QUICK_CREATING: AtomicBool = AtomicBool::new(false);

struct QuickCreationGuard;

impl Drop for QuickCreationGuard {
    fn drop(&mut self) {
        QUICK_CREATING.store(false, Ordering::Release);
    }
}

/// 单个热键的注册结果（返回给设置页展示）
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub name: String,
    pub hotkey: String,
    pub ok: bool,
    pub reason: String,
}

/// 按需创建快速启动面板；创建后由宿主复用，不再随启动预创建。
fn ensure_quick_window<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, String> {
    if let Some(window) = app.get_webview_window(QUICK_LABEL) {
        return Ok(window);
    }
    let window = tauri::WebviewWindowBuilder::new(
        app,
        QUICK_LABEL,
        tauri::WebviewUrl::App("index.html#/quick".into()),
    )
    .title("Kitova 快速启动")
    .inner_size(720.0, 520.0)
    .center()
    .resizable(false)
    .decorations(false)
    // 透明窗口：面板自带圆角，四角透出桌面才不会露一块底色。
    // 保留系统投影，让无边框面板与桌面背景之间有清晰的层级。
    .transparent(true)
    .shadow(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()
    .map_err(|e| e.to_string())?;
    let panel = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = panel.hide();
        }
    });
    Ok(window)
}

fn show_quick_window<R: Runtime>(window: &WebviewWindow<R>) {
    // 面板会被隐藏后复用；每次唤起都重新居中，避免它停留在
    // 上一次所在显示器或非居中的位置。
    let _ = window.center();
    let _ = window.show();
    let _ = window.set_focus();
}

/// 切换快速启动面板显示/隐藏；首次唤起时才创建 WebView。
pub fn toggle_quick<R: Runtime>(app: &AppHandle<R>) {
    if QUICK_CREATING.load(Ordering::Acquire) {
        return;
    }
    if let Some(window) = app.get_webview_window(QUICK_LABEL) {
        match window.is_visible() {
            Ok(true) => {
                let _ = window.hide();
            }
            _ => {
                crate::launcher_provider::warm_providers_async(app.clone());
                show_quick_window(&window);
            }
        }
        return;
    }

    if QUICK_CREATING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    // 热键回调运行在主线程，窗口创建必须挪到独立线程，否则会与事件循环互相等待。
    crate::launcher_provider::warm_providers_async(app.clone());
    let app2 = app.clone();
    std::thread::spawn(move || {
        let _guard = QuickCreationGuard;
        match ensure_quick_window(&app2) {
            Ok(window) => show_quick_window(&window),
            Err(e) => eprintln!("[Kitova] 创建快速启动面板失败: {e}"),
        }
    });
}

/// 切换主窗口显示/隐藏
fn toggle_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false) {
            let _ = window.close();
            return;
        }
    }
    crate::main_window::request_show(app);
}

// ---------------- 热键身份 ----------------
//
// 差异注册以 id 为身份。早期版本拿「插件显示名」当身份，有两个坑：
//
// 1. **同名插件互相冒充**：两个插件都叫「Hello」时，第二个在 diff 里被
//    判成 unchanged → 它的热键**从来没注册**，状态却显示成功。
// 2. **注销按组合键字符串匹配**（plan.unregister 存的是 "ctrl+alt+x"）：
//    A 消失时会把恰好同键的 B 一起解绑，而 registered 仍认为 B 在位 →
//    B 的热键永久失效，直到下次配置变化才可能恢复。
//
// 内置项用 host: 前缀，插件用 plugin: 前缀。插件 ID 只允许 [a-z0-9_-]，
// 不含冒号，所以两者不可能撞（valid_plugin_id 保证）。

/// 主窗口显隐的身份
const HOTKEY_ID_MAIN: &str = "host:main-toggle";
/// 输入面板的身份
const HOTKEY_ID_QUICK: &str = "host:quick-toggle";

fn plugin_hotkey_id(plugin_id: &str) -> String {
    format!("plugin:{plugin_id}")
}

fn plugin_hotkey_label(plugin_name: &str) -> String {
    format!("插件 {plugin_name}")
}

/// 功能快捷键的身份：`feature:plugin:<插件>:<功能>`
///
/// 外面再套一层前缀，是为了与插件自己声明的 `hotkey`（`plugin:<插件>`）分开 ——
/// 同一个插件既可能声明 `hotkey`，也可能有若干个功能各配一个键，
/// 差异注册按 ID 比对时两者不能算同一条。
fn feature_hotkey_id(key: &str) -> String {
    format!("feature:{key}")
}

/// 从 `plugin:<插件>:<功能>` 拆回 (插件 ID, 功能 ID)。
///
/// 按**第一个**冒号切：插件 ID 只允许 `[a-z0-9_-]`、不含冒号，第一段必然
/// 是插件 ID；功能 ID 则可能带冒号（清单清洗不限制它），整段留给它。
fn parse_feature_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("plugin:")?;
    let (plugin_id, feature_id) = rest.split_once(':')?;
    if plugin_id.is_empty() || feature_id.is_empty() {
        return None;
    }
    Some((plugin_id, feature_id))
}

/// 一次注册 / 冲突检查共享的插件磁盘快照。
///
/// 热键目标里每个功能都会问「是否存在 / 是否授权 / 是否启用 / 显示名」。
/// 如果在每个问题里重新 `list_valid()`、读 plugin-state 和 toolbox，就会在
/// 同一次注册里重复克隆整份注册表并反复读盘。这里一次抓齐，后面对内存查。
struct HotkeySnapshot {
    plugins: Vec<PluginMeta>,
    plugin_state: PluginState,
    toolbox: ToolboxPrefs,
}

impl HotkeySnapshot {
    fn load<R: Runtime>(app: &AppHandle<R>) -> Self {
        Self {
            plugins: app.state::<PluginRegistry>().list_valid(),
            plugin_state: crate::store::plugin_state::load(app),
            toolbox: crate::store::toolbox::load(app),
        }
    }

    fn meta(&self, plugin_id: &str) -> Option<&PluginMeta> {
        self.plugins.iter().find(|meta| meta.id == plugin_id)
    }

    /// 该功能现在是否存在（插件被卸载 / 功能被删掉后，配置里那条就是孤儿）。
    fn feature_exists(&self, plugin_id: &str, feature_id: &str) -> bool {
        if self
            .meta(plugin_id)
            .is_some_and(|meta| meta.features.iter().any(|f| f.id == feature_id))
        {
            return true;
        }
        // 系统插件卸载不了，但注册表可能还没加载（首启、插件目录被清空）
        plugin_id == crate::system_plugin::SYSTEM_PLUGIN_ID
            && crate::system_plugin::embedded_features()
                .iter()
                .any(|f| f.id == feature_id)
    }

    /// 功能所属插件是否已授权；系统插件始终视为可用。
    fn feature_authorized(&self, plugin_id: &str) -> bool {
        if self.plugin_state.is_disabled(plugin_id) {
            return false;
        }
        self.meta(plugin_id)
            .map(is_authorized)
            .unwrap_or(plugin_id == crate::system_plugin::SYSTEM_PLUGIN_ID)
    }

    /// 功能当前是否仍在工具箱里；被关掉的功能不应继续占用全局热键。
    fn feature_enabled(&self, plugin_id: &str, feature_id: &str) -> bool {
        if self.toolbox.is_disabled(plugin_id, feature_id) {
            return false;
        }
        if let Some(meta) = self.meta(plugin_id) {
            return !meta.disabled_features.iter().any(|id| id == feature_id);
        }
        plugin_id == crate::system_plugin::SYSTEM_PLUGIN_ID
    }

    /// 功能的展示名（状态表那一列）。查不到就回落成 `<插件>/<功能>`：
    /// 一个显示不出来名字的功能，不该连带把它的热键也判成无效。
    fn feature_label(&self, plugin_id: &str, feature_id: &str) -> String {
        if let Some(meta) = self.meta(plugin_id) {
            if let Some(f) = meta.features.iter().find(|f| f.id == feature_id) {
                return format!("{} · {}", meta.name, f.name);
            }
        }
        if plugin_id == crate::system_plugin::SYSTEM_PLUGIN_ID {
            if let Some(f) = crate::system_plugin::embedded_features()
                .into_iter()
                .find(|f| f.id == feature_id)
            {
                return format!("系统工具 · {}", f.name);
            }
        }
        format!("{plugin_id}/{feature_id}")
    }
}

/// 设置页只需要验证一个功能身份；保持独立入口，内部仍只抓一次快照。
fn feature_exists<R: Runtime>(app: &AppHandle<R>, plugin_id: &str, feature_id: &str) -> bool {
    HotkeySnapshot::load(app).feature_exists(plugin_id, feature_id)
}

/// 这个组合键现在被谁占着（`None` = 空着，可以用）。
///
/// `ignore_id` 是调用方自己那一条：把某功能重设成它原来的键不算冲突。
fn occupant_of<R: Runtime>(app: &AppHandle<R>, ignore_id: &str, hotkey: &str) -> Option<String> {
    let cfg = load_config(app);
    let snapshot = HotkeySnapshot::load(app);
    let wanted = hotkey.trim().to_lowercase();
    let mut candidates: Vec<(String, String, String)> = vec![
        (
            HOTKEY_ID_MAIN.to_string(),
            "主窗口显隐".to_string(),
            cfg.main_toggle_hotkey.clone(),
        ),
        (
            HOTKEY_ID_QUICK.to_string(),
            "输入面板".to_string(),
            cfg.quick_toggle_hotkey.clone(),
        ),
    ];
    for (key, hk) in &cfg.feature_hotkeys {
        let label = match parse_feature_key(key) {
            Some((pid, fid)) => snapshot.feature_label(pid, fid),
            None => key.clone(),
        };
        candidates.push((feature_hotkey_id(key), label, hk.clone()));
    }
    for meta in &snapshot.plugins {
        let Some(hk) = meta.hotkey.clone() else {
            continue;
        };
        if !meta.permissions.iter().any(|p| p == "hotkey") || !is_authorized(meta) {
            continue;
        }
        if snapshot.plugin_state.is_disabled(&meta.id) {
            continue;
        }
        candidates.push((
            plugin_hotkey_id(&meta.id),
            plugin_hotkey_label(&meta.name),
            hk,
        ));
    }
    candidates
        .into_iter()
        .find(|(id, _, hk)| id != ignore_id && hk.trim().to_lowercase() == wanted)
        .map(|(_, label, _)| label)
}

/// 一条**希望处于注册状态**的热键（差异注册的输入）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyEntry {
    /// 稳定身份（内置项 host:xxx / 插件 plugin:<插件 ID>）—— 差异比对的键
    pub id: String,
    /// 展示名（状态列表里给人看的那一列），不参与比对
    pub label: String,
    pub hotkey: String,
}

impl HotkeyEntry {
    pub fn new(id: impl Into<String>, label: impl Into<String>, hotkey: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            hotkey: hotkey.into(),
        }
    }
}

/// 一次注册要做的事
#[derive(Debug, Default, PartialEq, Eq)]
pub struct HotkeyPlan {
    /// 要注销的**旧条目**（身份消失，或它的组合键变了 → 旧的要摘掉）
    ///
    /// 带的是条目而不只是组合键：注销必须精确到「这一条原来占的那个键」。
    /// 早期存的是字符串，于是会误伤恰好同键的另一条（见上方身份说明）。
    pub unregister: Vec<HotkeyEntry>,
    /// 要注册的条目（新增，或组合键变了）
    pub register: Vec<HotkeyEntry>,
    /// 身份与组合键都没变的 —— **保持现状，一个都不碰**
    pub unchanged: Vec<String>,
}

/// 比对「上次注册成功的」与「这次想要的」，算出该注销什么、该注册什么。
///
/// 以 **id** 为身份（不是名字、更不是组合键）：id 是稳定标识，
/// 展示名与组合键都是它的可变属性。所以：
/// - id 没了 → 注销它上次那个键
/// - id 新来 → 注册
/// - id 还在但组合键换了 → 注销旧的、注册新的
/// - id 与组合键都一样 → 不动
///
/// 只有**注册成功过**的条目才该进 `previous` —— 失败项没占住热键，
/// 下次得重新尝试，而不是被当成"已经在位"跳过。
pub fn diff_registrations(previous: &[HotkeyEntry], desired: &[HotkeyEntry]) -> HotkeyPlan {
    let mut plan = HotkeyPlan::default();

    for prev in previous {
        match desired.iter().find(|d| d.id == prev.id) {
            // 还在，但组合键变了 → 旧的摘掉
            Some(d) if d.hotkey != prev.hotkey => plan.unregister.push(prev.clone()),
            // 还在且没变 → 不碰
            Some(_) => plan.unchanged.push(prev.id.clone()),
            // 没了 → 摘掉
            None => plan.unregister.push(prev.clone()),
        }
    }

    for d in desired {
        let same = previous
            .iter()
            .any(|p| p.id == d.id && p.hotkey == d.hotkey);
        if !same {
            plan.register.push(d.clone());
        }
    }

    plan
}

/// 注册单个热键（失败只记录状态，不中断其他热键）；返回是否成功。
///
/// `unchanged` 为真时**什么都不做**，直接报 ok —— 它上次就注册好了，
/// 现在把它摘掉再挂上不但没有意义，还会在中间留一段失效窗口。
fn register_one<R: Runtime, F>(
    app: &AppHandle<R>,
    statuses: &mut Vec<HotkeyStatus>,
    name: &str,
    hotkey: &str,
    unchanged: bool,
    handler: F,
) -> bool
where
    F: Fn(&AppHandle<R>, &Shortcut, ShortcutEvent) + Send + Sync + 'static,
{
    if unchanged {
        statuses.push(HotkeyStatus {
            name: name.into(),
            hotkey: hotkey.into(),
            ok: true,
            reason: String::new(),
        });
        return true;
    }

    let status = match hotkey.to_lowercase().parse::<Shortcut>() {
        Ok(sc) => match app.global_shortcut().on_shortcut(sc, handler) {
            Ok(_) => HotkeyStatus {
                name: name.into(),
                hotkey: hotkey.into(),
                ok: true,
                reason: String::new(),
            },
            Err(e) => HotkeyStatus {
                name: name.into(),
                hotkey: hotkey.into(),
                ok: false,
                reason: format!("可能被其他程序占用: {e}"),
            },
        },
        Err(e) => HotkeyStatus {
            name: name.into(),
            hotkey: hotkey.into(),
            ok: false,
            reason: format!("格式无效: {e:?}"),
        },
    };
    if !status.ok {
        eprintln!(
            "[Kitova] 热键注册失败 '{name}' ({}): {}",
            hotkey, status.reason
        );
    }
    let ok = status.ok;
    statuses.push(status);
    ok
}

/// 上次**注册成功**的热键（差异注册的基准）。
///
/// 只记成功的：失败项没占住热键，下次该重试而不是被当成"已经在位"跳过。
/// 用 `Mutex<Vec<_>>` 而不是 `HashSet`：条目数量是个位数，顺序可读性更重要。
fn registered() -> &'static Mutex<Vec<HotkeyEntry>> {
    static REGISTERED: OnceLock<Mutex<Vec<HotkeyEntry>>> = OnceLock::new();
    REGISTERED.get_or_init(|| Mutex::new(Vec::new()))
}

fn registered_snapshot() -> Vec<HotkeyEntry> {
    registered()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// `register_all` 的 OS 注册事务锁。
///
/// watcher、授权、工具箱变更、设置页保存都可能并发触发注册；若两个线程交错
/// 执行 unregister / on_shortcut / `registered = succeeded`，最终保存的集合会
/// 与真正占用的系统热键不一致。锁必须覆盖整个差异计划执行过程。
static REGISTER_ALL_LOCK: Mutex<()> = Mutex::new(());

/// 注册全部热键（**差异注册**：只动新增 / 变化 / 消失的），返回每项注册状态。
///
/// 幂等，可重复调用 —— 热重载、设置页保存、插件授权/撤销都会走到这里。
pub fn register_all<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<HotkeyStatus>, String> {
    let _registration_guard = REGISTER_ALL_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let snapshot = HotkeySnapshot::load(app);
    let cfg = load_config(app);
    let gs = app.global_shortcut();
    let mut statuses: Vec<HotkeyStatus> = Vec::new();

    // ---------- 收集目标 ----------
    // 只有「该注册的」才进 desired；未授权的插件热键只出状态、不注册。
    let main_entry = HotkeyEntry::new(HOTKEY_ID_MAIN, "主窗口显隐", &cfg.main_toggle_hotkey);
    let quick_entry = HotkeyEntry::new(HOTKEY_ID_QUICK, "输入面板", &cfg.quick_toggle_hotkey);
    let mut desired: Vec<HotkeyEntry> = vec![main_entry.clone(), quick_entry.clone()];

    // (插件 ID, 热键条目)：身份来自插件 ID，展示名只进状态列表
    let mut plugin_hotkeys: Vec<(String, HotkeyEntry)> = Vec::new();

    for meta in &snapshot.plugins {
        let Some(hk) = meta.hotkey.clone() else {
            continue;
        };
        if !meta.permissions.iter().any(|p| p == "hotkey") {
            continue;
        }
        let entry = HotkeyEntry::new(
            plugin_hotkey_id(&meta.id),
            plugin_hotkey_label(&meta.name),
            hk,
        );
        if snapshot.plugin_state.is_disabled(&meta.id) {
            statuses.push(HotkeyStatus {
                name: entry.label,
                hotkey: entry.hotkey,
                ok: false,
                reason: "插件已停用".into(),
            });
            continue;
        }
        if !is_authorized(meta) {
            statuses.push(HotkeyStatus {
                name: entry.label,
                hotkey: entry.hotkey,
                ok: false,
                reason: "插件未授权".into(),
            });
            continue;
        }
        desired.push(entry.clone());
        plugin_hotkeys.push((meta.id.clone(), entry));
    }

    // (功能身份, 热键条目)：回调按**整份 FeatureRef** 分派，
    // 与工具箱的「执行」按钮走同一条 `toolbox::run::run`
    let mut feature_hotkeys: Vec<(FeatureRef, HotkeyEntry)> = Vec::new();
    for (key, hk) in &cfg.feature_hotkeys {
        let Some((plugin_id, feature_id)) = parse_feature_key(key) else {
            continue; // 不是本宿主写的键（手改配置）：忽略，不让它拖垮整次注册
        };
        if !snapshot.feature_exists(plugin_id, feature_id) {
            continue; // 孤儿键：插件或功能已经没了
        }
        if !snapshot.feature_authorized(plugin_id) {
            continue; // 插件未授权：不注册功能快捷键
        }
        if !snapshot.feature_enabled(plugin_id, feature_id) {
            continue; // 已移出工具箱：不再占用系统快捷键
        }
        let entry = HotkeyEntry::new(
            feature_hotkey_id(key),
            snapshot.feature_label(plugin_id, feature_id),
            hk,
        );
        desired.push(entry.clone());
        feature_hotkeys.push((FeatureRef::new(plugin_id, feature_id), entry));
    }

    // ---------- 与上次比对 ----------
    let plan = diff_registrations(&registered_snapshot(), &desired);

    // 先摘掉该摘的：按**条目**注销，只动这一条原来占的那个键
    for gone in &plan.unregister {
        if let Ok(sc) = gone.hotkey.to_lowercase().parse::<Shortcut>() {
            let _ = gs.unregister(sc);
        }
    }

    let is_unchanged = |id: &str| plan.unchanged.iter().any(|n| n == id);
    // 本次结束时**应当处于注册状态**的集合 = 未变的 + 本次成功的
    let mut succeeded: Vec<HotkeyEntry> = Vec::new();

    // ---------- 主窗口显隐 ----------
    let keep = is_unchanged(&main_entry.id);
    let ok = register_one(
        app,
        &mut statuses,
        &main_entry.label,
        &main_entry.hotkey,
        keep,
        |app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                toggle_main(app);
            }
        },
    );
    if keep || ok {
        succeeded.push(main_entry);
    }

    // ---------- 输入面板 ----------
    let keep = is_unchanged(&quick_entry.id);
    let ok = register_one(
        app,
        &mut statuses,
        &quick_entry.label,
        &quick_entry.hotkey,
        keep,
        |app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                toggle_quick(app);
            }
        },
    );
    if keep || ok {
        succeeded.push(quick_entry);
    }

    // ---------- 功能快捷键 ----------
    for (source, entry) in &feature_hotkeys {
        if is_unchanged(&entry.id) {
            statuses.push(HotkeyStatus {
                name: entry.label.clone(),
                hotkey: entry.hotkey.clone(),
                ok: true,
                reason: String::new(),
            });
            succeeded.push(entry.clone());
            continue;
        }

        let parsed = entry.hotkey.to_lowercase().parse::<Shortcut>();
        let format_ok = parsed.is_ok();
        let ok = match parsed {
            Ok(sc) => {
                let source = source.clone();
                gs.on_shortcut(sc, move |app, _s, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    // 回调运行在主线程：执行功能会建窗口、动 Win32 句柄，
                    // 必须挪到独立线程，否则与事件循环互相等待造成死锁
                    let app2 = app.clone();
                    let source = source.clone();
                    std::thread::spawn(move || {
                        let label = source.as_key();
                        // 与工具箱「执行」按钮同一条路径：动作 / 模块 / 宿主补的
                        // 打开插件动作都在 `run` 里各自分派，热键不必重复一套规则
                        match crate::toolbox::run::run(&app2, &source) {
                            Ok(msg) => {
                                // 仅隐藏 / 唤回窗口会改动「已隐藏的窗口」列表，避免每次热键都触发全量刷新风暴
                                let changes_hidden = source.plugin_id
                                    == crate::system_plugin::SYSTEM_PLUGIN_ID
                                    && matches!(
                                        source.feature_id.as_str(),
                                        "hide-window" | "restore-window"
                                    );
                                if changes_hidden {
                                    let disabled =
                                        crate::store::toolbox::load(&app2).total_disabled();
                                    crate::bus::toolbox_changed(&app2, disabled);
                                }
                                eprintln!("[Kitova] 功能热键 {label}: {msg}");
                            }
                            Err(e) => eprintln!("[Kitova] 功能热键 {label} 执行失败: {e}"),
                        }
                    });
                })
                .is_ok()
            }
            Err(_) => false,
        };

        statuses.push(HotkeyStatus {
            name: entry.label.clone(),
            hotkey: entry.hotkey.clone(),
            ok,
            reason: if ok {
                String::new()
            } else if format_ok {
                "可能被其他程序占用".into()
            } else {
                "格式无效".into()
            },
        });
        if ok {
            succeeded.push(entry.clone());
        }
    }

    // ---------- 插件热键 ----------
    for (pid, entry) in &plugin_hotkeys {
        if is_unchanged(&entry.id) {
            statuses.push(HotkeyStatus {
                name: entry.label.clone(),
                hotkey: entry.hotkey.clone(),
                ok: true,
                reason: String::new(),
            });
            succeeded.push(entry.clone());
            continue;
        }

        let parsed = entry.hotkey.to_lowercase().parse::<Shortcut>();
        let format_ok = parsed.is_ok();
        let ok = match parsed {
            Ok(sc) => {
                let pid = pid.clone();
                gs.on_shortcut(sc, move |app, _s, event| {
                    if event.state == ShortcutState::Pressed {
                        let label = format!("plugin-{pid}");
                        if let Some(w) = app.get_webview_window(&label) {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        } else {
                            // 热键回调运行在主线程，窗口创建必须挪到独立线程，
                            // 否则与事件循环互相等待造成死锁
                            let app2 = app.clone();
                            let pid2 = pid.clone();
                            std::thread::spawn(move || {
                                if let Err(e) = open_plugin_window(&app2, &pid2) {
                                    eprintln!("[Kitova] 热键打开插件失败: {e}");
                                }
                            });
                        }
                    }
                })
                .is_ok()
            }
            Err(_) => false,
        };

        statuses.push(HotkeyStatus {
            name: entry.label.clone(),
            hotkey: entry.hotkey.clone(),
            ok,
            reason: if ok {
                String::new()
            } else if format_ok {
                "可能被其他程序占用".into()
            } else {
                "格式无效".into()
            },
        });
        if ok {
            succeeded.push(entry.clone());
        }
    }

    *registered()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = succeeded;
    Ok(statuses)
}

/// 全局热键服务：常驻，随宿主启动。
///
/// 启动时只注册热键；快速启动面板在首次唤起时才创建，之后复用。
/// 单个热键注册失败只记录日志（例如被其他程序占用），不影响其他热键。
pub struct HotkeyService;

impl Service for HotkeyService {
    fn name(&self) -> &'static str {
        "全局热键"
    }

    fn start(&self, app: &AppHandle) -> Result<(), String> {
        // 功能被移出 / 放回工具箱时，立即同步注册状态，避免禁用后仍占用快捷键。
        // 这里通过事件总线订阅，避免 toolbox → service 的反向依赖。
        let handle = app.clone();
        let _ = app.listen(crate::bus::name::TOOLBOX_CHANGED, move |_| {
            if let Err(e) = register_all(&handle) {
                eprintln!("[Kitova] 工具箱变更后热键刷新失败: {e}");
            }
        });

        let statuses = register_all(app)?;
        for s in statuses.iter().filter(|s| !s.ok) {
            eprintln!(
                "[Kitova] {} 热键 '{}' 注册失败: {}",
                s.name, s.hotkey, s.reason
            );
        }
        Ok(())
    }

    fn stop(&self, app: &AppHandle) {
        let _ = app.global_shortcut().unregister_all();
    }
}

/// 设置页保存后重新加载热键
#[tauri::command]
pub fn reload_hotkeys(app: AppHandle) -> Result<Vec<HotkeyStatus>, String> {
    // 设置页任何一处保存都会走到这里，所以顺手把宿主配置里与监听有关的设定也应用一遍：
    // 剪贴板来源进程黑名单变了必须重启监听线程才生效（平台层没有热更新通道）。
    // sync 是幂等的 —— 黑名单没变时直接 return，不会平白重启监听。
    // 写法上是同层兄弟模块调用（service → service），不引入新的依赖边。
    crate::service::clipboard::sync(&app);
    register_all(&app)
}

/// 给某个功能设置 / 清除全局快捷键，返回重新注册后的全部状态。
///
/// 这个命令住在热键服务而不是 toolbox：注册差异、冲突检测都在这里；
/// 而回调方向是 service → toolbox::run::run，单向。反过来把命令放
/// toolbox 再回调 register_all 就成了循环依赖，scripts/check_deps.py 会拒绝。
#[tauri::command]
pub fn set_feature_hotkey(
    app: AppHandle,
    source: FeatureRef,
    hotkey: Option<String>,
) -> Result<Vec<HotkeyStatus>, String> {
    if !feature_exists(&app, &source.plugin_id, &source.feature_id) {
        return Err(format!("没有这个功能：{}", source.as_key()));
    }

    let key = source.as_key();
    let entry_id = feature_hotkey_id(&key);
    // 空串与 None 同义（前端「清除」按钮传空串）
    let normalized = hotkey
        .map(|h| h.trim().to_lowercase())
        .filter(|h| !h.is_empty());

    if let Some(hk) = &normalized {
        if hk.parse::<Shortcut>().is_err() {
            return Err(format!("快捷键格式无效：{hk}"));
        }
        if let Some(who) = occupant_of(&app, &entry_id, hk) {
            return Err(format!("「{hk}」已被「{who}」占用，换个组合或先清掉那一条"));
        }
    }

    upsert_feature_hotkey(&app, &key, normalized.as_deref())?;
    register_all(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 通用条目：id 与展示名相同，便于断言直接写字符串
    fn e(id: &str, hk: &str) -> HotkeyEntry {
        HotkeyEntry::new(id, id, hk)
    }

    /// 插件条目：id 走 plugin: 命名空间，展示名另给
    fn ep(plugin_id: &str, label: &str, hk: &str) -> HotkeyEntry {
        HotkeyEntry::new(plugin_hotkey_id(plugin_id), label, hk)
    }

    // ---------- 功能快捷键的身份 ----------

    #[test]
    fn feature_key_roundtrips_through_its_namespace() {
        let key = "plugin:system:pin-window";
        assert_eq!(feature_hotkey_id(key), "feature:plugin:system:pin-window");
        assert_eq!(parse_feature_key(key), Some(("system", "pin-window")));
    }

    /// 功能 ID 可以带冒号：只切出插件 ID，剩下整段都是功能 ID
    #[test]
    fn feature_key_splits_right_after_the_plugin_id() {
        let key = "plugin:my-plugin:group:timer";
        assert_eq!(parse_feature_key(key), Some(("my-plugin", "group:timer")));
    }

    #[test]
    fn feature_key_rejects_foreign_or_empty_shapes() {
        assert_eq!(parse_feature_key("host:main-toggle"), None);
        assert_eq!(parse_feature_key("plugin:system"), None);
        assert_eq!(parse_feature_key("plugin::timer"), None);
        assert_eq!(parse_feature_key("plugin:system:"), None);
    }

    /// 功能键与插件自身的热键必须是两个 ID，否则差异注册会把它们当成同一条
    #[test]
    fn feature_hotkey_ids_do_not_collide_with_plugin_hotkey_ids() {
        assert_ne!(
            feature_hotkey_id("plugin:system:timer"),
            plugin_hotkey_id("system")
        );
    }

    #[test]
    fn diff_registers_everything_on_first_run() {
        let plan = diff_registrations(&[], &[e("主窗口", "ctrl+alt+m"), e("面板", "alt+space")]);
        assert_eq!(plan.register.len(), 2);
        assert!(plan.unregister.is_empty());
        assert!(plan.unchanged.is_empty());
    }

    #[test]
    fn diff_touches_nothing_when_all_unchanged() {
        let prev = [e("主窗口", "ctrl+alt+m"), e("面板", "alt+space")];
        let plan = diff_registrations(&prev, &prev);
        assert!(plan.register.is_empty(), "没变就不该重注册");
        assert!(plan.unregister.is_empty(), "没变就不该注销");
        assert_eq!(plan.unchanged, vec!["主窗口", "面板"]);
    }

    #[test]
    fn diff_unregisters_gone_entries() {
        let prev = [e("主窗口", "ctrl+alt+m"), e("面板", "alt+space")];
        let plan = diff_registrations(&prev, &[e("主窗口", "ctrl+alt+m")]);
        assert_eq!(plan.unregister, vec![e("面板", "alt+space")]);
        assert!(plan.register.is_empty());
        assert_eq!(plan.unchanged, vec!["主窗口"]);
    }

    #[test]
    fn diff_registers_new_entries() {
        let prev = [e("主窗口", "ctrl+alt+m")];
        let plan = diff_registrations(
            &prev,
            &[e("主窗口", "ctrl+alt+m"), e("插件 X", "ctrl+alt+x")],
        );
        assert_eq!(plan.register, vec![e("插件 X", "ctrl+alt+x")]);
        assert!(plan.unregister.is_empty());
    }

    #[test]
    fn diff_rebinds_when_hotkey_changed() {
        // 同一个名字换了组合键：旧的必须摘掉，否则两个键会同时有效
        let prev = [e("主窗口", "ctrl+alt+m")];
        let plan = diff_registrations(&prev, &[e("主窗口", "ctrl+alt+n")]);
        assert_eq!(plan.unregister, vec![e("主窗口", "ctrl+alt+m")]);
        assert_eq!(plan.register, vec![e("主窗口", "ctrl+alt+n")]);
        assert!(plan.unchanged.is_empty());
    }

    #[test]
    fn diff_is_keyed_by_id_not_by_label_or_hotkey() {
        // id 变了（哪怕展示名与组合键都没变）：仍然算「换了一件事」，
        // 不该当成 unchanged，否则状态里会挂着一个已经不存在的身份
        let prev = [ep("旧", "插件 X", "ctrl+alt+m")];
        let plan = diff_registrations(&prev, &[ep("新", "插件 X", "ctrl+alt+m")]);
        assert_eq!(plan.unregister.len(), 1);
        assert_eq!(plan.unregister[0].id, plugin_hotkey_id("旧"));
        assert_eq!(plan.register.len(), 1);
        assert_eq!(plan.register[0].id, plugin_hotkey_id("新"));
        assert!(plan.unchanged.is_empty());
    }

    #[test]
    fn diff_handles_mixed_changes() {
        let prev = [
            e("主窗口", "ctrl+alt+m"),
            e("面板", "alt+space"),
            e("插件 A", "ctrl+alt+a"),
        ];
        let desired = [
            e("主窗口", "ctrl+alt+m"), // 没变
            e("面板", "ctrl+alt+p"),   // 变了
            e("插件 B", "ctrl+alt+b"), // 新增
        ];
        let plan = diff_registrations(&prev, &desired);
        assert_eq!(plan.unchanged, vec!["主窗口"]);
        // 顺序：先按 previous 里"消失"的顺序（面板变了、插件 A 没了）
        assert_eq!(
            plan.unregister,
            vec![e("面板", "alt+space"), e("插件 A", "ctrl+alt+a")]
        );
        // 再按 desired 的顺序（面板、插件 B）
        assert_eq!(
            plan.register,
            vec![e("面板", "ctrl+alt+p"), e("插件 B", "ctrl+alt+b")]
        );
    }

    // ---------- 身份命名空间：同名插件不再互相冒充 ----------

    /// 两个插件**显示名相同但 ID 不同**：必须各注册一次。
    /// 早期以显示名为身份，第二个会被判成 unchanged → 热键从未注册却显示成功。
    #[test]
    fn same_label_different_ids_do_not_collide() {
        let prev = [ep("a", "同名", "ctrl+alt+1")];
        let desired = [ep("a", "同名", "ctrl+alt+1"), ep("b", "同名", "ctrl+alt+2")];
        let plan = diff_registrations(&prev, &desired);
        assert_eq!(plan.unchanged, vec![plugin_hotkey_id("a")]);
        assert_eq!(plan.register.len(), 1, "b 必须被注册，不能被 a 冒充");
        assert_eq!(plan.register[0].id, plugin_hotkey_id("b"));
        assert!(plan.unregister.is_empty(), "a 没变，不该被牵连");
    }

    /// 注销只摘「这一条原来那个键」：早期按组合键字符串注销，
    /// 会把恰好同键的另一个插件一并解绑，而 registered 仍认为它在位。
    #[test]
    fn unregister_is_scoped_to_the_entry_not_the_key_string() {
        let prev = [
            ep("a", "插件 A", "ctrl+alt+x"),
            ep("b", "插件 B", "ctrl+alt+y"),
        ];
        // A 消失，B 不变
        let desired = [ep("b", "插件 B", "ctrl+alt+y")];
        let plan = diff_registrations(&prev, &desired);
        assert_eq!(plan.unregister.len(), 1);
        assert_eq!(plan.unregister[0].id, plugin_hotkey_id("a"));
        assert_eq!(plan.unregister[0].hotkey, "ctrl+alt+x");
        assert_eq!(plan.unchanged, vec![plugin_hotkey_id("b")]);
        assert!(plan.register.is_empty());
    }

    /// 身份命名空间：内置项 host: / 插件 plugin: 不可能互撞
    /// （插件 ID 只允许 [a-z0-9_-]，不含冒号）
    #[test]
    fn hotkey_ids_are_namespaced() {
        assert_eq!(plugin_hotkey_id("hello"), "plugin:hello");
        assert!(HOTKEY_ID_MAIN.starts_with("host:"));
        assert!(HOTKEY_ID_QUICK.starts_with("host:"));
        assert!(
            !crate::core::plugin::valid_plugin_id(HOTKEY_ID_MAIN),
            "内置身份不该是合法插件 ID，否则插件能冒充它"
        );
    }

    #[test]
    fn builtin_hotkey_strings_parse() {
        assert!("ctrl+alt+shift+space".parse::<Shortcut>().is_ok());
        assert!("alt+space".parse::<Shortcut>().is_ok());
    }

    #[test]
    fn plugin_hotkey_strings_parse() {
        for hk in ["ctrl+alt+shift+h", "ctrl+alt+p", "alt+space", "super+f9"] {
            assert!(hk.parse::<Shortcut>().is_ok(), "解析失败: {hk}");
        }
    }

    #[test]
    fn invalid_hotkey_strings_fail() {
        assert!("notahotkey".parse::<Shortcut>().is_err());
        assert!("ctrl+".parse::<Shortcut>().is_err());
        assert!("".parse::<Shortcut>().is_err());
    }
}
