//! 插件领域模型：清单（`plugin.json`）、元信息、身份校验。

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

use crate::core::feature::Feature;
use crate::core::permission::{covers, default_permissions};

/// 当前宿主支持的插件 API 版本。
pub const PLUGIN_API_VERSION: u32 = 1;

fn default_plugin_api_version() -> u32 {
    PLUGIN_API_VERSION
}

/// 原生 sidecar 进程配置（可选）
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NativeConfig {
    /// 可执行文件路径，相对插件目录（必须在插件目录内）
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// 窗口销毁后允许 sidecar 在后台保活（需由 sidecar `background_status` 确认）
    #[serde(default)]
    pub keep_alive: bool,
    /// 宿主启动时在后台拉起 sidecar 并调用 `background_start`（隐含 `keep_alive`）
    #[serde(default)]
    pub autostart: bool,
}

impl NativeConfig {
    /// 是否允许在没有可见插件窗口时继续保留原生 sidecar。
    pub fn supports_keep_alive(&self) -> bool {
        self.keep_alive || self.autostart
    }
}

/// 后台启动器 provider 配置（可选）。
///
/// 支持两种模式：
/// - `native: true`：宿主直接调用插件原生 sidecar 执行查询与激活，不创建隐藏 WebView2；
/// - `entry`：完整插件窗口未打开时，宿主用同一 `plugin-{id}` WebView 加载该页面。
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LauncherProviderConfig {
    /// provider 页面入口（相对插件目录；`native: true` 时可省略）。
    #[serde(default)]
    pub entry: Option<String>,
    /// 是否由原生 sidecar 直接提供快捷面板查询与激活（零后台 WebView）。
    #[serde(default)]
    pub native: bool,
}

impl LauncherProviderConfig {
    /// 校验 provider 配置：必须声明 `native: true` 或合法的相对 `entry` 路径。
    pub fn validate(&self) -> Result<(), String> {
        if let Some(raw_entry) = self.entry.as_deref() {
            let entry = raw_entry.trim();
            if entry.is_empty() {
                return Err("launcherProvider.entry 不能为空".to_string());
            }
            if entry != raw_entry {
                return Err("launcherProvider.entry 不能包含首尾空白".to_string());
            }
            if entry.len() > 2048 {
                return Err("launcherProvider.entry 不能超过 2048 字节".to_string());
            }
            let path = Path::new(entry);
            if path.is_absolute()
                || path
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_)))
            {
                return Err("launcherProvider.entry 必须是插件目录内的相对路径".to_string());
            }
            return Ok(());
        }
        if self.native {
            return Ok(());
        }
        Err("launcherProvider 必须启用 native 或声明 entry".to_string())
    }
}

/// 后台动态功能入口页（可选；需声明 dynamic-features:register 权限）。
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DynamicFeaturesConfig {
    /// 后台页面入口（相对插件目录），由宿主在隐藏 WebView 中自动启动。
    pub entry: String,
}

impl DynamicFeaturesConfig {
    pub fn validate(&self) -> Result<(), String> {
        let entry = self.entry.trim();
        if entry.is_empty() {
            return Err("dynamicFeatures.entry 不能为空".to_string());
        }
        if entry != self.entry {
            return Err("dynamicFeatures.entry 不能包含首尾空白".to_string());
        }
        if entry.len() > 2048 {
            return Err("dynamicFeatures.entry 不能超过 2048 字节".to_string());
        }
        let path = Path::new(entry);
        if path.is_absolute()
            || path
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("dynamicFeatures.entry 必须是插件目录内的相对路径".to_string());
        }
        Ok(())
    }
}

