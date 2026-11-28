//! 插件读取快捷面板输入的能力门禁。

use tauri::Manager;

use super::PluginContext;
use crate::core::permission::Permission;
use crate::quick_input::{QuickInputPayload, QuickInputStore};

pub fn take(ctx: &PluginContext, id: &str) -> Result<QuickInputPayload, String> {
    ctx.require(Permission::QuickInputRead)?;
    let feature_id = ctx
        .app
        .state::<crate::feature_scope::FeatureScopeRegistry>()
        .get(&ctx.window_label)
        .ok_or_else(|| {
            "快捷面板输入只能由从快捷面板启动的功能读取；请重新从快捷面板打开".to_string()
        })?;
    ctx.app
        .state::<QuickInputStore>()
        .take(id, &ctx.id, &feature_id)
}
