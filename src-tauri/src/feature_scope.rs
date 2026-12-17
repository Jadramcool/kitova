//! 插件窗口当前激活的 Feature。
//!
//! 功能权限不是插件授权本身，而是“从工具箱启动这个功能时”的额外最小权限
//! 范围。例如插件整体声明了 storage + native，但某个 module 只声明 storage，
//! 那么通过该功能打开窗口后，能力桥会拒绝 native 调用。
//!
//! 用户从插件页直接打开完整插件时没有 active feature，仍按插件级权限运行。

use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct FeatureScopeRegistry {
    active: Mutex<HashMap<String, String>>,
    host_entries: Mutex<HashMap<String, String>>,
}

impl FeatureScopeRegistry {
    pub fn set(&self, webview_label: &str, feature_id: &str) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        active.insert(webview_label.to_string(), feature_id.to_string());
    }

    pub fn clear(&self, webview_label: &str) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        active.remove(webview_label);
    }

    pub fn get(&self, webview_label: &str) -> Option<String> {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(webview_label)
            .cloned()
    }

    pub fn set_host_entry(&self, webview_label: &str, entry: &str) {
        let mut entries = self.host_entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.insert(webview_label.to_string(), entry.to_string());
    }

    pub fn get_host_entry(&self, webview_label: &str) -> Option<String> {
        self.host_entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(webview_label)
            .cloned()
    }

    pub fn clear_host_entry(&self, webview_label: &str) {
        let mut entries = self.host_entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.remove(webview_label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_is_scoped_by_webview_label() {
        let state = FeatureScopeRegistry::default();
        state.set("plugin-a", "module-a");
        state.set("plugin-b", "module-b");
        assert_eq!(state.get("plugin-a").as_deref(), Some("module-a"));
        assert_eq!(state.get("plugin-b").as_deref(), Some("module-b"));
        state.clear("plugin-a");
        assert_eq!(state.get("plugin-a"), None);
        assert_eq!(state.get("plugin-b").as_deref(), Some("module-b"));
    }
}
