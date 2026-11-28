//! 工具箱开关命令。
//!
//! **数据与文件读写已迁到 [`crate::store::toolbox`]** —— 那份偏好原先住在执行层，
//! 而注册表刷新要读它（`registry → 上层`）、开关又要回写注册表
//! （`上层 → registry`），形成模块环。拆开后注册表只依赖底层的 `store`。
//!
//! 这里只保留「必须同时改偏好**与**注册表」的那一个命令：
//! 它天然要跨两者，放在上层是合适的，不会造成环。

use tauri::{AppHandle, Manager};

use crate::registry::PluginRegistry;
use crate::store::toolbox;

/// 把一个功能放进 / 移出工具箱，返回该插件新的「已移出」列表。
///
/// 会校验功能真实存在：前端笔误不该在配置文件里留下永远匹配不上的垃圾条目。
#[tauri::command]
pub fn set_feature_enabled(
    app: AppHandle,
    plugin_id: String,
    feature_id: String,
    enabled: bool,
) -> Result<Vec<String>, String> {
    let registry = app.state::<PluginRegistry>();
    let meta = registry
        .get(&plugin_id)
        .ok_or_else(|| format!("未找到插件 '{plugin_id}'"))?;
    if !meta.features.iter().any(|f| f.id == feature_id) {
        return Err(format!("插件 '{plugin_id}' 没有功能 '{feature_id}'"));
    }

    // load → 改 → save 三步在 store 侧持锁完成：多处同时开关时，
    // 各读各写会丢更新
    let (list, total) = toolbox::update(&app, |prefs| {
        let list = prefs.set(&plugin_id, &feature_id, enabled);
        (list, prefs.total_disabled())
    })?;
    // 立即同步注册表：工具箱下一次查询就能看到新状态，不必重扫磁盘
    registry.set_disabled_features(&plugin_id, list.clone());
    // 插件页与工具箱可能同时在开，不广播就会一直显示过期的「已停用」标记
    crate::bus::toolbox_changed(&app, total);
    Ok(list)
}
