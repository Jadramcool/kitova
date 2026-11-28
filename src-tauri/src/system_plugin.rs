//! 系统级插件（系统工具）。
//!
//! 宿主自带的能力（窗口置顶 / 隐藏 / 唤回、剪贴板历史、脚本运行、速记、计时器、
//! 系统信息）过去以一张硬编码的「内置功能表」直接出现在工具箱里，与插件功能并列，
//! 却没有任何归属 —— 用户看到工具箱里有功能，却找不到它属于哪个插件。
//!
//! 现在它们统一归属到本模块交付的系统级插件：
//!
//! - **清单在 `src-tauri/system-plugin/plugin.json`**：功能名称 / 图标 / 描述 / 粒度
//!   的唯一事实来源（前端不再硬编码，宿主也不再另存一份文案）
//! - **实现在宿主**：每个功能声明 `host: true`，表示「由宿主执行，不需要插件页面」，
//!   因此 `action` 的动作落在 `toolbox::host_tools::run`；带窗口的功能由宿主
//!   创建并打开（剪贴板历史、系统信息）
//! - **分发方式**：清单与说明页在编译期内嵌（[`MANIFEST_JSON`] / [`INDEX_HTML`]），
//!   启动时物化到 `%APPDATA%\app.kitova.desktop\system-plugins\system\`，
//!   内容不一致就重写 —— 所以它总是存在、总是与宿主版本一致，用户删掉也会自愈
//! - **免授权、不可卸载**：它是宿主自身的一部分，不经过插件市场的安装 / 授权链路
//!
//! 与之配套的约束：
//! - 目录名必须等于 `id`（与已安装目录同级要求，见 `plugin_manager::scan_plugins_disk`）
//! - `system: true` 只在**系统插件根**下生效；用户把同样的清单丢进普通插件目录会被
//!   当成草稿项并给出原因，避免伪造出免授权、能操作窗口的「系统插件」
//! - 功能 ID 与 `toolbox::host_tools::HOST_TOOLS`（宿主真正实现了执行的分派表）必须一一对应，
//!   由 `toolbox::run` 的单元测试锁死

use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

use crate::core::feature::{sanitize_features, Feature};
use crate::core::plugin::PluginManifest;

/// 系统插件的 ID（宿主保留字，插件市场不允许安装同名包）
pub const SYSTEM_PLUGIN_ID: &str = "system";

/// 系统插件在应用数据目录下的根目录名（与其他插件根并列，不被用户插件目录覆盖）
const SYSTEM_ROOT_DIR: &str = "system-plugins";

/// 系统插件声明的内置功能数量。
///
/// 必须与 `toolbox::host_tools::HOST_TOOLS` 的长度一致 —— 那份对应关系由 `toolbox::run`
/// 的单元测试锁死。**写成常量而不是去引用 `host_tools::HOST_TOOLS`**：否则底层模块
/// （如 `registry::scan` 的测试）为了取一个长度就得反向依赖 `toolbox`，
/// 又会造出模块环。
pub const BUILTIN_FEATURE_COUNT: usize = 8;

/// 系统插件清单（编译期内嵌：宿主版本与插件清单永远同步）
pub const MANIFEST_JSON: &str = include_str!("../system-plugin/plugin.json");

/// 系统插件说明页（点开插件时显示的界面；功能本身由宿主实现，不在这里）
pub const INDEX_HTML: &str = include_str!("../system-plugin/index.html");

/// 系统插件根目录：`<app_data>\system-plugins`
pub fn system_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join(SYSTEM_ROOT_DIR))
}

/// 解析内嵌清单。清单是我们自己编译进去的，解析失败属于打包/编辑事故，
/// 因此这里直接返回 Err 让调用方打日志，而不是 panic。
pub fn embedded_manifest() -> Result<PluginManifest, String> {
    serde_json::from_str::<PluginManifest>(MANIFEST_JSON)
        .map_err(|e| format!("内嵌系统插件清单解析失败: {e}"))
}

/// 内嵌清单里声明的功能（已按「系统插件」规则清洗：允许 `host`、无需 `entry`）
pub fn embedded_features() -> Vec<Feature> {
    match embedded_manifest() {
        Ok(m) => {
            let permissions = crate::core::permission::sanitize_permissions(&m.permissions);
            sanitize_features(&m.features, &permissions, true)
        }
        Err(e) => {
            eprintln!("[Kitova] {e}");
            Vec::new()
        }
    }
}

/// 启动时确保系统插件存在于磁盘（内容不一致则重写），返回插件目录。
///
/// 物化而不是直接从资源目录读取，是为了让 `plugin://` 协议、插件窗口、
/// 配置检查这些既有机制对系统插件和普通插件一视同仁。
pub fn ensure<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let dir = system_root(app)?.join(SYSTEM_PLUGIN_ID);
    materialize_into(&dir)?;
    Ok(dir)
}

/// 把内嵌的清单与说明页写入 `dir`（只在内容不同时落盘，避免每次启动都触碰文件）。
fn materialize_into(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建系统插件目录失败 {}: {e}", dir.display()))?;
    write_if_changed(&dir.join("plugin.json"), MANIFEST_JSON)?;
    write_if_changed(&dir.join("index.html"), INDEX_HTML)?;
    Ok(())
}

fn write_if_changed(path: &Path, content: &str) -> Result<(), String> {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == content {
            return Ok(());
        }
        eprintln!("[Kitova] 系统插件文件已更新: {}", path.display());
    }
    fs::write(path, content).map_err(|e| format!("写入 {name} 失败: {e}", name = path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_is_valid_and_marked_system() {
        let m = embedded_manifest().expect("内嵌清单必须能解析");
        assert_eq!(m.id, SYSTEM_PLUGIN_ID);
        assert!(m.system, "系统插件清单必须声明 system: true");
        assert_eq!(m.entry, "index.html");
        assert!(!m.name.trim().is_empty());
    }

    /// 每个 host 功能都必须声明 `host` 且不带 `entry`：
    /// 它们的逻辑在宿主里，不在插件页面里。
    ///
    /// 注意：与 `toolbox::host_tools::HOST_TOOLS` 的一一对应由 `toolbox/run.rs`
    /// 的测试校验（那份分派表在上层，本模块不该反向依赖它）。
    #[test]
    fn embedded_features_are_all_host_features() {
        let features = embedded_features();
        assert_eq!(features.len(), BUILTIN_FEATURE_COUNT);
        for f in &features {
            assert!(f.host, "功能 '{}' 必须声明 host: true", f.id);
            assert!(f.entry.is_none(), "host 功能不应有 entry（'{}' 有）", f.id);
        }
    }

    #[test]
    fn materialize_writes_manifest_and_entry_and_is_idempotent() {
        let tmp = std::env::temp_dir().join("kitova-test-system-plugin");
        let _ = fs::remove_dir_all(&tmp);
        let dir = tmp.join(SYSTEM_PLUGIN_ID);

        materialize_into(&dir).unwrap();
        let manifest = fs::read_to_string(dir.join("plugin.json")).unwrap();
        assert_eq!(manifest, MANIFEST_JSON);
        assert!(dir.join("index.html").is_file());

        // 第二次调用不应报错，也不应改变内容
        materialize_into(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("plugin.json")).unwrap(),
            MANIFEST_JSON
        );

        // 被篡改后重写回内嵌内容
        fs::write(dir.join("plugin.json"), "{}").unwrap();
        materialize_into(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("plugin.json")).unwrap(),
            MANIFEST_JSON
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