/// 插件窗口配置（可选）。
///
/// 插件窗口默认 520×460；像二维码这样的完整工作台需要更大的无边框窗口，
/// 因此允许清单声明尺寸/装饰。所有值都会在 [`resolved`](Self::resolved)
/// 里夹到安全范围，恶意清单不能靠一个超大窗口把宿主拖死。
#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PluginWindowConfig {
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub min_width: Option<f64>,
    #[serde(default)]
    pub min_height: Option<f64>,
    /// 是否保留系统标题栏；完整工作台通常设为 false，由页面自绘
    #[serde(default)]
    pub decorations: Option<bool>,
    /// 窗口外壳归属：native / host / custom。
    ///
    /// 缺省时按 `decorations` 兼容旧清单：有系统标题栏为 native，
    /// 无系统标题栏为 custom。
    #[serde(default)]
    pub chrome: Option<PluginWindowChrome>,
    /// 主程序主题与皮肤同步策略：mode-only / follow-host / custom。
    /// 缺省按 `mode-only` 兼容旧清单。
    #[serde(default)]
    pub theme_sync: Option<PluginThemeSync>,
    #[serde(default)]
    pub resizable: Option<bool>,
}

/// 插件窗口主题同步策略。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginThemeSync {
    /// 仅同步深浅色（light / dark），默认以兼容旧插件。
    #[default]
    ModeOnly,
    /// 完整同步深浅色、皮肤、透明背景参数与全量 `--kt-*` 令牌。
    FollowHost,
    /// 宿主不自动注入样式，仅提供只读 `window.KitovaTheme` API 供按需使用。
    Custom,
}

impl PluginThemeSync {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ModeOnly => "mode-only",
            Self::FollowHost => "follow-host",
            Self::Custom => "custom",
        }
    }
}

/// 插件窗口外壳模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginWindowChrome {
    /// Windows 原生标题栏。
    Native,
    /// Kitova 宿主提供标题栏和 footer，插件只渲染内容。
    Host,
    /// 插件自己渲染整个窗口。
    Custom,
}

/// 夹取后的窗口参数；只给建窗代码用，不参与序列化。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedPluginWindow {
    pub width: f64,
    pub height: f64,
    pub min_width: f64,
    pub min_height: f64,
    pub decorations: bool,
    pub chrome: PluginWindowChrome,
    pub theme_sync: PluginThemeSync,
    pub resizable: bool,
}

impl PluginWindowConfig {
    pub fn resolved(&self) -> ResolvedPluginWindow {
        let dimension = |value: Option<f64>, fallback: f64, min: f64, max: f64| match value {
            Some(v) if v.is_finite() && v > 0.0 => v.clamp(min, max),
            _ => fallback,
        };
        let width = dimension(self.width, 520.0, 320.0, 3840.0);
        let height = dimension(self.height, 460.0, 240.0, 2160.0);
        let min_width = dimension(self.min_width, 360.0, 200.0, 3840.0).min(width);
        let min_height = dimension(self.min_height, 320.0, 160.0, 2160.0).min(height);
        let chrome = self.chrome.unwrap_or(if self.decorations.unwrap_or(true) {
            PluginWindowChrome::Native
        } else {
            PluginWindowChrome::Custom
        });
        let decorations = matches!(chrome, PluginWindowChrome::Native);

        ResolvedPluginWindow {
            width,
            height,
            min_width,
            min_height,
            decorations,
            chrome,
            theme_sync: self.theme_sync.unwrap_or_default(),
            resizable: self.resizable.unwrap_or(true),
        }
    }
}

