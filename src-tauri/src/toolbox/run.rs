//! 功能执行：把工具箱里的一个功能「跑起来」。
//!
//! 三种粒度的执行方式：
//! - `action`：一次性执行。**系统插件的动作**由宿主注册表直接执行；
//!   **普通插件的动作**打开（或聚焦）插件窗口并通知它跑哪个功能。
//! - `module`：完整界面，复用插件窗口机制（`plugin://` 协议）打开独立窗口。
//! - `widget`：常驻卡片，需要一块看板承载。当前只允许宿主已经实现的
//!   `clipboard-history`，其余如实报错。
//!
//! 执行前还会检查该功能是否仍在工具箱里（插件页可以把它关掉）：关掉的功能点不动，
//! 并提示去哪儿恢复。
//!
//! 执行结果统一返回给用户看的一句话（成功或失败原因），由前端弹 toast。

use tauri::{AppHandle, Manager, Runtime};

use super::FeatureRef;
use crate::core::feature::FeatureKind;
use crate::core::plugin::{is_authorized, PluginMeta};
use crate::registry::PluginRegistry;

/// 被用户移出工具箱的功能不允许执行 —— 否则「关掉」只是眼不见为净
fn ensure_enabled(disabled: &[String], feature_id: &str, name: &str) -> Result<(), String> {
    if disabled.iter().any(|d| d == feature_id) {
        return Err(format!(
            "「{name}」已从工具箱移出（未启用）—— 到「插件」页它的「功能」列表里重新开启"
        ));
    }
    Ok(())
}

/// 组件的统一提示：没有看板就无处安放，别让用户以为按钮坏了
fn widget_without_board(name: &str) -> String {
    format!("「{name}」是常驻组件，当前版本还没有看板可以承载它")
}

/// 常驻组件（widget）当前能不能直接执行。
fn widget_action(key: &str, name: &str) -> Result<(), String> {
    if super::host_tools::is_implemented(key) {
        Ok(())
    } else {
        Err(widget_without_board(name))
    }
}

/// 执行系统插件的功能（宿主实现）。
fn run_system_feature<R: Runtime>(
    app: &AppHandle<R>,
    plugin: &PluginMeta,
    feature_id: &str,
) -> Result<String, String> {
    let feature = plugin
        .features
        .iter()
        .find(|f| f.id == feature_id)
        .ok_or_else(|| {
            // 功能被改名 / 移除后，旧的身份就悬空了 ——
            // 与其报一句「没有功能」，不如直接告诉用户怎么恢复
            format!("系统工具里已没有「{feature_id}」这个功能（可能已改名或移除）")
        })?;
    ensure_enabled(&plugin.disabled_features, &feature.id, &feature.name)?;
    if feature.kind == FeatureKind::Widget {
        widget_action(&feature.id, &feature.name)?;
    }
    super::host_tools::run(app, &feature.id)
}

/// 执行一个功能。`source` 的语义与工具箱目录里的条目一一对应。
///
/// 对 `Runtime` 泛型：热键服务的回调拿到的是 `AppHandle<R>`，
/// 而它们要走的就是这条路径（与工具箱的「执行」按钮同一套分派）。
pub fn run<R: Runtime>(app: &AppHandle<R>, source: &FeatureRef) -> Result<String, String> {
    run_with_input(app, source, None)
}

