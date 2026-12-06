//! 插件注册表：进程内缓存，避免每条宿主命令都扫盘。
//!
//! 数据来源（全部是本模块的下层依赖，无反向引用）：
//! - 磁盘扫描 [`scan`]：插件根目录 + 清单解析 + 身份校验
//! - 授权记录 [`auth`]：`plugin-auth.json`
//! - 工具箱偏好 [`crate::store::toolbox`]：`toolbox.json`
//!
//! 刷新时机：
//! - 宿主启动（`lib.rs` 的 `setup`）
//! - 插件目录变更（文件监控 → 热重载）
//! - 授权 / 撤销授权（只改 `granted`，**不**重扫磁盘）
//! - 工具箱开关（只改 `disabled_features`，**不**重扫磁盘）
//!
//! 本模块**不依赖** `plugin_manager`：扫描与授权记录都已下沉到这里，
//! 依赖因此只剩单向（`plugin_manager → registry`）。

pub mod auth;
pub mod scan;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;
use tauri::{AppHandle, Runtime};

use crate::core::plugin::PluginMeta;
use crate::store::toolbox;

#[derive(Default)]
pub struct PluginRegistry {
    inner: RwLock<HashMap<String, PluginMeta>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从磁盘重建注册表，返回**可用插件**数量（不含加载失败的草稿项）。
    pub fn refresh<R: Runtime>(&self, app: &AppHandle<R>) -> Result<usize, String> {
        let auth_map = auth::load_auth(app)?;
        let toolbox_prefs = toolbox::load(app);
        let mut metas = scan::scan_plugins_disk(app)?;
        for m in metas.iter_mut() {
            if let Some(g) = auth_map.get(&m.id) {
                m.granted = g.clone();
            }
            // 工具箱开关与授权一样，是「用户状态」而不是清单内容
            m.disabled_features = toolbox_prefs.disabled_of(&m.id);
        }
        let count = metas.iter().filter(|m| !m.is_draft()).count();

        // scan_plugins_disk 已把开发目录排在前面，所以「同 ID 先到先得」
        // 天然实现「开发版本覆盖已安装版本」
        let mut map: HashMap<String, PluginMeta> = HashMap::new();
        for m in metas {
            if let Some(prev) = map.get(&m.id) {
                if !prev.dev && m.dev {
                    eprintln!("[Kitova] 插件 '{}' 被开发目录版本覆盖", m.id);
                }
            }
            map.entry(m.id.clone()).or_insert(m);
        }

        *self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner()) = map;
        Ok(count)
    }

    /// 全部插件（按名称排序，供 UI 列表使用）。**包含**加载失败的草稿项，
    /// 否则用户在界面上看不到「为什么我的插件没出现」。
    pub fn list(&self) -> Vec<PluginMeta> {
        let mut v: Vec<PluginMeta> = self
            .inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .cloned()
            .collect();
        v.sort_by_key(|m| (m.is_draft(), m.name.to_lowercase()));
        v
    }

    /// 仅可用的插件（排除加载失败的草稿项）—— 热键注册 / 授权这类流程用这个
    pub fn list_valid(&self) -> Vec<PluginMeta> {
        let mut v = self.list();
        v.retain(|m| !m.is_draft());
        v
    }

    /// 按 ID 取插件（会克隆整份元信息 —— 只想要目录请用 [`Self::plugin_dir`]）
    pub fn get(&self, id: &str) -> Option<PluginMeta> {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(id)
            .cloned()
    }

    /// 在**不克隆**元信息的前提下读它。
    ///
    /// 权限校验只用到 `permissions` / `system` 两个字段，却走 `get()` 的话
    /// 每次能力调用都要把整份 `PluginMeta`（含 features）克隆一遍。
    /// 这是能力桥的热路径，所以提供借用式访问。
    pub fn with_meta<R>(&self, id: &str, f: impl FnOnce(&PluginMeta) -> R) -> Option<R> {
        let guard = self.inner.read().unwrap_or_else(|error| error.into_inner());
        guard.get(id).map(f)
    }

    /// 只取插件**实际所在目录**。
    ///
    /// `plugin://` 协议给每个静态资源请求都要这个值；用 `get(id)` 再取 `.dir`
    /// 会把整个 `PluginMeta`（含 features 等）跟着克隆一遍。
    pub fn plugin_dir(&self, id: &str) -> Option<PathBuf> {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(id)
            .map(|m| m.dir.clone())
    }

    /// 仅更新授权列表（授权 / 撤销授权后调用，不重扫磁盘）
    pub fn set_granted(&self, id: &str, granted: Vec<String>) {
        if let Some(m) = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(id)
        {
            m.granted = granted;
        }
    }

    /// 仅更新「被移出工具箱的功能」（用户开关功能后调用，不重扫磁盘）
    pub fn set_disabled_features(&self, id: &str, disabled: Vec<String>) {
        if let Some(m) = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(id)
        {
            m.disabled_features = disabled;
        }
    }

    pub fn len(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