/// 插件清单 plugin.json
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// 插件面向的宿主插件 API 版本；缺省按 v1 处理以兼容旧清单。
    #[serde(default = "default_plugin_api_version")]
    pub api_version: u32,
    /// 最低宿主版本（形如 `0.1.0`）；缺省表示没有额外下限。
    #[serde(default)]
    pub min_host_version: Option<String>,
    #[serde(default = "default_entry")]
    pub entry: String,
    /// 后台快捷面板 provider 页面（可选；需同时声明 launcher:provide 权限）。
    #[serde(default)]
    pub launcher_provider: Option<LauncherProviderConfig>,
    /// 后台动态功能注册页面（可选；需声明 dynamic-features:register 权限）。
    #[serde(default)]
    pub dynamic_features: Option<DynamicFeaturesConfig>,
    #[serde(default)]
    pub hotkey: Option<String>,
    /// 声明的权限（缺省 = 仅 storage）
    #[serde(default = "default_permissions")]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub native: Option<NativeConfig>,
    /// 插件窗口尺寸 / 装饰（可选；缺省 520×460 有边框）
    #[serde(default)]
    pub window: Option<PluginWindowConfig>,
    /// 插件暴露的功能（Action / Widget / Module）
    #[serde(default)]
    pub features: Vec<Feature>,
    /// 系统级插件标记（仅宿主自带的系统插件清单声明；见 `crate::system_plugin`）。
    ///
    /// 只在**系统插件根**下生效：普通插件目录里声明它会被当成加载失败，
    /// 否则任何人都能伪造一个免授权、还能操作窗口的「系统插件」。
    #[serde(default)]
    pub system: bool,
}

fn default_entry() -> String {
    "index.html".to_string()
}

/// 提供给前端展示的插件元信息
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PluginMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub api_version: u32,
    pub min_host_version: Option<String>,
    pub entry: String,
    /// 后台快捷面板 provider 页面（可选）。
    #[serde(default)]
    pub launcher_provider: Option<LauncherProviderConfig>,
    /// 后台动态功能注册页面（可选）。
    #[serde(default)]
    pub dynamic_features: Option<DynamicFeaturesConfig>,
    pub hotkey: Option<String>,
    pub dir: PathBuf,
    /// 清单声明的权限
    pub permissions: Vec<String>,
    /// 已授权的权限（来自 plugin-auth.json）
    pub granted: Vec<String>,
    /// 原生 sidecar 配置（可选）
    pub native: Option<NativeConfig>,
    /// 插件窗口尺寸 / 装饰（可选）
    #[serde(default)]
    pub window: Option<PluginWindowConfig>,
    /// 插件暴露的功能（已清洗）
    pub features: Vec<Feature>,
    /// 来自开发目录（`KITOVA_PLUGIN_DIR`）而非已安装目录
    #[serde(default)]
    pub dev: bool,
    /// 系统级插件（宿主自带：免授权、不可卸载、功能由宿主执行）
    #[serde(default)]
    pub system: bool,
    /// 被用户移出工具箱的功能 ID（来自 `toolbox.json`；缺省 = 全部启用）
    ///
    /// 声明 `features` 只说明插件**能**提供什么；哪些真的显示在工具箱里由用户决定。
    #[serde(default)]
    pub disabled_features: Vec<String>,
    /// 清单加载失败的草稿项：这里放原因，界面据此展示错误行
    #[serde(default)]
    pub load_error: Option<String>,
}

/// 解析 `x.y.z`（忽略预发布/构建后缀），用于最低宿主版本比较。
fn version_triplet(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 当前宿主版本（构建期取自 Cargo.toml）。
pub fn host_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 校验插件 API 与宿主版本兼容性。
pub fn validate_plugin_api(manifest: &PluginManifest) -> Result<(), String> {
    if manifest.api_version == 0 {
        return Err("apiVersion 必须从 1 开始".to_string());
    }
    if manifest.api_version > PLUGIN_API_VERSION {
        return Err(format!(
            "插件要求 API v{}，当前宿主只支持到 v{}",
            manifest.api_version, PLUGIN_API_VERSION
        ));
    }
    if let Some(min_host) = manifest.min_host_version.as_deref() {
        let required = version_triplet(min_host)
            .ok_or_else(|| format!("minHostVersion '{min_host}' 不是合法的 x.y.z 版本"))?;
        let current = version_triplet(host_version())
            .ok_or_else(|| format!("宿主版本 '{}' 无法解析", host_version()))?;
        if current < required {
            return Err(format!(
                "插件要求宿主版本至少 {min_host}，当前为 {}",
                host_version()
            ));
        }
    }
    Ok(())
}

impl PluginMeta {
    /// 是否为「加载失败的草稿项」—— 界面只展示错误，不提供授权 / 打开等操作
    pub fn is_draft(&self) -> bool {
        self.load_error.is_some()
    }
}

/// 从窗口 label 推导插件 ID（非插件窗口会报错）
pub fn plugin_id_from_label(label: &str) -> Result<String, String> {
    let rest = label
        .strip_prefix("plugin-")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "该命令只能由插件窗口调用".to_string())?;
    // 无头动作窗口的 label 是 `plugin-<id>:action-<request>`；插件 ID 不允许 ':'，
    // 因此可以安全地在这里截断。窗口 label 不允许 '@'，只能用 Tauri 允许的字符。
    let id = rest.split(':').next().unwrap_or(rest);
    if id.is_empty() {
        return Err("该命令只能由插件窗口调用".to_string());
    }
    Ok(id.to_string())
}

