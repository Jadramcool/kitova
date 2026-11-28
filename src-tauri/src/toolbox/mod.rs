//! 工具箱：这台机器上有哪些功能、由谁提供、现在能不能用、点一下会发生什么。
//!
//! 这部分原先挂在 `dashboard` 模块下（看板时代）。看板已移除，但「目录 + 执行 +
//! 启停」本身与看板无关 —— 工具箱视图与命令面板都要用，所以独立成模块。
//!
//! 模块边界：
//! - `catalog`：全部已声明功能 + 用户的启用 / 授权状态（纯查询，无副作用）
//! - `run`：执行一个功能（副作用只落在插件窗口与 Win32 窗口上）
//! - `prefs`：把功能放进 / 移出工具箱（偏好文件与注册表必须一起改，故单独一座）
//! - `builtin`：宿主功能 ID 常量
//! - `host_tools`：宿主功能 ID → 执行函数的注册表
//! - `clipboard_window`：剪贴板历史的窗口生命周期

pub mod builtin;
pub mod catalog;
pub mod clipboard_window;
pub mod hidden;
pub mod host_tools;
pub mod prefs;
pub mod run;

use serde::{Deserialize, Serialize};

/// 一个功能在宿主里的稳定身份（前端、命令参数、日志共用同一套标识）。
///
/// 它曾经是看板布局里的 `PlacementSource`，带一个 `Builtin` 分支表示「宿主自带的
/// 旧写法」；内置能力现在归属系统插件（`plugin:system:*`），那个分支已无使用者。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureRef {
    pub plugin_id: String,
    pub feature_id: String,
}

impl FeatureRef {
    pub fn new(plugin_id: impl Into<String>, feature_id: impl Into<String>) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            feature_id: feature_id.into(),
        }
    }

    /// 稳定标识：`plugin:<插件ID>:<功能ID>`（列表的 UI key、日志定位都靠它）。
    pub fn as_key(&self) -> String {
        format!("plugin:{}:{}", self.plugin_id, self.feature_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_plugin_scoped_even_for_system_features() {
        assert_eq!(
            FeatureRef::new(crate::system_plugin::SYSTEM_PLUGIN_ID, "timer").as_key(),
            "plugin:system:timer"
        );
        // 不同插件的同名功能不能撞 key
        assert_ne!(
            FeatureRef::new("a", "run").as_key(),
            FeatureRef::new("b", "run").as_key()
        );
    }

    /// 前后端共用这个结构：字段名走 camelCase，重命名字段时前端会编译期报错
    #[test]
    fn serializes_as_camel_case_round_trip() {
        let json = serde_json::to_string(&FeatureRef::new("system", "timer")).unwrap();
        assert_eq!(json, r#"{"pluginId":"system","featureId":"timer"}"#);
        let back: FeatureRef = serde_json::from_str(&json).unwrap();
        assert_eq!(back, FeatureRef::new("system", "timer"));
    }
}