/// 执行功能，并可选绑定快捷面板的一次性粘贴输入。
pub fn run_with_input<R: Runtime>(
    app: &AppHandle<R>,
    source: &FeatureRef,
    quick_input_id: Option<&str>,
) -> Result<String, String> {
    let FeatureRef {
        plugin_id,
        feature_id,
    } = source;

    // 系统插件的实现本来就在宿主里：即使它的目录缺失
    // （物化失败 / 被删掉还没重启），宿主自带的能力也照常可用，
    // 而不是变成一句「未找到插件 'system'」
    if plugin_id == crate::system_plugin::SYSTEM_PLUGIN_ID {
        if quick_input_id.is_some() {
            return Err("系统工具不能读取快捷面板粘贴内容".to_string());
        }
        return match app.state::<PluginRegistry>().get(plugin_id) {
            Some(plugin) if plugin.system => run_system_feature(app, &plugin, feature_id),
            // 插件目录都没了，只能从偏好文件里读它的启用状态
            _ => {
                let disabled = crate::store::toolbox::load(app).disabled_of(plugin_id);
                ensure_enabled(&disabled, feature_id, feature_id)?;
                if !super::host_tools::is_implemented(feature_id) {
                    return Err(format!("内置功能 '{feature_id}' 没有可执行的宿主实现"));
                }
                super::host_tools::run(app, feature_id)
            }
        };
    }

    let plugin = app
        .state::<PluginRegistry>()
        .get(plugin_id)
        .ok_or_else(|| format!("未找到插件 '{plugin_id}'（请确认插件目录）"))?;
    // 静态功能优先；找不到时按「动态入口 ID」解析到它指向的静态功能。
    let (feature, dynamic_entry) = match plugin.features.iter().find(|f| &f.id == feature_id) {
        Some(feature) => (feature.clone(), None),
        None => {
            let entry = app
                .state::<crate::dynamic_features::DynamicFeatureStore>()
                .lookup(plugin_id, feature_id)
                .ok_or_else(|| format!("插件 '{plugin_id}' 没有功能 '{feature_id}'"))?;
            let target = plugin
                .features
                .iter()
                .find(|f| f.id == entry.feature_id)
                .ok_or_else(|| {
                    format!(
                        "动态入口 '{feature_id}' 指向的功能 '{}' 不存在",
                        entry.feature_id
                    )
                })?
                .clone();
            (target, Some(entry))
        }
    };
    if dynamic_entry.is_none() {
        ensure_enabled(&plugin.disabled_features, &feature.id, &feature.name)?;
    }

    // 必须先完成所有可能失败的清单 / 授权校验，再绑定一次性输入；否则一个
    // 未授权或已停用的插件会让输入状态进入 bind，却永远没有窗口来 take。
    if !plugin.system && crate::store::plugin_state::is_disabled(app, plugin_id) {
        return Err(format!("插件 '{plugin_id}' 已停用，请先在插件页启用"));
    }
    if !is_authorized(&plugin) {
        return Err(format!(
            "插件 '{plugin_id}' 未授权或权限已变更，请先在插件面板中授权"
        ));
    }
    if quick_input_id.is_some() && feature.quick_input.is_empty() {
        return Err(format!(
            "「{}」没有在清单中声明 quickInput，不能接收快捷面板内容",
            feature.name
        ));
    }

    let bind_quick_input = || -> Result<(), String> {
        if let Some(input_id) = quick_input_id {
            app.state::<crate::quick_input::QuickInputStore>().bind(
                input_id,
                plugin_id,
                &feature.id,
                &feature.quick_input,
            )?;
        }
        Ok(())
    };
    let rollback_quick_input = || {
        if let Some(input_id) = quick_input_id {
            app.state::<crate::quick_input::QuickInputStore>().unbind(
                input_id,
                plugin_id,
                &feature.id,
            );
        }
    };

    match feature.kind {
        // Module：点开是独立窗口，复用插件窗口机制
        FeatureKind::Module => {
            bind_quick_input()?;
            let entry = feature.entry.as_deref().unwrap_or(&plugin.entry);
            let opened = crate::plugin_window::open_plugin_window_for_module(
                app,
                plugin_id,
                &feature.id,
                entry,
                quick_input_id,
            );
            if let Err(error) = opened {
                rollback_quick_input();
                return Err(error);
            }
            Ok(format!("已打开「{}」", feature.name))
        }
        // Widget 没有宿主窗口可打开，不能先绑定输入。
        FeatureKind::Widget => Err(widget_without_board(&feature.name)),
        // 无头动作：宿主创建隐藏 WebView，等插件页面回传结果，不打开可见窗口。
        FeatureKind::Action if feature.headless => {
            bind_quick_input()?;
            let dynamic_id = dynamic_entry.as_ref().map(|entry| entry.id.as_str());
            let result =
                crate::headless_action::run(app, &plugin, &feature, quick_input_id, dynamic_id);
            if result.is_err() {
                rollback_quick_input();
            }
            result
        }
        // 宿主补的打开插件动作（见 `core::feature::open_plugin_action`）：
        // 它不需要插件自己跑逻辑，直接把窗口打开 ——
        // 普通插件声明 host 会在清洗时被剔除，所以这里不会误放行插件的 host 动作
        FeatureKind::Action if feature.host => {
            bind_quick_input()?;
            let opened = crate::plugin_window::open_plugin_window(app, plugin_id);
            if let Err(error) = opened {
                rollback_quick_input();
                return Err(error);
            }
            Ok(format!("已打开「{}」", plugin.name))
        }
        FeatureKind::Action => {
            // 插件动作：打开（或聚焦）它的窗口并告知要跑哪个功能。
            // 窗口已开着时不会重新加载，插件页面里的状态不丢。
            bind_quick_input()?;
            let opened = crate::plugin_window::open_plugin_window_with_action(
                app,
                plugin_id,
                Some(&feature.id),
                quick_input_id,
            );
            if let Err(error) = opened {
                rollback_quick_input();
                return Err(error);
            }
            Ok(format!("已执行「{}」", feature.name))
        }
    }
}

// ---------------- Tauri commands ----------------

