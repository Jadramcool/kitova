//! ACL 一致性校验。
//!
//! # 为什么必须有这个模块
//!
//! `build.rs` 用 `AppManifest::commands` 声明自定义命令后，命令清单就散落成**三份**：
//!
//! 1. `src-tauri/commands.txt` —— 单一来源（生成 ACL 权限）
//! 2. `src/lib.rs` 的 `generate_handler!` —— 实际注册了哪些命令
//! 3. `capabilities/{default,plugin}.json` —— 每个窗口被授权调用哪些命令
//!
//! 三者不一致时**不会编译失败**，症状是运行时前端报
//! `Command 'xxx' not allowed by ACL`，而且要分「宿主窗口 / 插件窗口」两套
//! 授权分别排查 —— 极难定位。所以用测试把三份钉在一起。
//!
//! 同时这里也守住一条安全不变量：
//! - **插件窗口拿到的自定义命令必须是白名单**，不能是全部。见 [`PLUGIN_GRANTED_COMMANDS`]。

use std::collections::BTreeSet;

/// 命令清单单一来源
const COMMANDS_TXT: &str = include_str!("../commands.txt");
const DEFAULT_CAPABILITY: &str = include_str!("../capabilities/default.json");
const PLUGIN_CAPABILITY: &str = include_str!("../capabilities/plugin.json");
/// 从 lib.rs 源码里解析 `generate_handler!` 的注册列表
const LIB_RS: &str = include_str!("lib.rs");

/// **插件窗口允许调用的自定义命令**（白名单，故意写死在这里当契约）。
///
/// 只有能力桥的命令能进这个列表 —— 它们内部还会按插件 manifest 声明做
/// 二次校验（`PluginContext::require`），所以 ACL 放行它们是安全的。
///
/// ⚠️ 往这里加命令 = 放宽所有插件的能力边界。加之前先问：
/// 这个命令有没有 `require()`？没有的话 ACL 就是它唯一的防线。
const PLUGIN_GRANTED_COMMANDS: &[&str] = &[
    "storage_load",
    "storage_save",
    "clipboard_read",
    "clipboard_write",
    "quick_input_take",
    "notify",
    "native_call",
];

/// 命令名 → 自动生成的 ACL 权限标识符（下划线转短横线，这是 tauri-build 的规则）
fn allow_perm(command: &str) -> String {
    format!("allow-{}", command.replace('_', "-"))
}

/// 解析 commands.txt 得到的命令集合
fn declared_commands() -> BTreeSet<String> {
    COMMANDS_TXT
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty())
        .map(|line| line.to_string())
        .collect()
}

/// 从 lib.rs 的 `generate_handler![ ... ]` 里取出注册的命令名
fn registered_commands() -> BTreeSet<String> {
    let start = LIB_RS
        .find("generate_handler![")
        .expect("lib.rs 里找不到 generate_handler! —— 命令注册入口改名了？");
    let after = &LIB_RS[start + "generate_handler![".len()..];
    let end = after.find(']').expect("generate_handler![ 没有闭合的 ]");

    after[..end]
        .split(',')
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            // 取路径最后一段：`plugin_manager::list_plugins` → `list_plugins`
            entry.rsplit("::").next().unwrap_or(entry).to_string()
        })
        .collect()
}

/// 从 capability JSON 里取出被授权的**自定义命令**权限对应的命令名。
///
/// 只认裸 `allow-*`（app 自身命令的权限没有命名空间前缀）；
/// `core:window:allow-close` 这类插件权限带前缀，不会被误收。
fn capability_commands(json: &str) -> BTreeSet<String> {
    let value: serde_json::Value = serde_json::from_str(json).expect("capability 不是合法 JSON");
    value
        .get("permissions")
        .and_then(|p| p.as_array())
        .expect("capability 缺少 permissions 数组")
        .iter()
        .filter_map(|p| p.as_str())
        .filter(|p| p.starts_with("allow-") && !p.contains(':'))
        .map(|p| p.trim_start_matches("allow-").replace('-', "_"))
        .collect()
}

/// capability 的 windows 列表
fn capability_windows(json: &str) -> Vec<String> {
    let value: serde_json::Value = serde_json::from_str(json).expect("capability 不是合法 JSON");
    value
        .get("windows")
        .and_then(|w| w.as_array())
        .expect("capability 缺少 windows 数组")
        .iter()
        .filter_map(|w| w.as_str())
        .map(|w| w.to_string())
        .collect()
}

fn capability_permissions(json: &str) -> BTreeSet<String> {
    let value: serde_json::Value = serde_json::from_str(json).expect("capability 不是合法 JSON");
    value
        .get("permissions")
        .and_then(|p| p.as_array())
        .expect("capability 缺少 permissions 数组")
        .iter()
        .filter_map(|p| p.as_str())
        .map(|p| p.to_string())
        .collect()
}

// ---------------- 校验 ----------------

/// ① 单一来源与 `generate_handler!` 必须一字不差。
///
/// 漏在 commands.txt 里 → 命令没有生成权限 → capability 里也写不出来。
/// 漏在 generate_handler! 里 → 声明的权限对着一个不存在的命令（无害但会误导）。
#[test]
fn commands_txt_matches_generate_handler() {
    let declared = declared_commands();
    let registered = registered_commands();

    let missing_in_txt: Vec<_> = registered.difference(&declared).cloned().collect();
    assert!(
        missing_in_txt.is_empty(),
        "这些命令在 generate_handler! 里注册了，但没写进 commands.txt：{missing_in_txt:?}\n\
         → 补进 src-tauri/commands.txt，并为需要它的窗口在 capabilities/ 里授权"
    );

    let missing_in_handler: Vec<_> = declared.difference(&registered).cloned().collect();
    assert!(
        missing_in_handler.is_empty(),
        "这些命令写进了 commands.txt，但 generate_handler! 里没有：{missing_in_handler:?}\n\
         → 从 commands.txt 删掉，或在 lib.rs 里补上注册"
    );
}