/// 无头动作窗口的 label。`:` 是插件 ID 不允许的字符，不会与普通窗口冲突。
pub fn headless_action_label(plugin_id: &str, request_id: u64) -> String {
    format!("plugin-{plugin_id}:action-{request_id}")
}

/// 是否无头动作窗口。用于限制 `plugin_action_result` 只能从动作窗口调用。
pub fn is_headless_action_label(label: &str) -> bool {
    label
        .strip_prefix("plugin-")
        .is_some_and(|rest| rest.contains(":action-"))
}

/// 动态功能后台页窗口的 label。
pub fn dynamic_window_label(plugin_id: &str) -> String {
    format!("plugin-{plugin_id}:dynamic")
}

/// 是否动态功能后台页窗口。
pub fn is_dynamic_window_label(label: &str) -> bool {
    label
        .strip_prefix("plugin-")
        .is_some_and(|rest| rest.ends_with(":dynamic"))
}

/// 是否已授权（granted ⊇ permissions，两侧都做旧权限名兼容展开）。
///
/// 系统插件是宿主自身的一部分：随应用分发、清单在启动时由宿主物化
/// （见 `crate::system_plugin`），因此不进入授权链路 —— 它没有「用户不同意」
/// 这个状态，弹一次授权框只会让人以为它可以被拒绝。
///
/// 纯逻辑，因此住在领域层：能力层 / 工具箱 / 热键服务都要它，
/// 若留在 `plugin_manager` 会让它们全部反向依赖插件管理器（模块环）。
pub fn is_authorized(meta: &PluginMeta) -> bool {
    meta.system || covers(&meta.granted, &meta.permissions)
}

