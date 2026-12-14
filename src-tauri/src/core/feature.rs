//! 功能（Feature）模型：插件向宿主暴露的「原子能力」。
//!
//! 三层粒度：
//! - [`FeatureKind::Action`]：一次性执行，无界面（如「置顶当前窗口」）
//! - [`FeatureKind::Widget`]：常驻卡片，可摆到看板（如「剪贴板历史」）
//! - [`FeatureKind::Module`]：完整界面，点开是独立窗口（如「JSON 格式化」）
//!
//! 插件清单里通过 `features` 声明；看板只承载 `Widget` 与 `Action`，
//! `Module` 是「点开才进」的深层界面。

use serde::{Deserialize, Serialize};

use crate::core::permission::{covers, Permission};
use crate::core::plugin::valid_plugin_id;
use crate::core::quick_input::QuickInputType;

/// 功能粒度
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FeatureKind {
    /// 一次性执行，无界面
    Action,
    /// 常驻卡片，可放到看板
    Widget,
    /// 完整界面，点开是独立窗口
    Module,
}

impl FeatureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FeatureKind::Action => "action",
            FeatureKind::Widget => "widget",
            FeatureKind::Module => "module",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "action" => Some(FeatureKind::Action),
            "widget" => Some(FeatureKind::Widget),
            "module" => Some(FeatureKind::Module),
            _ => None,
        }
    }

    /// 是否需要界面入口
    pub fn needs_entry(self) -> bool {
        matches!(self, FeatureKind::Widget | FeatureKind::Module)
    }
}

/// Widget 的默认尺寸（看板网格单位，1 单位 ≈ 1 个卡片格）
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct FeatureSize {
    pub w: u32,
    pub h: u32,
}

/// 一个功能声明
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    /// 插件内唯一 ID
    pub id: String,
    pub kind: FeatureKind,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub description: String,
    /// Widget / Module 的界面入口，或 headless action 的执行页面（相对插件目录的 HTML）
    #[serde(default)]
    pub entry: Option<String>,
    /// 无头动作：宿主创建隐藏 WebView 执行 `entry`，等待插件返回结果，
    /// 不打开可见窗口。仅普通插件的 `action` 可以声明。
    #[serde(default)]
    pub headless: bool,
    /// 该功能需要的权限（必须是插件已声明权限的子集）
    #[serde(default)]
    pub permissions: Vec<String>,
    /// 可从快捷面板接收的粘贴内容类型。
    ///
    /// 空数组表示不参与快捷面板的内容匹配。非空时功能必须同时声明
    /// `quick-input:read` 权限；宿主会按这里的类型过滤工具，并在取走输入时
    /// 再次校验，避免插件自行声明与实际接收范围不一致。
    #[serde(default)]
    pub quick_input: Vec<QuickInputType>,
    /// Widget 默认尺寸（缺省由看板决定）
    #[serde(default)]
    pub size: Option<FeatureSize>,
    /// 由**宿主**实现的功能（系统插件的内置能力）：逻辑不在插件页面里，因此不需要 `entry`。
    ///
    /// 只有系统插件可以声明它（普通插件声明会被剔除），见 [`validate_feature`] 的 `system` 参数。
    #[serde(default)]
    pub host: bool,
}

/// 插件**没有声明任何功能**时，宿主补的那一条打开插件动作。
///
/// 清单里 `features` 是可选的：不写，插件就只是一个独立窗口应用。
/// 但那样一来它在工具箱里会**彻底消失** —— 明明装好了，却在「这台机器有哪些能力」
/// 的目录里找不到，只能去插件页或快速启动器打开。所以宿主补一条动作：
///
/// - `kind: action` → 工具箱里的一条动作（点一下打开那个插件）
/// - `host: true` → 执行由宿主负责（打开窗口），不需要插件自己跑逻辑
///
/// **不变量**：非系统插件的 `host` 功能只可能是这一条 —— 清单里声明 `host`
/// 会被 [`validate_feature`]（`system = false`）剔除，所以执行侧
/// （`toolbox::run`）可以把「非系统插件 + host 动作」直接当成「打开插件窗口」。
pub fn open_plugin_action(plugin_name: &str, description: &str) -> Feature {
    Feature {
        id: "open".to_string(),
        kind: FeatureKind::Action,
        // 动作本身已经通过「打开 / 运行」按钮表达，条目名只需显示工具名。
        // "JSON 工具" 在启动器里统一简称为 "JSON"。
        name: plugin_name
            .strip_suffix(" 工具")
            .unwrap_or(plugin_name)
            .to_string(),
        icon: Some("🪟".to_string()),
        description: description.to_string(),
        entry: None,
        headless: false,
        permissions: Vec::new(),
        quick_input: Vec::new(),
        size: None,
        host: true,
    }
}

