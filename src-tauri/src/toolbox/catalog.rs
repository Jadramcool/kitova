//! 工具箱目录：把注册表里的插件功能汇总成一份列表，供「工具箱」视图与命令面板展示。
//!
//! 注意这里**只有一个来源：插件**。宿主自带的能力（置顶 / 隐藏窗口、剪贴板历史、
//! 计时器…）不是一张与插件并列的硬编码表 —— 它们由系统插件
//! （`crate::system_plugin`）声明，所以工具箱里每一项都能回答「它属于谁」。
//!
//! 返回的是**全部已声明功能**，每项带 `enabled`（用户是否把它留在工具箱里）：
//! 工具箱视图只列 `enabled` 的，并在页脚提示「还有 N 个功能未启用」。
//!
//! 过滤放在视图层而不是这里：目录是「机器上有什么」的事实，各视图要的口径不同。

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::FeatureRef;
use crate::core::feature::{Feature, FeatureKind};
use crate::core::plugin::PluginMeta;
use crate::core::quick_input::QuickInputType;
use crate::dynamic_features::{DynamicFeature, DynamicFeatureStore};
use crate::registry::PluginRegistry;

/// 工具箱里的一项
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// 稳定标识：`plugin:<插件ID>:<功能ID>`
    pub key: String,
    pub source: FeatureRef,
    pub name: String,
    pub icon: Option<String>,
    pub description: String,
    /// `action` | `widget` | `module`
    pub kind: String,
    /// 来源分类（插件名 —— 宿主自带的系统插件叫「系统工具」）
    pub origin: String,
    /// 是否来自系统插件（宿主自带、免授权）；界面据此把它排在前面并打标
    pub system: bool,
    /// 用户是否把这个功能留在工具箱里（插件页「功能」开关；缺省 = 启用）
    pub enabled: bool,
    /// 提供它的插件是否**已授权并启用**（系统插件恒为 true）。
    ///
    /// 未授权插件的功能照旧返回，但不列进工具箱 —— 列出来也点不动
    /// （执行时会被授权门禁挡下），只增加噪音。
    pub authorized: bool,
    /// widget / module 的界面入口（相对插件目录）；action 恒为 None。
    ///
    /// 只传清单里声明并经 `validate_feature` 校验过的安全相对路径。
    pub entry: Option<String>,
    /// 这个**功能本身**申请的能力（清单 feature 上的 `permissions`）。
    ///
    /// 与插件级权限分开：插件可能整体要一堆能力，而某一项功能只碰其中一样。
    /// 卡片上直接摊开「它会碰什么」，用户挑功能时不必先去插件页打听。
    pub permissions: Vec<String>,
    /// 此功能可从快捷面板接收的内容类型；空数组表示不参与粘贴匹配。
    pub quick_input: Vec<QuickInputType>,
    /// 由宿主实现（系统插件 `host: true` 的动作 / 组件），还是插件页面自己实现。
    ///
    /// 界面上要能区分「点一下宿主替你做」与「打开一个插件页面」：
    /// 后者出问题时责任与日志都在插件侧，说明方式完全不同。
    pub host: bool,
    /// 提供它的插件版本（卡片标一行来源版本，便于报「我这是 0.1.0」）
    pub plugin_version: String,
    /// 卡片上是否应该出现「执行 / 打开」按钮。
    ///
    /// `action` / `module` 恒为 true。`widget` 默认只是看板卡片（点了只能说
    /// 「当前版本还没有看板」），所以只有宿主**已经实现**的内置组件才能拿到
    /// 按钮 —— 目前是剪贴板历史。判断放在这里而不是前端，是为了让「有没有
    /// 执行路径」与 `run_feature` 的实际分派表共用同一个事实源。
    pub runnable: bool,
}