/// ② 全权限宿主窗口（main / quick）必须拿到全部命令的权限（否则主界面直接不可用）。
///
/// main / quick 不渲染任何插件内容，全授全部命令是安全的。
#[test]
fn default_capability_grants_every_command_to_host_windows() {
    let declared = declared_commands();
    let granted = capability_commands(DEFAULT_CAPABILITY);

    let missing: Vec<_> = declared.difference(&granted).cloned().collect();
    let expected: Vec<String> = missing.iter().map(|c| allow_perm(c)).collect();
    assert!(
        missing.is_empty(),
        "宿主窗口缺少这些命令的授权：{missing:?}\n\
         → 在 src-tauri/capabilities/default.json 的 permissions 里加上 {expected:?}"
    );
}
/// ③ **安全不变量**：插件窗口只拿到白名单里那几个命令。
///
/// 这条是本模块存在的首要理由 —— 放宽插件能力必须是一次显式的、
/// 能被 review 到的改动，而不是「顺手也给它加上」。
#[test]
fn plugin_capability_grants_only_the_whitelist() {
    let granted = capability_commands(PLUGIN_CAPABILITY);
    let whitelist: BTreeSet<String> = PLUGIN_GRANTED_COMMANDS
        .iter()
        .map(|s| s.to_string())
        .collect();

    let extra: Vec<_> = granted.difference(&whitelist).cloned().collect();
    assert!(
        extra.is_empty(),
        "插件窗口被授予了白名单之外的自定义命令：{extra:?}\n\
         这些命令没有针对插件的身份/权限校验，放开等于越权（例如 grant_plugin 可自我授权）。\n\
         若确实要放开，请同时改 PLUGIN_GRANTED_COMMANDS 并说明校验点。"
    );

    let missing: Vec<_> = whitelist.difference(&granted).cloned().collect();
    assert!(
        missing.is_empty(),
        "插件窗口缺少这些能力桥命令的授权：{missing:?}\n\
         → 插件的 storage / clipboard / notify / native 会直接调用失败"
    );

    // 白名单必须是 commands.txt 的子集（不能凭空授权一个不存在的命令）
    let declared = declared_commands();
    for cmd in PLUGIN_GRANTED_COMMANDS {
        assert!(
            declared.contains(*cmd),
            "白名单里的 '{cmd}' 不在 commands.txt 中"
        );
    }
}

/// 插件自绘标题栏依赖这些 Tauri 窗口权限；漏掉时页面能加载，但窗控按钮会静默失效。
///
/// `onCloseRequested` 的 Tauri 实现不是直接 `close()`：handler 未拦截时它会继续
/// `destroy()`。只授 `allow-close` 会让事件被接住后停在半关闭状态，窗口和 sidecar
/// 都不会销毁，因此 `allow-destroy` 是关闭保护必需的配套权限。
#[test]
fn plugin_capability_allows_custom_titlebar_controls() {
    let granted = capability_permissions(PLUGIN_CAPABILITY);
    for permission in [
        "core:window:allow-start-dragging",
        "core:window:allow-minimize",
        "core:window:allow-toggle-maximize",
        "core:window:allow-close",
        "core:window:allow-destroy",
        "core:window:allow-is-maximized",
        "core:window:allow-is-always-on-top",
        "core:window:allow-set-always-on-top",
    ] {
        assert!(
            granted.contains(permission),
            "插件窗口缺少自绘标题栏权限 '{permission}'"
        );
    }
}

/// ④ 插件窗口拿到的命令必须**严格少于**宿主窗口 —— 否则分层没有意义
#[test]
fn plugin_windows_are_strictly_less_privileged_than_host_windows() {
    let host = capability_commands(DEFAULT_CAPABILITY);
    let plugin = capability_commands(PLUGIN_CAPABILITY);
    assert!(
        plugin.len() < host.len(),
        "插件窗口与宿主窗口拿到了同样多的命令（{} vs {}）—— ACL 隔离失效",
        plugin.len(),
        host.len()
    );
    assert!(
        plugin.is_subset(&host),
        "插件窗口的命令集合不是宿主窗口的子集，说明插件被单独授了额外命令"
    );
}

/// ⑤ 禁止 `windows: ["*"]`。
///
/// capability 是**并集合并**的（官方文档：多个 capability 覆盖同一窗口时
/// 「effectively merge the security boundaries and permissions of all involved
/// capabilities」）。一条通配 capability 会把插件窗口的权限重新撑满，
/// 前面所有的收窄都白做。
#[test]
fn no_capability_uses_wildcard_windows() {
    for (name, json) in [
        ("default.json", DEFAULT_CAPABILITY),
        ("plugin.json", PLUGIN_CAPABILITY),
    ] {
        let windows = capability_windows(json);
        assert!(
            !windows.iter().any(|w| w == "*"),
            "{name} 使用了通配 windows: [\"*\"] —— capability 是并集合并的，\
             这会让插件窗口重新拿到全部命令授权"
        );
        assert!(!windows.is_empty(), "{name} 的 windows 不能为空");
    }
}

/// ⑥ 各 capability 必须覆盖互相不重叠的窗口标签，避免意外合并
#[test]
fn capabilities_target_disjoint_windows() {
    let host = capability_windows(DEFAULT_CAPABILITY);
    let plugin = capability_windows(PLUGIN_CAPABILITY);
    for w in &host {
        assert!(
            !plugin.contains(w),
            "窗口 '{w}' 同时被宿主与插件 capability 覆盖 —— 权限会被合并"
        );
    }
}
