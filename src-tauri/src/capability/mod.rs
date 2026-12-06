//! 能力层：插件可调用的宿主能力。
//!
//! **唯一鉴权入口**。所有能力入口都必须：
//! 1. 先经 [`PluginContext::from_window`] 从窗口 label 推导插件身份（无法伪造他人身份）
//! 2. 再经 [`PluginContext::require`] 校验「插件存在 → 已授权 → 拥有该权限」
//! 3. 最后才执行实际操作
//!
//! 这样新增能力时不会漏掉校验，鉴权也只有一处实现。
//!
//! 本模块只依赖 `core`（纯逻辑）与 `registry`（取元信息）：
//! 鉴权判定 `is_authorized` / `covers` 都是领域层的纯函数，
//! 不再需要反向依赖 `plugin_manager`。

pub mod clipboard;
pub mod launcher;
pub mod notification;
pub mod quick_input;
pub mod storage;

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::core::permission::{covers_one, Permission};
use crate::core::plugin::{is_authorized, plugin_id_from_label, PluginMeta};
use crate::registry::PluginRegistry;

/// 已通过身份推导的插件调用上下文
pub struct PluginContext {
    /// 插件 ID（由窗口 label 推导，非前端传入）
    pub id: String,
    /// 当前 WebView 的 label（用于查 Feature 级执行范围）
    pub window_label: String,
    /// 宿主句柄
    pub app: AppHandle,
}

impl PluginContext {
    /// 从插件窗口推导身份；非插件窗口直接拒绝。
    pub fn from_window(app: &AppHandle, window: &WebviewWindow) -> Result<Self, String> {
        let id = plugin_id_from_label(window.label())?;
        if crate::store::plugin_state::is_disabled(app, &id) {
            return Err(format!("插件 '{id}' 已停用"));
        }
        Ok(Self {
            id,
            window_label: window.label().to_string(),
            app: app.clone(),
        })
    }

    /// 读取插件元信息。需要拿到整份元信息的少数场景用（如 native 配置）；
    /// 只是判定权限请用 [`Self::require`]，它不会克隆。
    pub fn meta(&self) -> Result<PluginMeta, String> {
        self.app
            .state::<PluginRegistry>()
            .get(&self.id)
            .ok_or_else(|| format!("插件 '{}' 不存在或已被移除", self.id))
    }

    /// 统一门禁：插件存在 → 已授权 → 拥有指定权限。
    ///
    /// 全程在注册表的读锁内借用元信息，不做克隆 —— 这是每次能力调用都会走的路径。
    pub fn require(&self, permission: Permission) -> Result<(), String> {
        let active_feature = self
            .app
            .state::<crate::feature_scope::FeatureScopeRegistry>()
            .get(&self.window_label);

        // 全程借用、不做克隆：这是每次能力调用都会走的路径
        // （covers_one 也只比较名字，不必为一次判定构造两个 Vec）
        self.app
            .state::<PluginRegistry>()
            .with_meta(&self.id, |meta| {
                if !is_authorized(meta) {
                    return Err(format!("插件 '{}' 未授权或权限已变更", self.id));
                }
                if !covers_one(&meta.permissions, permission) {
                    return Err(format!(
                        "插件 '{}' 未声明 '{}' 权限（请在 plugin.json 的 permissions 中声明）",
                        self.id,
                        permission.as_str()
                    ));
                }
                if let Some(feature_id) = active_feature.as_deref() {
                    let feature = meta
                        .features
                        .iter()
                        .find(|feature| feature.id == feature_id)
                        .ok_or_else(|| {
                            format!("插件 '{}' 的功能 '{feature_id}' 已被移除", self.id)
                        })?;
                    if !covers_one(&feature.permissions, permission) {
                        return Err(format!(
                            "功能 '{feature_id}' 未声明 '{}' 权限；请从插件页直接打开完整插件或补全 feature permissions",
                            permission.as_str()
                        ));
                    }
                }
                Ok(())
            })
            .unwrap_or_else(|| Err(format!("插件 '{}' 不存在或已被移除", self.id)))
    }

    /// 借用式读取元信息：只想取几个小字段时用它，别整份克隆 PluginMeta
    pub fn with_meta<T>(&self, f: impl FnOnce(&PluginMeta) -> T) -> Option<T> {
        self.app.state::<PluginRegistry>().with_meta(&self.id, f)
    }
}
