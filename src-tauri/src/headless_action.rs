//! 无头插件动作（Headless Action）。
//!
//! 普通插件的 `action` 默认打开可见插件窗口；声明 `headless: true` 后，宿主改为
//! 创建一个隐藏 WebView，加载功能自己的 `entry`，通过 `kt_action` / `kt_request`
//! 通知页面执行，并等待页面调用 `plugin_action_result` 回传结果。
//!
//! 设计边界：
//! - 只有普通插件、`kind: "action"` 可以 headless；
//! - 隐藏窗口仍使用 `plugin-<id>@action-<request>` 身份，走插件 ACL 与能力桥；
//! - 15 秒内没有结果视为超时，窗口与待处理记录都会回收；
//! - 关闭隐藏窗口时，只有在没有可见插件窗口的情况下才回收 sidecar。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capability::PluginContext;
use crate::core::feature::Feature;
use crate::core::plugin::{headless_action_label, is_headless_action_label, PluginMeta};
use crate::feature_scope::FeatureScopeRegistry;

const ACTION_TIMEOUT: Duration = Duration::from_secs(15);
const PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(10);
const ACTION_WINDOW_WIDTH: f64 = 480.0;
const ACTION_WINDOW_HEIGHT: f64 = 360.0;
const MAX_RESULT_MESSAGE_BYTES: usize = 8192;
const MAX_REQUEST_ID_BYTES: usize = 32;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub message: Option<String>,
}

type Completion = Arc<(Mutex<Option<ActionResult>>, Condvar)>;

struct PendingAction {
    plugin_id: String,
    completion: Completion,
}

#[derive(Default)]
pub struct HeadlessActionManager {
    pending: Mutex<HashMap<String, PendingAction>>,
    sequence: AtomicU64,
}

impl HeadlessActionManager {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, PendingAction>>, String> {
        self.pending
            .lock()
            .map_err(|_| "无头动作状态锁已损坏".to_string())
    }

    fn next_id(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn register(&self, plugin_id: &str, request_id: &str) -> Result<Completion, String> {
        let completion: Completion = Arc::new((Mutex::new(None), Condvar::new()));
        self.lock()?.insert(
            request_id.to_string(),
            PendingAction {
                plugin_id: plugin_id.to_string(),
                completion: completion.clone(),
            },
        );
        Ok(completion)
    }

    fn remove(&self, request_id: &str) {
        if let Ok(mut pending) = self.lock() {
            pending.remove(request_id);
        }
    }

    fn complete(
        &self,
        request_id: &str,
        plugin_id: &str,
        result: ActionResult,
    ) -> Result<(), String> {
        let pending = self.lock()?;
        let entry = pending
            .get(request_id)
            .ok_or_else(|| "动作请求不存在或已结束".to_string())?;
        if entry.plugin_id != plugin_id {
            return Err("动作结果来自错误的插件".to_string());
        }
        let (lock, ready) = &*entry.completion;
        let mut slot = lock.lock().map_err(|_| "动作结果锁已损坏".to_string())?;
        if slot.is_none() {
            *slot = Some(result);
            ready.notify_all();
        }
        Ok(())
    }
}

struct PendingCleanup<R: Runtime> {
    app: AppHandle<R>,
    request_id: String,
    label: Option<String>,
}

impl<R: Runtime> Drop for PendingCleanup<R> {
    fn drop(&mut self) {
        if let Some(label) = &self.label {
            if let Some(window) = self.app.get_webview_window(label) {
                let _ = window.close();
            }
        }
        self.app
            .state::<HeadlessActionManager>()
            .remove(&self.request_id);
    }
}

fn wait_for_result(completion: &Completion, timeout: Duration) -> Option<ActionResult> {
    let (lock, ready) = &**completion;
    let guard = lock.lock().ok()?;
    let (mut guard, timed_out) = ready
        .wait_timeout_while(guard, timeout, |slot| slot.is_none())
        .ok()?;
    if timed_out.timed_out() && guard.is_none() {
        None
    } else {
        guard.take()
    }
}

fn message_of(result: ActionResult, fallback: String) -> String {
    result.message.unwrap_or(fallback)
}

/// 执行一个 headless action，返回给前端展示的结果文本。
pub fn run<R: Runtime>(
    app: &AppHandle<R>,
    plugin: &PluginMeta,
    feature: &Feature,
    quick_input_id: Option<&str>,
    dynamic_entry: Option<&str>,
) -> Result<String, String> {
    if !feature.headless {
        return Err(format!("「{}」不是无头动作", feature.name));
    }
    let entry = feature
        .entry
        .as_deref()
        .filter(|entry| !entry.trim().is_empty())
        .ok_or_else(|| format!("无头动作「{}」缺少 entry", feature.name))?;

    let manager = app.state::<HeadlessActionManager>();
    let request_number = manager.next_id();
    let request_id = request_number.to_string();
    let completion = manager.register(&plugin.id, &request_id)?;
    let label = headless_action_label(&plugin.id, request_number);
    let mut cleanup = PendingCleanup {
        app: app.clone(),
        request_id: request_id.clone(),
        label: None,
    };

    let target = crate::plugin_window::headless_action_url(
        &plugin.id,
        entry,
        &feature.id,
        &request_id,
        quick_input_id,
        dynamic_entry,
    )?;
    let data_dir = crate::webview_profile::plugin_profile_dir(app, &plugin.id)?;
    let page_load = crate::launcher_provider::prepare_page_load_wait(&label, &target);

    let page_load_label = label.clone();
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target))
        .on_page_load(move |_, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                crate::launcher_provider::observe_page_load_finished(
                    &page_load_label,
                    payload.url(),
                );
            }
        });

    app.state::<FeatureScopeRegistry>().set(&label, &feature.id);
    let window = match builder
        .title(format!("{} 无头动作", plugin.name))
        .inner_size(ACTION_WINDOW_WIDTH, ACTION_WINDOW_HEIGHT)
        .visible(false)
        .skip_taskbar(true)
        .decorations(false)
        .resizable(false)
        .focused(false)
        .data_directory(data_dir)
        .build()
    {
        Ok(window) => window,
        Err(error) => {
            eprintln!("[Kitova] 无头动作建窗失败：{error}");
            app.state::<FeatureScopeRegistry>().clear(&label);
            crate::launcher_provider::cancel_page_load_wait(page_load);
            return Err(format!("创建无头动作窗口失败: {error}"));
        }
    };
    cleanup.label = Some(label.clone());

    let destroy_app = app.clone();
    let destroy_label = label.clone();
    let destroy_id = plugin.id.clone();
    let visible_label = format!("plugin-{}", plugin.id);
    let sub_prefix = format!("plugin-{}:", plugin.id);
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            use tauri::Manager as _;
            // 隐藏动作窗口、动态入口窗口与可见插件窗口共享同一个 sidecar；
            // 仅当同一插件已无其他存活窗口时才回收。
            let has_other_window = destroy_app.webview_windows().keys().any(|lbl| {
                lbl != &destroy_label && (lbl == &visible_label || lbl.starts_with(&sub_prefix))
            });
            if !has_other_window {
                destroy_app
                    .state::<crate::native::NativeManager>()
                    .kill_plugin(&destroy_id);
            }
            destroy_app
                .state::<FeatureScopeRegistry>()
                .clear(&destroy_label);
        }
    });

    if let Err(error) = crate::launcher_provider::wait_for_page_load(page_load, PAGE_LOAD_TIMEOUT) {
        eprintln!("[Kitova] 无头动作页面加载失败：{error}");
        return Err(error);
    }

    let detail = serde_json::json!({
        "id": feature.id,
        "requestId": request_id,
        "entryId": dynamic_entry.unwrap_or(""),
    });
    let script =
        format!("window.dispatchEvent(new CustomEvent('kitova:action', {{ detail: {detail} }}));");
    window
        .eval(&script)
        .map_err(|error| format!("派发无头动作失败: {error}"))?;

    let result = wait_for_result(&completion, ACTION_TIMEOUT).ok_or_else(|| {
        eprintln!(
            "[Kitova] 无头动作超时：plugin={} feature={}",
            plugin.id, feature.id
        );
        format!(
            "动作「{}」在 {} 秒内没有返回结果",
            feature.name,
            ACTION_TIMEOUT.as_secs()
        )
    })?;
    eprintln!(
        "[Kitova] 无头动作完成：plugin={} feature={} ok={} message={:?}",
        plugin.id, feature.id, result.ok, result.message
    );

    if !result.ok {
        return Err(message_of(
            result,
            format!("动作「{}」执行失败", feature.name),
        ));
    }
    Ok(message_of(result, format!("已执行「{}」", feature.name)))
}