/// 校验单个功能是否合法；返回 Err(原因)。
///
/// `system` 表示「该功能来自系统插件」—— 只有它为真时才允许 `host: true`。
pub fn validate_feature(
    feature: &Feature,
    declared: &[String],
    system: bool,
) -> Result<(), String> {
    if !valid_plugin_id(&feature.id) {
        return Err(format!("非法功能 ID '{}'", feature.id));
    }
    if feature.name.trim().is_empty() {
        return Err(format!("功能 '{}' 缺少名称", feature.id));
    }
    if feature.host && !system {
        return Err(format!(
            "功能 '{}' 声明了 host，但只有系统插件可以由宿主实现功能",
            feature.id
        ));
    }
    if feature.host && feature.entry.is_some() {
        return Err(format!("功能 '{}' 由宿主实现，不应有 entry", feature.id));
    }
    if feature.host && !feature.quick_input.is_empty() {
        return Err(format!(
            "功能 '{}' 由宿主实现，不能声明快捷面板输入",
            feature.id
        ));
    }
    if feature.headless {
        if feature.kind != FeatureKind::Action {
            return Err(format!(
                "功能 '{}' 只有 action 可以声明 headless",
                feature.id
            ));
        }
        if feature.host {
            return Err(format!(
                "功能 '{}' 由宿主实现，不能声明 headless",
                feature.id
            ));
        }
    }
    if feature.kind == FeatureKind::Widget && !feature.quick_input.is_empty() {
        return Err(format!(
            "功能 '{}' 是 widget，当前没有可接收快捷面板输入的窗口",
            feature.id
        ));
    }
    for (index, kind) in feature.quick_input.iter().enumerate() {
        if feature.quick_input[..index].contains(kind) {
            return Err(format!("功能 '{}' 声明了重复的快捷输入类型", feature.id));
        }
    }
    if !feature.quick_input.is_empty() {
        let required = [Permission::QuickInputRead.as_str().to_string()];
        if !covers(&feature.permissions, &required) {
            return Err(format!(
                "功能 '{}' 声明了 quickInput，但 permissions 缺少 'quick-input:read'",
                feature.id
            ));
        }
    }
    match feature.kind {
        FeatureKind::Action => {
            if feature.entry.is_some() && !feature.headless {
                return Err(format!(
                    "功能 '{}' 是 action，不应有 entry（除非声明 headless）",
                    feature.id
                ));
            }
            if feature.headless {
                let entry = feature.entry.as_deref().unwrap_or("");
                if entry.trim().is_empty() {
                    return Err(format!("无头动作 '{}' 必须提供 entry", feature.id));
                }
                if entry.contains("..") || entry.starts_with('/') || entry.starts_with('\\') {
                    return Err(format!(
                        "功能 '{}' 的 entry 必须是插件目录内的相对路径",
                        feature.id
                    ));
                }
            }
        }
        // host 功能的界面（如果有）由宿主负责，不要求插件提供 entry
        FeatureKind::Widget | FeatureKind::Module if feature.host => {}
        FeatureKind::Widget | FeatureKind::Module => {
            let entry = feature.entry.as_deref().unwrap_or("");
            if entry.trim().is_empty() {
                return Err(format!(
                    "功能 '{}' 是 {}，必须提供 entry",
                    feature.id,
                    feature.kind.as_str()
                ));
            }
            if entry.contains("..") || entry.starts_with('/') || entry.starts_with('\\') {
                return Err(format!(
                    "功能 '{}' 的 entry 必须是插件目录内的相对路径",
                    feature.id
                ));
            }
        }
    }
    if !covers(declared, &feature.permissions) {
        return Err(format!("功能 '{}' 申请的权限超出插件声明范围", feature.id));
    }
    Ok(())
}