/// 合法插件 ID：小写字母/数字/短横线/下划线，1~64 字符
pub fn valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_plugin_id_accepts_normal_ids() {
        assert!(valid_plugin_id("hello"));
        assert!(valid_plugin_id("clip-board_2"));
        assert!(valid_plugin_id("a"));
    }

    #[test]
    fn valid_plugin_id_rejects_bad_ids() {
        assert!(!valid_plugin_id(""));
        assert!(!valid_plugin_id("Hello")); // 大写
        assert!(!valid_plugin_id("../evil")); // 穿越字符
        assert!(!valid_plugin_id("a b")); // 空格
        assert!(!valid_plugin_id(&"x".repeat(65))); // 超长
    }

    #[test]
    fn plugin_id_from_label_parses_and_rejects() {
        assert_eq!(plugin_id_from_label("plugin-hello").unwrap(), "hello");
        assert_eq!(
            plugin_id_from_label("plugin-clip-board_2").unwrap(),
            "clip-board_2"
        );
        assert_eq!(
            plugin_id_from_label("plugin-hello:action-42").unwrap(),
            "hello"
        );
        assert!(is_headless_action_label("plugin-hello:action-42"));
        assert!(!is_headless_action_label("plugin-hello"));
        assert_eq!(headless_action_label("hello", 42), "plugin-hello:action-42");
        assert!(plugin_id_from_label("main").is_err());
        assert!(plugin_id_from_label("plugin-").is_err());
        assert!(plugin_id_from_label("plugin").is_err());
        assert!(plugin_id_from_label("plugin-:action-1").is_err());
    }

    // ---------- 清单解析（serde 默认值与可选字段） ----------

    #[test]
    fn manifest_api_defaults_to_v1_and_accepts_compatible_host_floor() {
        let m: PluginManifest =
            serde_json::from_str(r#"{"id":"a","name":"A","version":"0.1.0"}"#).unwrap();
        assert_eq!(m.api_version, PLUGIN_API_VERSION);
        assert!(m.min_host_version.is_none());
        assert!(validate_plugin_api(&m).is_ok());

        let future: PluginManifest =
            serde_json::from_str(r#"{"id":"a","name":"A","version":"0.1.0","apiVersion":99}"#)
                .unwrap();
        assert!(validate_plugin_api(&future).is_err());

        let too_new: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","minHostVersion":"99.0.0"}"#,
        )
        .unwrap();
        assert!(validate_plugin_api(&too_new).is_err());

        let bad: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","minHostVersion":"next"}"#,
        )
        .unwrap();
        assert!(validate_plugin_api(&bad).is_err());
    }

    #[test]
    fn manifest_parses_with_defaults() {
        let m: PluginManifest =
            serde_json::from_str(r#"{"id":"a","name":"A","version":"0.1.0"}"#).unwrap();
        assert_eq!(m.entry, "index.html");
        assert_eq!(m.permissions, vec!["storage".to_string()]);
        assert!(m.launcher_provider.is_none());
        assert!(m.native.is_none());
        assert!(m.hotkey.is_none());
        assert!(m.window.is_none());
    }

    #[test]
    fn native_config_parses_background_flags_with_defaults() {
        let minimal: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","native":{"command":"bin/app.exe"}}"#,
        )
        .unwrap();
        let native_min = minimal.native.unwrap();
        assert!(!native_min.keep_alive);
        assert!(!native_min.autostart);
        assert!(!native_min.supports_keep_alive());

        let bg: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","native":{"command":"bin/app.exe","keepAlive":true,"autostart":true}}"#,
        )
        .unwrap();
        let native_bg = bg.native.unwrap();
        assert!(native_bg.keep_alive);
        assert!(native_bg.autostart);
        assert!(native_bg.supports_keep_alive());
    }

    #[test]
    fn manifest_parses_launcher_provider_and_validates_relative_entry() {
        let m: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","permissions":["launcher:provide"],"launcherProvider":{"entry":"provider/page.html"}}"#,
        )
        .unwrap();
        let provider = m.launcher_provider.unwrap();
        assert_eq!(provider.entry.as_deref(), Some("provider/page.html"));
        assert!(!provider.native);
        assert!(provider.validate().is_ok());

        let native_only: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","permissions":["native","launcher:provide"],"native":{"command":"bin/app.exe"},"launcherProvider":{"native":true}}"#,
        )
        .unwrap();
        let native_provider = native_only.launcher_provider.unwrap();
        assert!(native_provider.native);
        assert_eq!(native_provider.entry, None);
        assert!(native_provider.validate().is_ok());

        let empty = LauncherProviderConfig {
            entry: None,
            native: false,
        };
        assert!(empty.validate().is_err());

        for entry in [
            "",
            "../provider.html",
            "/provider.html",
            "nested/../provider.html",
            "./provider.html",
            " provider.html ",
        ] {
            let config = LauncherProviderConfig {
                entry: Some(entry.to_string()),
                native: false,
            };
            assert!(
                config.validate().is_err(),
                "launcherProvider.entry 不应接受 {entry:?}"
            );
        }
    }

    #[test]
    fn manifest_parses_window_config_and_resolves_safely() {
        let m: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","window":{"width":1080,"height":720,"minWidth":900,"minHeight":600,"decorations":false,"resizable":true}}"#,
        )
        .unwrap();
        let window = m.window.unwrap().resolved();
        assert_eq!(window.width, 1080.0);
        assert_eq!(window.height, 720.0);
        assert_eq!(window.min_width, 900.0);
        assert_eq!(window.min_height, 600.0);
        assert!(!window.decorations);
        assert!(window.resizable);

        let clamped = PluginWindowConfig {
            width: Some(10_000.0),
            height: Some(1.0),
            min_width: Some(2_000.0),
            min_height: Some(2_000.0),
            ..PluginWindowConfig::default()
        }
        .resolved();
        assert_eq!(clamped.width, 3840.0);
        assert_eq!(clamped.height, 240.0);
        assert_eq!(clamped.min_width, 2000.0);
        assert_eq!(clamped.min_height, 240.0);
        assert!(clamped.decorations);
        assert!(clamped.resizable);
    }

    #[test]
    fn window_chrome_defaults_from_decorations_and_accepts_host_mode() {
        let native = PluginWindowConfig::default().resolved();
        assert_eq!(native.chrome, PluginWindowChrome::Native);
        assert!(native.decorations);

        let custom = PluginWindowConfig {
            decorations: Some(false),
            ..PluginWindowConfig::default()
        }
        .resolved();
        assert_eq!(custom.chrome, PluginWindowChrome::Custom);
        assert!(!custom.decorations);

        let host: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","window":{"decorations":false,"chrome":"host"}}"#,
        )
        .unwrap();
        let host = host.window.unwrap().resolved();
        assert_eq!(host.chrome, PluginWindowChrome::Host);
        assert!(!host.decorations);
    }

    #[test]
    fn manifest_parses_native_and_permissions() {
        let m: PluginManifest = serde_json::from_str(
            r#"{"id":"a","name":"A","version":"0.1.0","permissions":["clipboard","native"],"native":{"command":"bin/x.exe","args":["--p"]}}"#,
        )
        .unwrap();
        assert_eq!(
            m.permissions,
            vec!["clipboard".to_string(), "native".to_string()]
        );
        let native = m.native.unwrap();
        assert_eq!(native.command, "bin/x.exe");
        assert_eq!(native.args, vec!["--p".to_string()]);
    }

    #[test]
    fn manifest_rejects_missing_required_fields() {
        assert!(serde_json::from_str::<PluginManifest>(r#"{"id":"a"}"#).is_err());
    }

    // ---------- 授权判定 ----------

    fn meta(perms: Vec<&str>, granted: Vec<&str>, system: bool) -> PluginMeta {
        PluginMeta {
            id: "t".into(),
            name: "t".into(),
            version: "0.1.0".into(),
            description: String::new(),
            api_version: PLUGIN_API_VERSION,
            min_host_version: None,
            entry: "index.html".into(),
            launcher_provider: None,
            dynamic_features: None,
            hotkey: None,
            dir: PathBuf::new(),
            permissions: perms.iter().map(|s| s.to_string()).collect(),
            granted: granted.iter().map(|s| s.to_string()).collect(),
            native: None,
            window: None,
            features: Vec::new(),
            dev: false,
            system,
            disabled_features: Vec::new(),
            load_error: None,
        }
    }

    #[test]
    fn is_authorized_requires_superset_of_permissions() {
        assert!(is_authorized(&meta(
            vec!["storage"],
            vec!["storage", "extra"],
            false
        )));
        assert!(!is_authorized(&meta(
            vec!["storage", "clipboard"],
            vec!["storage"],
            false
        )));
        assert!(!is_authorized(&meta(vec!["storage"], vec![], false)));
    }

    /// 系统插件不进入授权链路：它由宿主提供，不存在「用户不同意」这个状态
    #[test]
    fn system_plugin_is_authorized_without_grant() {
        assert!(is_authorized(&meta(
            vec!["clipboard:read", "native"],
            vec![],
            true
        )));
    }

    /// 旧授权记录里的粗粒度名 `clipboard` 应覆盖细粒度的读写需求
    #[test]
    fn is_authorized_handles_legacy_permission_names() {
        assert!(is_authorized(&meta(
            vec!["clipboard:read", "clipboard:write"],
            vec!["clipboard"],
            false
        )));
    }
}