/// 列出全部已声明功能（含 Action / Widget / Module），标明各自的启用状态。
///
/// 三类都在这里出现，是因为工具箱的职责是**完全目录**：用户要能看到
/// 「这台机器上到底有哪些能力」。
#[tauri::command]
pub fn toolbox_catalog(app: AppHandle) -> Result<Vec<CatalogEntry>, String> {
    // 用 list_valid()：加载失败的草稿项没有清单，不该出现在工具箱里
    let registry = app.state::<PluginRegistry>();
    let plugins = registry.list_valid();
    let disabled_plugins = crate::store::plugin_state::disabled_ids(&app);

    let mut out: Vec<CatalogEntry> = Vec::new();
    let mut system_loaded = false;

    for plugin in &plugins {
        if !plugin.system && disabled_plugins.iter().any(|id| id == &plugin.id) {
            continue;
        }
        system_loaded |= plugin.system;
        out.extend(entries_of(plugin));
        let dynamic = app.state::<DynamicFeatureStore>().list(&plugin.id);
        out.extend(dynamic_entries_of(plugin, &dynamic));
    }

    // 系统插件没加载出来（物化失败 / 目录被删且尚未重启）时用内嵌清单兜底，
    // 否则「置顶窗口」这类宿主能力会从工具箱里凭空消失。
    // 身份仍写成 plugin:system:*，与正常路径一致 —— 执行侧
    // （`crate::toolbox::run`）对系统插件有同样的兜底。
    if !system_loaded {
        eprintln!("[Kitova] 系统插件未加载，工具箱改用内嵌清单兜底");
        let (name, version) = match crate::system_plugin::embedded_manifest() {
            Ok(m) => (m.name, m.version),
            Err(_) => ("系统工具".to_string(), String::new()),
        };
        let disabled = prefs_disabled_of(&app, crate::system_plugin::SYSTEM_PLUGIN_ID);
        for f in crate::system_plugin::embedded_features() {
            out.push(entry_for(
                name.clone(),
                crate::system_plugin::SYSTEM_PLUGIN_ID.to_string(),
                version.clone(),
                true,
                &f,
                !disabled.iter().any(|d| d == &f.id),
                // 系统插件由宿主提供，免授权
                true,
            ));
        }
    }

    Ok(out)
}

/// 一个插件的全部条目（启用 / 授权状态都是「用户状态」，不是清单内容）
fn entries_of(plugin: &PluginMeta) -> Vec<CatalogEntry> {
    let authorized = crate::core::plugin::is_authorized(plugin);
    plugin
        .features
        .iter()
        .map(|f| {
            let enabled = !plugin.disabled_features.iter().any(|d| d == &f.id);
            entry_for(
                plugin.name.clone(),
                plugin.id.clone(),
                plugin.version.clone(),
                plugin.system,
                f,
                enabled,
                authorized,
            )
        })
        .collect()
}

/// 插件运行时注册的动态入口（如场景切换的模式）。
fn dynamic_entries_of(plugin: &PluginMeta, entries: &[DynamicFeature]) -> Vec<CatalogEntry> {
    let authorized = crate::core::plugin::is_authorized(plugin);
    entries
        .iter()
        .filter_map(|entry| {
            let target = plugin.features.iter().find(|f| f.id == entry.feature_id)?;
            let source = FeatureRef::new(plugin.id.clone(), entry.id.clone());
            let runnable = matches!(target.kind, FeatureKind::Action | FeatureKind::Module);
            let key = source.as_key();
            Some(CatalogEntry {
                key,
                source,
                name: entry.name.clone(),
                icon: entry
                    .icon
                    .clone()
                    .or_else(|| target.icon.clone())
                    .or_else(|| Some("\u{e7c4}".into())),
                description: if entry.description.trim().is_empty() {
                    target.description.clone()
                } else {
                    entry.description.clone()
                },
                kind: target.kind.as_str().to_string(),
                origin: plugin.name.clone(),
                system: plugin.system,
                enabled: true,
                authorized,
                entry: target.entry.clone(),
                permissions: target.permissions.clone(),
                quick_input: target.quick_input.clone(),
                host: false,
                plugin_version: plugin.version.clone(),
                runnable,
            })
        })
        .collect()
}

fn prefs_disabled_of(app: &AppHandle, plugin_id: &str) -> Vec<String> {
    crate::store::toolbox::load(app).disabled_of(plugin_id)
}