#[tauri::command]
pub fn plugin_action_result(
    app: AppHandle,
    window: WebviewWindow,
    request_id: String,
    result: ActionResult,
) -> Result<(), String> {
    if !is_headless_action_label(window.label()) {
        return Err("该命令仅限无头动作窗口调用".to_string());
    }
    if request_id.is_empty() || request_id.len() > MAX_REQUEST_ID_BYTES {
        return Err("动作请求 ID 无效".to_string());
    }
    if let Some(message) = result.message.as_deref() {
        if message.len() > MAX_RESULT_MESSAGE_BYTES {
            return Err("动作结果消息过长".to_string());
        }
    }
    let context = PluginContext::from_window(&app, &window)?;
    app.state::<HeadlessActionManager>()
        .complete(&request_id, &context.id, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_only_accepts_results_for_the_owning_plugin() {
        let manager = HeadlessActionManager::default();
        let request_id = manager.next_id().to_string();
        let completion = manager.register("demo", &request_id).unwrap();

        let wrong = manager.complete(
            &request_id,
            "other",
            ActionResult {
                ok: true,
                message: None,
            },
        );
        assert!(wrong.is_err());

        manager
            .complete(
                &request_id,
                "demo",
                ActionResult {
                    ok: true,
                    message: Some("done".into()),
                },
            )
            .unwrap();
        let result = wait_for_result(&completion, Duration::from_millis(10)).unwrap();
        assert!(result.ok);
        assert_eq!(result.message.as_deref(), Some("done"));
        manager.remove(&request_id);
    }

    #[test]
    fn manager_times_out_without_a_result() {
        let manager = HeadlessActionManager::default();
        let request_id = manager.next_id().to_string();
        let completion = manager.register("demo", &request_id).unwrap();
        assert!(wait_for_result(&completion, Duration::from_millis(1)).is_none());
        manager.remove(&request_id);
    }

    #[test]
    fn first_result_wins_and_late_results_are_ignored() {
        let manager = HeadlessActionManager::default();
        let request_id = manager.next_id().to_string();
        let completion = manager.register("demo", &request_id).unwrap();
        let first = ActionResult {
            ok: true,
            message: Some("first".into()),
        };
        manager.complete(&request_id, "demo", first).unwrap();
        manager
            .complete(
                &request_id,
                "demo",
                ActionResult {
                    ok: false,
                    message: Some("late".into()),
                },
            )
            .unwrap();
        let result = wait_for_result(&completion, Duration::from_millis(10)).unwrap();
        assert_eq!(result.message.as_deref(), Some("first"));
        manager.remove(&request_id);
    }
}