/// 执行一个功能（工具箱的「执行」按钮 / 命令面板）
///
/// **必须声明为 async 命令**：`run` 里有些分支要创建窗口（插件 `module`、
/// 宿主补的打开插件动作）。Tauri 的非 async 命令在主线程执行，而创建窗口
/// 需要主线程处理事件循环 → 在同步命令里建窗口会自己等自己，造成**整个界面卡死**。
/// 这里用 `spawn_blocking` 把执行挪到工作线程，与 `plugin_manager::open_plugin` 同一套路。
#[tauri::command]
pub async fn run_feature(
    app: AppHandle,
    source: FeatureRef,
    quick_input_id: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_with_input(&app, &source, quick_input_id.as_deref())
    })
    .await
    .map_err(|e| format!("任务调度失败: {e}"))?
}

/// 当前还活着的「已隐藏窗口」（工具箱据此渲染唤回入口）
#[tauri::command]
pub fn hidden_windows() -> Vec<super::hidden::HiddenWindow> {
    super::hidden::list()
}

/// 按句柄唤回指定窗口（列表里的「唤回」按钮）
///
/// 与 `restore-window` 动作的区别：那个只知道「最近一个」，
/// 这个由用户在列表里挑，所以能救回更早隐藏的。
#[tauri::command]
pub fn restore_hidden_window(hwnd: i64) -> Result<String, String> {
    let entry = super::hidden::find(hwnd).ok_or_else(|| "这条记录已经失效".to_string())?;
    if let Err(e) = crate::platform::win32::show_window(entry.hwnd as isize) {
        // 窗口已关闭 / 句柄被回收：这条记录再点也不会成功，留着只会让用户反复试
        if !super::hidden::alive(&entry) {
            let _ = super::hidden::forget(hwnd);
        }
        return Err(e);
    }
    super::hidden::forget(hwnd)?;
    Ok(super::hidden::restored_message(&entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_builtin_key_is_rejected_by_registry() {
        assert!(!super::super::host_tools::is_implemented("nope"));
    }

    /// 组件类功能需要看板承载，当前版本应给出可理解的说明而不是「没有动作」
    #[test]
    fn widget_without_board_explains_itself() {
        let msg = widget_without_board("计时器");
        assert!(msg.contains("计时器"), "提示应带上功能名：{msg}");
        assert!(msg.contains("看板"), "应说明缺的是看板：{msg}");
    }

    #[test]
    fn disabled_feature_is_blocked_with_recovery_hint() {
        let disabled = vec!["timer".to_string()];
        assert!(ensure_enabled(&disabled, "quick-note", "速记").is_ok());

        let err = ensure_enabled(&disabled, "timer", "计时器").unwrap_err();
        assert!(err.contains("计时器"), "错误信息应带上功能名：{err}");
        assert!(err.contains("插件"), "应告诉用户去哪儿恢复：{err}");
    }

    #[test]
    fn nothing_is_disabled_by_default() {
        assert!(ensure_enabled(&[], "timer", "计时器").is_ok());
    }

    /// 系统插件声明的功能必须与宿主注册表一一对应：
    /// 少一个 → 用户看不到；多一个 → 点了会报没有实现。
    #[test]
    fn system_manifest_matches_host_tool_registry() {
        let declared: Vec<String> = crate::system_plugin::embedded_features()
            .into_iter()
            .map(|f| f.id)
            .collect();
        let implemented: Vec<&str> = super::super::host_tools::ids().collect();
        assert_eq!(
            declared, implemented,
            "系统插件清单的功能必须与 host_tools::HOST_TOOLS 完全一致（含顺序）"
        );
        assert_eq!(
            crate::system_plugin::BUILTIN_FEATURE_COUNT,
            implemented.len()
        );
    }

    /// 动作类功能必须有对应的宿主实现分支，否则工具箱里的「执行」是空按钮
    #[test]
    fn action_features_are_implemented_by_host() {
        let actions: Vec<String> = crate::system_plugin::embedded_features()
            .into_iter()
            .filter(|f| f.kind == FeatureKind::Action)
            .map(|f| f.id)
            .collect();
        assert!(!actions.is_empty(), "系统插件应至少提供一个动作");
        for key in actions {
            assert!(
                super::super::host_tools::is_implemented(&key),
                "动作 '{key}' 没有宿主实现"
            );
        }
    }

    #[test]
    fn clipboard_widget_is_executable() {
        assert!(widget_action(super::super::builtin::CLIPBOARD_HISTORY, "剪贴板历史").is_ok());
    }

    #[test]
    fn unimplemented_widgets_still_need_a_board() {
        let (key, name) = ("future-widget", "未来组件");
        let err = widget_action(key, name).unwrap_err();
        assert!(err.contains(name), "'{key}' 的提示应带上功能名：{err}");
        assert!(err.contains("看板"), "'{key}' 应说明缺的是看板：{err}");
    }
}