/// 把一个功能声明转成工具箱条目（插件功能与兜底路径共用）
fn entry_for(
    origin: String,
    plugin_id: String,
    plugin_version: String,
    system: bool,
    f: &Feature,
    enabled: bool,
    authorized: bool,
) -> CatalogEntry {
    let source = FeatureRef::new(plugin_id, f.id.clone());
    let key = source.as_key();
    // action / module 点一下就有结果；widget 只有宿主真正实现了执行路径
    // （`host_tools::HOST_TOOLS`，与 `run_feature` 分派表同源）才给按钮。
    let runnable = match f.kind {
        FeatureKind::Action | FeatureKind::Module => true,
        FeatureKind::Widget => f.host && crate::toolbox::host_tools::is_implemented(&f.id),
    };
    CatalogEntry {
        key,
        source,
        name: f.name.clone(),
        // 缺省图标：给一个**系统图标字体码位**（U+E7C4 = 工具箱），
        // 而不是 emoji —— 前端 `.ico` 统一按图标字体渲染，混用 emoji 会掉出尺寸体系
        icon: f.icon.clone().or_else(|| Some("\u{e7c4}".into())),
        description: f.description.clone(),
        kind: f.kind.as_str().to_string(),
        origin,
        system,
        enabled,
        authorized,
        entry: f.entry.clone(),
        permissions: f.permissions.clone(),
        quick_input: f.quick_input.clone(),
        host: f.host,
        plugin_version,
        runnable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::feature::FeatureKind;

    fn feature(id: &str, kind: FeatureKind) -> Feature {
        Feature {
            id: id.into(),
            kind,
            name: format!("功能 {id}"),
            icon: None,
            description: String::new(),
            entry: None,
            headless: false,
            permissions: Vec::new(),
            quick_input: Vec::new(),
            size: None,
            host: true,
        }
    }

    fn plugin(disabled: &[&str]) -> PluginMeta {
        PluginMeta {
            id: "system".into(),
            name: "系统工具".into(),
            version: "0.1.0".into(),
            description: String::new(),
            api_version: crate::core::plugin::PLUGIN_API_VERSION,
            min_host_version: None,
            entry: "index.html".into(),
            launcher_provider: None,
            dynamic_features: None,
            hotkey: None,
            dir: std::path::PathBuf::new(),
            permissions: Vec::new(),
            granted: Vec::new(),
            native: None,
            window: None,
            features: vec![
                feature("timer", FeatureKind::Module),
                feature("quick-note", FeatureKind::Module),
            ],
            dev: false,
            system: true,
            disabled_features: disabled.iter().map(|s| s.to_string()).collect(),
            load_error: None,
        }
    }

    /// 普通插件（未授权）：permissions 非空但 granted 为空
    fn unauthorized_plugin() -> PluginMeta {
        PluginMeta {
            id: "hello".into(),
            name: "Hello 插件".into(),
            version: "0.1.0".into(),
            description: String::new(),
            api_version: crate::core::plugin::PLUGIN_API_VERSION,
            min_host_version: None,
            entry: "index.html".into(),
            launcher_provider: None,
            dynamic_features: None,
            hotkey: None,
            dir: std::path::PathBuf::new(),
            permissions: vec!["storage".to_string()],
            granted: Vec::new(),
            native: None,
            window: None,
            features: vec![feature("open", FeatureKind::Action)],
            dev: false,
            system: false,
            disabled_features: Vec::new(),
            load_error: None,
        }
    }

    #[test]
    fn entry_key_is_plugin_scoped_for_system_features_too() {
        let e = entry_for(
            "系统工具".into(),
            crate::system_plugin::SYSTEM_PLUGIN_ID.into(),
            "0.1.0".into(),
            true,
            &feature("timer", FeatureKind::Widget),
            true,
            true,
        );
        assert_eq!(e.key, "plugin:system:timer");
        assert_eq!(e.source, FeatureRef::new("system", "timer"));
        assert_eq!(e.origin, "系统工具");
        assert!(e.system);
        assert!(e.enabled);
        assert!(e.authorized);
        // 没给图标的项要有兜底图标，否则界面出现空位
        assert_eq!(e.icon.as_deref(), Some("\u{e7c4}"));
    }

    /// 卡片要摊开「它会碰什么」与「谁来实现」：这三项必须从清单一字不改地穿过目录
    #[test]
    fn entry_carries_feature_permissions_host_flag_and_plugin_version() {
        let mut f = feature("clip", FeatureKind::Action);
        f.permissions = vec!["clipboard:read".into()];
        f.host = false;
        let e = entry_for(
            "Hello 插件".into(),
            "hello".into(),
            "1.2.3".into(),
            false,
            &f,
            true,
            true,
        );
        assert_eq!(e.permissions, vec!["clipboard:read".to_string()]);
        assert!(!e.host, "host:false = 由插件页面自己实现");
        assert_eq!(e.plugin_version, "1.2.3");
    }

    /// 未授权插件的功能仍然返回，但 `authorized` 为 false ——
    /// 工具箱据此不列它：列出来也点不动，只是噪音
    #[test]
    fn unauthorized_plugin_features_are_returned_but_flagged() {
        let entries = entries_of(&unauthorized_plugin());
        assert_eq!(entries.len(), 1);
        assert!(!entries[0].authorized);
        assert!(entries[0].enabled, "授权与「放进工具箱」是两件事");
        // 系统插件免授权
        assert!(entries_of(&plugin(&[])).iter().all(|e| e.authorized));
    }

    /// 用户关掉的功能仍然会返回，但 `enabled` 为 false
    #[test]
    fn disabled_features_are_returned_but_flagged() {
        let entries = entries_of(&plugin(&["timer"]));
        assert_eq!(entries.len(), 2, "停用不等于从目录里消失");
        let timer = entries
            .iter()
            .find(|e| e.key == "plugin:system:timer")
            .unwrap();
        let quick_note = entries
            .iter()
            .find(|e| e.key == "plugin:system:quick-note")
            .unwrap();
        assert!(!timer.enabled);
        assert!(quick_note.enabled, "缺省 = 启用");
    }

    /// 目录里每一项都带得走执行所需的身份（前端只把 `source` 原样传回来）
    #[test]
    fn every_entry_carries_a_usable_source() {
        for e in entries_of(&plugin(&[])) {
            assert_eq!(e.source.as_key(), e.key);
            assert!(!e.source.plugin_id.is_empty());
            assert!(!e.source.feature_id.is_empty());
        }
    }

    /// 卡片按钮只给「点了真能跑」的功能：action / module 恒有；
    /// widget 只有宿主已经实现的组件（目前是剪贴板历史）才有；
    /// 系统信息已升级为 module，因此按 module 的常态规则可执行。
    #[test]
    fn runnable_marks_only_features_with_an_execution_path() {
        let action = entry_for(
            "p".into(),
            "p".into(),
            "1".into(),
            false,
            &feature("a", FeatureKind::Action),
            true,
            true,
        );
        assert!(action.runnable);

        let module = entry_for(
            "p".into(),
            "p".into(),
            "1".into(),
            false,
            &feature("m", FeatureKind::Module),
            true,
            true,
        );
        assert!(module.runnable);

        let implemented = entry_for(
            "系统工具".into(),
            crate::system_plugin::SYSTEM_PLUGIN_ID.into(),
            "0.2.0".into(),
            true,
            &feature(
                crate::toolbox::builtin::CLIPBOARD_HISTORY,
                FeatureKind::Widget,
            ),
            true,
            true,
        );
        assert!(implemented.runnable, "宿主已实现的组件应该有「打开」按钮");

        let future_widget = entry_for(
            "系统工具".into(),
            crate::system_plugin::SYSTEM_PLUGIN_ID.into(),
            "0.2.0".into(),
            true,
            &feature("future-widget", FeatureKind::Widget),
            true,
            true,
        );
        assert!(!future_widget.runnable, "没有看板的组件不给按钮");

        // 插件页面自己实现的同名 widget 不走宿主执行路径，也不该给按钮
        let mut plugin_widget = feature(
            crate::toolbox::builtin::CLIPBOARD_HISTORY,
            FeatureKind::Widget,
        );
        plugin_widget.host = false;
        let plugin_entry = entry_for(
            "Hello 插件".into(),
            "hello".into(),
            "1".into(),
            false,
            &plugin_widget,
            true,
            true,
        );
        assert!(!plugin_entry.runnable);
    }
}