/// 清洗功能列表：剔除非法项与重复 ID（保持原顺序）
pub fn sanitize_features(features: &[Feature], declared: &[String], system: bool) -> Vec<Feature> {
    let mut out: Vec<Feature> = Vec::new();
    for f in features {
        if out.iter().any(|x| x.id == f.id) {
            eprintln!("[Kitova] 功能 ID 重复 '{}'，已跳过", f.id);
            continue;
        }
        match validate_feature(f, declared, system) {
            Ok(()) => out.push(f.clone()),
            Err(e) => eprintln!("[Kitova] 功能声明无效：{e}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn action(id: &str) -> Feature {
        Feature {
            id: id.into(),
            kind: FeatureKind::Action,
            name: "测试动作".into(),
            icon: None,
            description: String::new(),
            entry: None,
            headless: false,
            permissions: vec![],
            quick_input: vec![],
            size: None,
            host: false,
        }
    }

    fn widget(id: &str, entry: &str) -> Feature {
        Feature {
            id: id.into(),
            kind: FeatureKind::Widget,
            name: "测试组件".into(),
            icon: None,
            description: String::new(),
            entry: Some(entry.into()),
            headless: false,
            permissions: vec![],
            quick_input: vec![],
            size: Some(FeatureSize { w: 2, h: 1 }),
            host: false,
        }
    }

    #[test]
    fn kind_parses_and_roundtrips() {
        for k in [
            FeatureKind::Action,
            FeatureKind::Widget,
            FeatureKind::Module,
        ] {
            assert_eq!(FeatureKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(FeatureKind::parse("bogus"), None);
        assert!(!FeatureKind::Action.needs_entry());
        assert!(FeatureKind::Widget.needs_entry());
    }

    #[test]
    fn action_with_entry_is_rejected() {
        let mut f = action("a");
        f.entry = Some("index.html".into());
        assert!(validate_feature(&f, &[], false).is_err());
    }

    #[test]
    fn headless_action_requires_action_kind_and_safe_entry() {
        let mut f = action("run");
        f.headless = true;
        assert!(
            validate_feature(&f, &[], false).is_err(),
            "headless action 必须有 entry"
        );
        f.entry = Some("action.html".into());
        assert!(validate_feature(&f, &[], false).is_ok());

        f.entry = Some("../outside.html".into());
        assert!(validate_feature(&f, &[], false).is_err());

        let mut module = widget("w", "w/index.html");
        module.kind = FeatureKind::Module;
        module.headless = true;
        assert!(
            validate_feature(&module, &[], false).is_err(),
            "只有 action 可以 headless"
        );

        let mut host = action("host-action");
        host.headless = true;
        host.host = true;
        host.entry = Some("action.html".into());
        assert!(
            validate_feature(&host, &[], true).is_err(),
            "宿主实现的动作不能声明 headless"
        );
    }

    #[test]
    fn widget_requires_safe_entry() {
        assert!(validate_feature(&widget("w", "w/index.html"), &[], false).is_ok());
        assert!(validate_feature(&widget("w", ""), &[], false).is_err());
        assert!(validate_feature(&widget("w", "../evil.html"), &[], false).is_err());
        assert!(validate_feature(&widget("w", "/abs.html"), &[], false).is_err());
    }

    #[test]
    fn permissions_must_be_subset_of_declared() {
        let mut f = action("a");
        f.permissions = s(&["storage"]);
        assert!(validate_feature(&f, &s(&["storage"]), false).is_ok());
        assert!(validate_feature(&f, &s(&["clipboard:read"]), false).is_err());
    }

    #[test]
    fn quick_input_requires_permission_and_rejects_duplicates() {
        let mut f = action("quick");
        f.quick_input = vec![QuickInputType::Images, QuickInputType::Files];
        assert!(validate_feature(&f, &[], false).is_err());

        f.permissions = s(&["quick-input:read"]);
        assert!(validate_feature(&f, &s(&["quick-input:read"]), false).is_ok());

        f.quick_input.push(QuickInputType::Images);
        assert!(validate_feature(&f, &s(&["quick-input:read"]), false).is_err());
    }

    // ---------- host 功能（系统插件专用） ----------

    /// host 功能由宿主实现，不需要 entry —— 否则系统插件没法把内置能力声明成组件
    #[test]
    fn host_feature_needs_no_entry_for_system_plugin() {
        let mut w = widget("timer", "");
        w.entry = None;
        w.host = true;
        assert!(validate_feature(&w, &[], true).is_ok());
    }

    /// host 是系统插件特权：普通插件声明它会被剔除，避免冒充宿主实现
    #[test]
    fn host_feature_is_rejected_for_normal_plugins() {
        let mut w = widget("timer", "");
        w.entry = None;
        w.host = true;
        assert!(validate_feature(&w, &[], false).is_err());
    }

    /// 已经由宿主实现的入口，再声明 entry 属于自相矛盾（页面写了也不会被加载）
    #[test]
    fn host_feature_must_not_declare_entry() {
        let mut w = widget("timer", "widgets/timer.html");
        w.host = true;
        assert!(validate_feature(&w, &[], true).is_err());
        // action 本来就禁止 entry，host 不改变这一点
        let mut a = action("pin");
        a.host = true;
        a.entry = Some("index.html".into());
        assert!(validate_feature(&a, &[], true).is_err());
    }

    #[test]
    fn sanitize_drops_invalid_and_duplicates() {
        let declared = s(&["storage"]);
        let list = vec![
            action("ok"),
            action("ok"),                   // 重复
            action("Bad"),                  // 非法 ID
            widget("w", "../evil.html"),    // entry 越界
            widget("good", "w/index.html"), // 合法
        ];
        let out = sanitize_features(&list, &declared, false);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].id, "ok");
        assert_eq!(out[1].id, "good");
    }

    /// 普通插件声明 host 的项被剔除后，其余合法项仍应保留（不清空整份清单）
    #[test]
    fn sanitize_keeps_valid_features_when_host_item_is_dropped() {
        let mut fake = widget("fake-host", "");
        fake.entry = None;
        fake.host = true;
        let list = vec![fake, widget("real", "w/index.html")];
        let out = sanitize_features(&list, &[], false);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "real");
    }

    // ---------- 宿主补的「打开插件」动作 ----------

    /// 它必须是 **action + host**：action 才能上看板，host 才不需要插件页面
    #[test]
    fn open_plugin_action_is_a_board_placeable_host_action() {
        let f = open_plugin_action("密码生成器", "生成强密码");
        assert_eq!(f.id, "open");
        assert_eq!(f.kind, FeatureKind::Action);
        assert!(f.host, "宿主负责打开窗口，不需要插件自己跑逻辑");
        assert!(f.entry.is_none(), "action 不应有 entry");
        assert!(f.permissions.is_empty(), "打开自己的窗口不需要额外权限");
        assert_eq!(f.name, "密码生成器", "条目名直接使用插件显示名");
        assert_eq!(f.description, "生成强密码");

        // 它是宿主在清洗**之后**注入的，不走清单校验；反过来，
        // 清单里声明同样一条必须被拒 —— 否则插件能自己伪造「由宿主执行」的功能
        assert!(
            validate_feature(&f, &[], false).is_err(),
            "清单里声明 host 必须被拒（防伪造）"
        );
        assert!(
            validate_feature(&f, &[], true).is_ok(),
            "host 在系统插件里是合法声明"
        );

        assert_eq!(
            open_plugin_action("JSON 工具", "格式化 JSON").name,
            "JSON",
            "工具后缀由交互按钮表达，不在启动器条目里重复"
        );
    }
}
