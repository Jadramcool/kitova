//! 快捷面板实时搜索 provider 的内存状态。
//!
//! 插件页面只注册一个 provider；快捷面板每次查询都会创建一个新的 active
//! query。查询结果由宿主生成 opaque key，旧 query 的 key 在新 query 开始后
//! 立即失效。provider 响应、取消与激活都同时校验 page token 和 query id。

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const MAX_RESULTS_PER_PROVIDER: usize = 50;
pub const MAX_TOTAL_RESULTS: usize = 256;
pub const MAX_TOTAL_CACHE_BYTES: usize = 256 * 1024;
pub const MAX_ID_BYTES: usize = 2048;
pub const MAX_TITLE_BYTES: usize = 512;
pub const MAX_SUBTITLE_BYTES: usize = 2048;
pub const MAX_PROVIDER_NAME_BYTES: usize = 256;
pub const MAX_PAGE_TOKEN_BYTES: usize = 128;
pub const MAX_PAGE_URL_BYTES: usize = 8192;
/// 快捷面板单次 query 的 UTF-8 字节上限。
pub const MAX_QUERY_BYTES: usize = 2048;
/// provider 错误消息的 UTF-8 字节上限。
pub const MAX_ERROR_MESSAGE_BYTES: usize = 2048;
pub const QUERY_TIMEOUT: Duration = Duration::from_millis(1500);

#[cfg(test)]
const KEY_HEX_BYTES: usize = 32;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LauncherResultInput {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LauncherResultView {
    pub key: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub provider_name: String,
    pub title: String,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LauncherProviderError {
    pub plugin_id: String,
    pub plugin_name: String,
    pub provider_name: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LauncherQueryResponse {
    pub results: Vec<LauncherResultView>,
    pub errors: Vec<LauncherProviderError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LauncherProviderKind {
    #[default]
    Webview,
    Native,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeProviderDescriptor {
    pub plugin_id: String,
    pub plugin_name: String,
    pub provider_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherProviderRegistration {
    pub registration_id: u64,
    pub plugin_id: String,
    pub plugin_name: String,
    pub provider_name: String,
    pub window_label: String,
    pub page_url: String,
    pub window_url: String,
    pub feature_id: Option<String>,
    pub page_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherActivationTarget {
    pub key: String,
    pub query_id: String,
    pub is_native: bool,
    pub registration_id: u64,
    pub plugin_id: String,
    pub plugin_name: String,
    pub window_label: String,
    pub page_url: String,
    pub window_url: String,
    pub feature_id: Option<String>,
    pub page_token: String,
    pub item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherCancellation {
    pub window_label: String,
    pub query_id: String,
    pub registration_id: u64,
    pub page_token: String,
    pub page_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherWaitOutcome {
    Done(LauncherQueryResponse),
    Superseded(String),
    Timeout(LauncherQueryResponse),
    Cleared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderStatus {
    Pending,
    Completed,
    Failed,
}

#[derive(Debug, Clone)]
struct ActiveProvider {
    kind: LauncherProviderKind,
    registration: LauncherProviderRegistration,
    status: ProviderStatus,
}

#[derive(Debug)]
struct ActiveQuery {
    query_id: String,
    providers: Vec<ActiveProvider>,
    results: Vec<LauncherResultView>,
    errors: Vec<LauncherProviderError>,
    keys: HashMap<String, LauncherActivationTarget>,
    timed_out: bool,
}

impl ActiveQuery {
    fn response(&self) -> LauncherQueryResponse {
        LauncherQueryResponse {
            results: self.results.clone(),
            errors: self.errors.clone(),
        }
    }

    fn is_done(&self) -> bool {
        self.timed_out
            || self
                .providers
                .iter()
                .all(|provider| provider.status != ProviderStatus::Pending)
    }
}

#[derive(Default)]
struct LauncherProviderState {
    providers: HashMap<String, LauncherProviderRegistration>,
    active: Option<ActiveQuery>,
    registration_sequence: u64,
    query_sequence: u64,
    key_sequence: u64,
}

pub struct LauncherProviderStore {
    state: Mutex<LauncherProviderState>,
    changed: Condvar,
    key_seed: u64,
}

impl Default for LauncherProviderStore {
    fn default() -> Self {
        Self {
            state: Mutex::new(LauncherProviderState::default()),
            changed: Condvar::new(),
            key_seed: std::collections::hash_map::RandomState::new()
                .build_hasher()
                .finish(),
        }
    }
}

fn lock_state(state: &Mutex<LauncherProviderState>) -> MutexGuard<'_, LauncherProviderState> {
    state.lock().unwrap_or_else(|error| error.into_inner())
}

fn next_key(store: &LauncherProviderStore, state: &mut LauncherProviderState) -> String {
    state.key_sequence = state.key_sequence.wrapping_add(1);
    format!("{:016x}{:016x}", store.key_seed, state.key_sequence)
}

fn next_query_id(store: &LauncherProviderStore, state: &mut LauncherProviderState) -> String {
    state.query_sequence = state.query_sequence.wrapping_add(1);
    format!("q{:016x}{:016x}", store.key_seed, state.query_sequence)
}

fn validate_page_token(page_token: &str) -> Result<(), String> {
    if page_token.is_empty() || page_token.len() > MAX_PAGE_TOKEN_BYTES {
        return Err(format!(
            "page token 必须为 1..={MAX_PAGE_TOKEN_BYTES} 个 UTF-8 字节"
        ));
    }
    Ok(())
}

fn validate_page_url(page_url: &str) -> Result<(), String> {
    if page_url.is_empty() || page_url.len() > MAX_PAGE_URL_BYTES {
        return Err(format!(
            "page URL 必须为 1..={MAX_PAGE_URL_BYTES} 个 UTF-8 字节"
        ));
    }
    Ok(())
}

fn validate_registration(registration: &LauncherProviderRegistration) -> Result<(), String> {
    if registration.plugin_id.is_empty() || registration.window_label.is_empty() {
        return Err("provider 缺少插件窗口身份".to_string());
    }
    if registration.provider_name.trim().is_empty()
        || registration.provider_name.len() > MAX_PROVIDER_NAME_BYTES
    {
        return Err(format!(
            "provider name 必须为 1..={MAX_PROVIDER_NAME_BYTES} 个 UTF-8 字节"
        ));
    }
    validate_page_token(&registration.page_token)?;
    validate_page_url(&registration.page_url)?;
    validate_page_url(&registration.window_url)?;
    Ok(())
}

fn validate_item(index: usize, item: &LauncherResultInput) -> Result<usize, String> {
    if item.id.is_empty() {
        return Err(format!("第 {} 条结果 id 不能为空", index + 1));
    }
    if item.id.len() > MAX_ID_BYTES {
        return Err(format!(
            "第 {} 条结果 id 超过 {MAX_ID_BYTES} 字节上限",
            index + 1
        ));
    }
    if item.title.trim().is_empty() {
        return Err(format!("第 {} 条结果 title 不能全为空白", index + 1));
    }
    if item.title.len() > MAX_TITLE_BYTES {
        return Err(format!(
            "第 {} 条结果 title 超过 {MAX_TITLE_BYTES} 字节上限",
            index + 1
        ));
    }
    if let Some(subtitle) = item.subtitle.as_deref() {
        if subtitle.len() > MAX_SUBTITLE_BYTES {
            return Err(format!(
                "第 {} 条结果 subtitle 超过 {MAX_SUBTITLE_BYTES} 字节上限",
                index + 1
            ));
        }
    }
    Ok(item.id.len() + item.title.len() + item.subtitle.as_deref().map_or(0, str::len))
}

fn result_bytes(result: &LauncherResultView) -> usize {
    result.key.len()
        + result.plugin_id.len()
        + result.plugin_name.len()
        + result.title.len()
        + result.subtitle.as_deref().map_or(0, str::len)
}

fn truncate_utf8_bytes(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    let mut end = max_bytes;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

fn provider_error(
    registration: &LauncherProviderRegistration,
    message: impl Into<String>,
) -> LauncherProviderError {
    LauncherProviderError {
        plugin_id: registration.plugin_id.clone(),
        plugin_name: registration.plugin_name.clone(),
        provider_name: registration.provider_name.clone(),
        message: truncate_utf8_bytes(&message.into(), MAX_ERROR_MESSAGE_BYTES),
    }
}

fn cancellation_for(
    query_id: &str,
    registration: &LauncherProviderRegistration,
) -> LauncherCancellation {
    LauncherCancellation {
        window_label: registration.window_label.clone(),
        query_id: query_id.to_string(),
        registration_id: registration.registration_id,
        page_token: registration.page_token.clone(),
        page_url: registration.page_url.clone(),
    }
}

impl LauncherProviderStore {
    pub fn register_provider(
        &self,
        registration: LauncherProviderRegistration,
    ) -> Result<u64, String> {
        self.register_provider_with_cancel(registration)
            .map(|(registration_id, _)| registration_id)
    }

    /// 注册 provider，并返回替换旧 provider 时需要投递的取消目标。
    pub fn register_provider_with_cancel(
        &self,
        mut registration: LauncherProviderRegistration,
    ) -> Result<(u64, Option<LauncherCancellation>), String> {
        validate_registration(&registration)?;
        let mut state = lock_state(&self.state);
        state.registration_sequence = state.registration_sequence.wrapping_add(1);
        registration.registration_id = state.registration_sequence;
        let window_label = registration.window_label.clone();
        let cancellation = if state
            .providers
            .insert(window_label.clone(), registration)
            .is_some()
        {
            invalidate_active_provider_locked(&mut state, &window_label, "provider 已被替换")
        } else {
            None
        };
        self.changed.notify_all();
        Ok((state.registration_sequence, cancellation))
    }

    pub fn unregister_provider(
        &self,
        window_label: &str,
        registration_id: u64,
        page_token: &str,
    ) -> Option<LauncherCancellation> {
        let mut state = lock_state(&self.state);
        let matches = state
            .providers
            .get(window_label)
            .map(|registration| {
                registration.registration_id == registration_id
                    && registration.page_token == page_token
            })
            .unwrap_or(false);
        if !matches {
            return None;
        }
        state.providers.remove(window_label);
        let cancellation =
            invalidate_active_provider_locked(&mut state, window_label, "provider 已注销");
        self.changed.notify_all();
        cancellation
    }

    pub fn page_ready(
        &self,
        window_label: &str,
        page_token: &str,
        page_url: &str,
    ) -> Option<LauncherCancellation> {
        let mut state = lock_state(&self.state);
        let stale = state
            .providers
            .get(window_label)
            .map(|registration| {
                registration.page_token != page_token || registration.page_url != page_url
            })
            .unwrap_or(false);
        if !stale {
            return None;
        }
        state.providers.remove(window_label);
        let cancellation =
            invalidate_active_provider_locked(&mut state, window_label, "插件页面已重新加载");
        self.changed.notify_all();
        cancellation
    }

    pub fn clear_window(&self, window_label: &str) -> Option<LauncherCancellation> {
        let mut state = lock_state(&self.state);
        state.providers.remove(window_label)?;
        let cancellation =
            invalidate_active_provider_locked(&mut state, window_label, "插件窗口已关闭");
        self.changed.notify_all();
        cancellation
    }

    pub fn clear_plugin(&self, plugin_id: &str) -> Vec<LauncherCancellation> {
        let mut state = lock_state(&self.state);
        let labels: Vec<String> = state
            .providers
            .iter()
            .filter(|(_, registration)| registration.plugin_id == plugin_id)
            .map(|(label, _)| label.clone())
            .collect();
        let mut cancellations = Vec::new();
        for label in labels {
            state.providers.remove(&label);
            if let Some(cancellation) =
                invalidate_active_provider_locked(&mut state, &label, "插件已停用或撤权")
            {
                cancellations.push(cancellation);
            }
        }
        self.changed.notify_all();
        cancellations
    }

    pub fn clear_active_query(&self) -> Vec<LauncherCancellation> {
        let mut state = lock_state(&self.state);
        let Some(active) = state.active.take() else {
            return Vec::new();
        };
        let cancellations = active
            .providers
            .iter()
            .filter(|provider| provider.kind == LauncherProviderKind::Webview)
            .map(|provider| cancellation_for(&active.query_id, &provider.registration))
            .collect();
        self.changed.notify_all();
        cancellations
    }

    pub fn begin_query(
        &self,
        query: String,
        providers: Vec<LauncherProviderRegistration>,
    ) -> (String, Vec<LauncherCancellation>) {
        let (query_id, cancellations, _) =
            self.begin_query_with_native(query, providers, Vec::new());
        (query_id, cancellations)
    }

    pub fn begin_query_with_native(
        &self,
        _query: String,
        providers: Vec<LauncherProviderRegistration>,
        native_providers: Vec<NativeProviderDescriptor>,
    ) -> (
        String,
        Vec<LauncherCancellation>,
        Vec<LauncherProviderRegistration>,
    ) {
        let mut state = lock_state(&self.state);
        let cancellations = state
            .active
            .take()
            .map(|active| {
                active
                    .providers
                    .iter()
                    .filter(|provider| provider.kind == LauncherProviderKind::Webview)
                    .map(|provider| cancellation_for(&active.query_id, &provider.registration))
                    .collect()
            })
            .unwrap_or_default();
        let query_id = next_query_id(self, &mut state);
        let mut active_providers: Vec<ActiveProvider> = providers
            .into_iter()
            .filter_map(|registration| {
                state
                    .providers
                    .get(&registration.window_label)
                    .filter(|current| {
                        current.registration_id == registration.registration_id
                            && current.page_token == registration.page_token
                            && current.page_url == registration.page_url
                    })
                    .cloned()
                    .map(|registration| ActiveProvider {
                        kind: LauncherProviderKind::Webview,
                        registration,
                        status: ProviderStatus::Pending,
                    })
            })
            .collect();
        let mut assigned_native = Vec::with_capacity(native_providers.len());
        for descriptor in native_providers {
            state.registration_sequence = state.registration_sequence.wrapping_add(1);
            let reg_id = state.registration_sequence;
            let registration = LauncherProviderRegistration {
                registration_id: reg_id,
                plugin_id: descriptor.plugin_id.clone(),
                plugin_name: descriptor.plugin_name,
                provider_name: descriptor.provider_name,
                window_label: format!("native:{}", descriptor.plugin_id),
                page_url: String::new(),
                window_url: String::new(),
                feature_id: None,
                page_token: format!("native-{reg_id}"),
            };
            assigned_native.push(registration.clone());
            active_providers.push(ActiveProvider {
                kind: LauncherProviderKind::Native,
                registration,
                status: ProviderStatus::Pending,
            });
        }
        state.active = Some(ActiveQuery {
            query_id: query_id.clone(),
            providers: active_providers,
            results: Vec::new(),
            errors: Vec::new(),
            keys: HashMap::new(),
            timed_out: false,
        });
        self.changed.notify_all();
        (query_id, cancellations, assigned_native)
    }

    pub fn wait_for_query(&self, query_id: &str, timeout: Duration) -> LauncherWaitOutcome {
        let deadline = Instant::now() + timeout;
        let mut state = lock_state(&self.state);
        loop {
            let Some(active) = state.active.as_ref() else {
                return LauncherWaitOutcome::Cleared;
            };
            if active.query_id != query_id {
                return LauncherWaitOutcome::Superseded(active.query_id.clone());
            }
            if active.is_done() {
                return LauncherWaitOutcome::Done(active.response());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                if let Some(active) = state.active.as_mut() {
                    if active.query_id == query_id {
                        let timeout_errors: Vec<_> = active
                            .providers
                            .iter_mut()
                            .filter(|provider| provider.status == ProviderStatus::Pending)
                            .map(|provider| {
                                provider.status = ProviderStatus::Failed;
                                provider_error(
                                    &provider.registration,
                                    format!("provider 查询超时（{}ms）", QUERY_TIMEOUT.as_millis()),
                                )
                            })
                            .collect();
                        active.errors.extend(timeout_errors);
                        active.timed_out = true;
                        self.changed.notify_all();
                        return LauncherWaitOutcome::Timeout(active.response());
                    }
                }
                continue;
            }
            let (next, _) = self
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|error| error.into_inner());
            state = next;
        }
    }

    pub fn complete_provider(
        &self,
        query_id: &str,
        registration_id: u64,
        page_token: &str,
        page_url: &str,
        items: Vec<LauncherResultInput>,
    ) -> Result<(), String> {
        self.complete_provider_inner(
            LauncherProviderKind::Webview,
            query_id,
            registration_id,
            page_token,
            page_url,
            None,
            items,
        )
    }

    pub fn complete_native_provider(
        &self,
        query_id: &str,
        registration_id: u64,
        provider_name: Option<String>,
        items: Vec<LauncherResultInput>,
    ) -> Result<(), String> {
        let page_token = format!("native-{registration_id}");
        self.complete_provider_inner(
            LauncherProviderKind::Native,
            query_id,
            registration_id,
            &page_token,
            "",
            provider_name,
            items,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn complete_provider_inner(
        &self,
        expected_kind: LauncherProviderKind,
        query_id: &str,
        registration_id: u64,
        page_token: &str,
        page_url: &str,
        provider_name_override: Option<String>,
        items: Vec<LauncherResultInput>,
    ) -> Result<(), String> {
        let mut state = lock_state(&self.state);
        let mut registration = {
            let active = state
                .active
                .as_ref()
                .ok_or_else(|| "当前没有活动查询".to_string())?;
            if active.query_id != query_id {
                return Err("查询已被新查询替换".to_string());
            }
            if active.timed_out {
                return Err("查询已超时".to_string());
            }
            active
                .providers
                .iter()
                .find(|provider| {
                    provider.kind == expected_kind
                        && provider.registration.registration_id == registration_id
                        && provider.registration.page_token == page_token
                        && provider.status == ProviderStatus::Pending
                })
                .map(|provider| provider.registration.clone())
                .ok_or_else(|| "provider 注册已失效或响应重复".to_string())?
        };
        if expected_kind == LauncherProviderKind::Webview && registration.page_url != page_url {
            return self.fail_provider_locked(
                &mut state,
                query_id,
                registration_id,
                page_token,
                "provider 页面 URL 已变化",
            );
        }
        if let Some(custom_name) = provider_name_override {
            let trimmed = custom_name.trim();
            if !trimmed.is_empty() && trimmed.len() <= MAX_PROVIDER_NAME_BYTES {
                registration.provider_name = trimmed.to_string();
            }
        }
        if items.len() > MAX_RESULTS_PER_PROVIDER {
            return self.fail_provider_locked(
                &mut state,
                query_id,
                registration_id,
                page_token,
                format!(
                    "provider 返回 {} 条结果，超过 {MAX_RESULTS_PER_PROVIDER} 条上限",
                    items.len()
                ),
            );
        }
        let mut seen_ids = HashSet::with_capacity(items.len());
        for item in &items {
            if !seen_ids.insert(item.id.as_str()) {
                return self.fail_provider_locked(
                    &mut state,
                    query_id,
                    registration_id,
                    page_token,
                    format!("provider 返回重复结果 id '{}'", item.id),
                );
            }
        }

        let mut total_bytes: usize = state
            .active
            .as_ref()
            .map(|active| active.results.iter().map(result_bytes).sum())
            .unwrap_or(0);
        let remaining = state
            .active
            .as_ref()
            .map(|active| MAX_TOTAL_RESULTS.saturating_sub(active.results.len()))
            .unwrap_or(0);
        let mut truncated = items.len() > remaining;
        let mut accepted = Vec::new();
        for (index, item) in items.into_iter().enumerate() {
            if accepted.len() >= remaining {
                truncated = true;
                break;
            }
            if let Err(error) = validate_item(index, &item) {
                return self.fail_provider_locked(
                    &mut state,
                    query_id,
                    registration_id,
                    page_token,
                    error,
                );
            }
            let key = next_key(self, &mut state);
            let view = LauncherResultView {
                key: key.clone(),
                plugin_id: registration.plugin_id.clone(),
                plugin_name: registration.plugin_name.clone(),
                provider_name: registration.provider_name.clone(),
                title: item.title,
                subtitle: item.subtitle,
            };
            let bytes = result_bytes(&view);
            if total_bytes.saturating_add(bytes) > MAX_TOTAL_CACHE_BYTES {
                truncated = true;
                break;
            }
            total_bytes = total_bytes.saturating_add(bytes);
            let target = LauncherActivationTarget {
                key: key.clone(),
                query_id: query_id.to_string(),
                is_native: expected_kind == LauncherProviderKind::Native,
                registration_id,
                plugin_id: registration.plugin_id.clone(),
                plugin_name: registration.plugin_name.clone(),
                window_label: registration.window_label.clone(),
                page_url: registration.page_url.clone(),
                window_url: registration.window_url.clone(),
                feature_id: registration.feature_id.clone(),
                page_token: registration.page_token.clone(),
                item_id: item.id,
            };
            accepted.push((view, target));
        }

        let active = state
            .active
            .as_mut()
            .ok_or_else(|| "当前没有活动查询".to_string())?;
        if active.query_id != query_id {
            return Err("查询已被新查询替换".to_string());
        }
        let provider = active
            .providers
            .iter_mut()
            .find(|provider| provider.registration.registration_id == registration_id)
            .ok_or_else(|| "provider 注册已失效".to_string())?;
        for (view, target) in accepted {
            active.keys.insert(target.key.clone(), target);
            active.results.push(view);
        }
        provider.status = ProviderStatus::Completed;
        if truncated {
            active
                .errors
                .push(provider_error(&registration, "结果超过全局配额，已截断"));
        }
        self.changed.notify_all();
        Ok(())
    }

    pub fn fail_native_provider(
        &self,
        query_id: &str,
        registration_id: u64,
        message: impl Into<String>,
    ) -> Result<(), String> {
        let mut state = lock_state(&self.state);
        let page_token = format!("native-{registration_id}");
        {
            let active = state
                .active
                .as_ref()
                .ok_or_else(|| "当前没有活动查询".to_string())?;
            if active.query_id != query_id {
                return Err("查询已被新查询替换".to_string());
            }
            if active.timed_out {
                return Err("查询已超时".to_string());
            }
        }
        self.fail_provider_locked(&mut state, query_id, registration_id, &page_token, message)
    }

    pub fn fail_provider(
        &self,
        query_id: &str,
        registration_id: u64,
        page_token: &str,
        page_url: &str,
        message: impl Into<String>,
    ) -> Result<(), String> {
        let mut state = lock_state(&self.state);
        let registration = {
            let active = state
                .active
                .as_ref()
                .ok_or_else(|| "当前没有活动查询".to_string())?;
            if active.query_id != query_id {
                return Err("查询已被新查询替换".to_string());
            }
            if active.timed_out {
                return Err("查询已超时".to_string());
            }
            active
                .providers
                .iter()
                .find(|provider| {
                    provider.registration.registration_id == registration_id
                        && provider.registration.page_token == page_token
                        && provider.status == ProviderStatus::Pending
                })
                .map(|provider| provider.registration.clone())
                .ok_or_else(|| "provider 注册已失效或响应重复".to_string())?
        };
        if registration.page_url != page_url {
            return self.fail_provider_locked(
                &mut state,
                query_id,
                registration_id,
                page_token,
                "provider 页面 URL 已变化",
            );
        }
        self.fail_provider_locked(&mut state, query_id, registration_id, page_token, message)
    }

    fn fail_provider_locked(
        &self,
        state: &mut LauncherProviderState,
        query_id: &str,
        registration_id: u64,
        page_token: &str,
        message: impl Into<String>,
    ) -> Result<(), String> {
        let active = state
            .active
            .as_mut()
            .ok_or_else(|| "当前没有活动查询".to_string())?;
        if active.query_id != query_id {
            return Err("查询已被新查询替换".to_string());
        }
        let provider = active
            .providers
            .iter_mut()
            .find(|provider| {
                provider.registration.registration_id == registration_id
                    && provider.registration.page_token == page_token
                    && provider.status == ProviderStatus::Pending
            })
            .ok_or_else(|| "provider 注册已失效或响应重复".to_string())?;
        let registration = provider.registration.clone();
        provider.status = ProviderStatus::Failed;
        active.errors.push(provider_error(&registration, message));
        self.changed.notify_all();
        Ok(())
    }

    pub fn activation_target(&self, key: &str) -> Option<LauncherActivationTarget> {
        let state = lock_state(&self.state);
        state
            .active
            .as_ref()
            .and_then(|active| active.keys.get(key).cloned())
    }

    pub fn active_query_id(&self) -> Option<String> {
        lock_state(&self.state)
            .active
            .as_ref()
            .map(|active| active.query_id.clone())
    }

    pub fn provider_snapshot(&self) -> Vec<LauncherProviderRegistration> {
        let mut providers: Vec<_> = lock_state(&self.state)
            .providers
            .values()
            .cloned()
            .collect();
        providers.sort_by(|left, right| left.window_label.cmp(&right.window_label));
        providers
    }

    pub fn registration_for_window(
        &self,
        window_label: &str,
    ) -> Option<LauncherProviderRegistration> {
        lock_state(&self.state).providers.get(window_label).cloned()
    }

    pub fn is_current_query(&self, query_id: &str) -> bool {
        lock_state(&self.state)
            .active
            .as_ref()
            .map(|active| active.query_id == query_id)
            .unwrap_or(false)
    }

    pub fn result_count(&self) -> usize {
        lock_state(&self.state)
            .active
            .as_ref()
            .map(|active| active.results.len())
            .unwrap_or(0)
    }
}

fn invalidate_active_provider_locked(
    state: &mut LauncherProviderState,
    window_label: &str,
    message: &str,
) -> Option<LauncherCancellation> {
    let active = state.active.as_mut()?;
    let provider = active.providers.iter_mut().find(|provider| {
        provider.registration.window_label == window_label
            && provider.status == ProviderStatus::Pending
    })?;
    let registration = provider.registration.clone();
    provider.status = ProviderStatus::Failed;
    active.errors.push(provider_error(&registration, message));
    Some(cancellation_for(&active.query_id, &registration))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration(label: &str, plugin: &str, token: &str) -> LauncherProviderRegistration {
        LauncherProviderRegistration {
            registration_id: 0,
            plugin_id: plugin.to_string(),
            plugin_name: format!("{plugin} plugin"),
            provider_name: format!("{plugin} provider"),
            window_label: label.to_string(),
            page_url: format!("http://plugin.localhost/{plugin}/index.html"),
            window_url: format!("http://plugin.localhost/{plugin}/index.html"),
            feature_id: Some("search".to_string()),
            page_token: token.to_string(),
        }
    }

    fn item(id: &str) -> LauncherResultInput {
        LauncherResultInput {
            id: id.to_string(),
            title: format!("Title {id}"),
            subtitle: None,
        }
    }

    fn done_response(outcome: LauncherWaitOutcome) -> LauncherQueryResponse {
        match outcome {
            LauncherWaitOutcome::Done(response) => response,
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn provider_lifecycle_replaces_and_unregisters_by_identity() {
        let store = LauncherProviderStore::default();
        let first = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        assert_eq!(store.provider_snapshot().len(), 1);
        let second = store
            .register_provider(registration("plugin-a", "alpha", "page-b"))
            .unwrap();
        assert_ne!(first, second);
        assert!(store
            .unregister_provider("plugin-a", first, "page-a")
            .is_none());
        assert_eq!(store.provider_snapshot().len(), 1);
        assert!(store
            .unregister_provider("plugin-a", second, "page-b")
            .is_none());
        assert!(store.provider_snapshot().is_empty());
    }

    #[test]
    fn page_ready_only_clears_old_page_token() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        assert!(store
            .page_ready(
                "plugin-a",
                "page-a",
                "http://plugin.localhost/alpha/index.html"
            )
            .is_none());
        assert!(store
            .page_ready(
                "plugin-a",
                "page-b",
                "http://plugin.localhost/alpha/index.html"
            )
            .is_none());
        assert!(store.registration_for_window("plugin-a").is_none());
        assert!(store
            .unregister_provider("plugin-a", id, "page-a")
            .is_none());
    }

    #[test]
    fn new_query_invalidates_old_keys() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("old".to_string(), vec![provider.clone()]);
        store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                &provider.page_url,
                vec![item("one")],
            )
            .unwrap();
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        let key = response.results[0].key.clone();
        assert!(store.activation_target(&key).is_some());
        let (new_query, _) = store.begin_query("new".to_string(), vec![provider]);
        assert!(store.activation_target(&key).is_none());
        assert!(store.is_current_query(&new_query));
    }

    #[test]
    fn provider_errors_do_not_block_other_providers() {
        let store = LauncherProviderStore::default();
        let alpha = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let beta = store
            .register_provider(registration("plugin-b", "beta", "page-b"))
            .unwrap();
        let providers = store.provider_snapshot();
        let (query_id, _) = store.begin_query("q".to_string(), providers);
        store
            .complete_provider(
                &query_id,
                alpha,
                "page-a",
                "http://plugin.localhost/alpha/index.html",
                vec![item("one")],
            )
            .unwrap();
        store
            .fail_provider(
                &query_id,
                beta,
                "page-b",
                "http://plugin.localhost/beta/index.html",
                "beta failed",
            )
            .unwrap();
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].plugin_id, "beta");
        assert_eq!(response.errors[0].plugin_name, "beta plugin");
        assert_eq!(response.errors[0].provider_name, "beta provider");
    }

    #[test]
    fn timeout_keeps_partial_results_and_rejects_late_response() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider]);
        let response = match store.wait_for_query(&query_id, Duration::from_millis(5)) {
            LauncherWaitOutcome::Timeout(response) => response,
            other => panic!("unexpected outcome: {other:?}"),
        };
        assert!(response.results.is_empty());
        assert!(store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                "http://plugin.localhost/alpha/index.html",
                vec![item("late")]
            )
            .is_err());
    }

    #[test]
    fn per_provider_and_field_quotas_are_enforced() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider]);
        let too_many: Vec<_> = (0..=MAX_RESULTS_PER_PROVIDER)
            .map(|index| item(&format!("item-{index}")))
            .collect();
        assert!(store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                "http://plugin.localhost/alpha/index.html",
                too_many
            )
            .is_ok());
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        assert!(response.results.is_empty());
        assert_eq!(response.errors.len(), 1);

        let field_store = LauncherProviderStore::default();
        let field_id = field_store
            .register_provider(registration("plugin-b", "beta", "page-b"))
            .unwrap();
        let field_provider = field_store.registration_for_window("plugin-b").unwrap();
        let (field_query, _) = field_store.begin_query("q".to_string(), vec![field_provider]);
        let too_long = LauncherResultInput {
            id: "id".to_string(),
            title: "x".repeat(MAX_TITLE_BYTES + 1),
            subtitle: None,
        };
        assert!(field_store
            .complete_provider(
                &field_query,
                field_id,
                "page-b",
                "http://plugin.localhost/beta/index.html",
                vec![too_long]
            )
            .is_ok());
        let response =
            done_response(field_store.wait_for_query(&field_query, Duration::from_millis(100)));
        assert!(response.results.is_empty());
        assert_eq!(response.errors.len(), 1);
    }

    #[test]
    fn clear_active_query_cancels_pending_provider_and_rejects_late_response() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider.clone()]);
        let cancellations = store.clear_active_query();
        assert_eq!(cancellations.len(), 1);
        assert_eq!(cancellations[0].query_id, query_id);
        assert_eq!(cancellations[0].registration_id, id);
        assert_eq!(cancellations[0].page_token, "page-a");
        assert_eq!(
            store.wait_for_query(&query_id, Duration::from_millis(5)),
            LauncherWaitOutcome::Cleared
        );
        assert!(store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                &provider.page_url,
                vec![item("late")],
            )
            .is_err());
    }

    #[test]
    fn superseded_query_reports_new_query_id() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (first, _) = store.begin_query("first".to_string(), vec![provider.clone()]);
        let (second, _) = store.begin_query("second".to_string(), vec![provider]);
        assert_eq!(
            store.wait_for_query(&first, Duration::from_millis(5)),
            LauncherWaitOutcome::Superseded(second.clone())
        );
        store
            .complete_provider(
                &second,
                id,
                "page-a",
                "http://plugin.localhost/alpha/index.html",
                vec![item("one")],
            )
            .unwrap();
        assert!(matches!(
            store.wait_for_query(&second, Duration::from_millis(100)),
            LauncherWaitOutcome::Done(_)
        ));
    }

    #[test]
    fn query_response_serializes_camel_case_contract() {
        let response = LauncherQueryResponse {
            results: vec![LauncherResultView {
                key: "key".to_string(),
                plugin_id: "alpha".to_string(),
                plugin_name: "Alpha plugin".to_string(),
                provider_name: "Alpha provider".to_string(),
                title: "Title".to_string(),
                subtitle: None,
            }],
            errors: vec![LauncherProviderError {
                plugin_id: "beta".to_string(),
                plugin_name: "Beta plugin".to_string(),
                provider_name: "Beta provider".to_string(),
                message: "failed".to_string(),
            }],
        };
        let json = serde_json::to_value(response).unwrap();
        assert!(json.get("results").is_some());
        assert!(json.get("errors").is_some());
        assert_eq!(json["results"][0]["pluginId"], "alpha");
        assert_eq!(json["results"][0]["pluginName"], "Alpha plugin");
        assert_eq!(json["results"][0]["providerName"], "Alpha provider");
        assert_eq!(json["errors"][0]["pluginName"], "Beta plugin");
        assert_eq!(json["errors"][0]["providerName"], "Beta provider");
    }

    #[test]
    fn duplicate_provider_ids_fail_whole_batch() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider.clone()]);
        assert!(store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                &provider.page_url,
                vec![item("same"), item("same")],
            )
            .is_ok());
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        assert!(response.results.is_empty());
        assert_eq!(response.errors.len(), 1);
        assert!(response.errors[0].message.contains("重复结果 id"));
    }

    #[test]
    fn provider_error_message_is_truncated_to_budget() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider.clone()]);
        store
            .fail_provider(
                &query_id,
                id,
                "page-a",
                &provider.page_url,
                "x".repeat(MAX_ERROR_MESSAGE_BYTES + 100),
            )
            .unwrap();
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].message.len(), MAX_ERROR_MESSAGE_BYTES);
    }

    #[test]
    fn activation_target_contains_original_page_identity() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider.clone()]);
        store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                &provider.page_url,
                vec![item("private-id")],
            )
            .unwrap();
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        let target = store.activation_target(&response.results[0].key).unwrap();
        assert_eq!(target.item_id, "private-id");
        assert_eq!(target.query_id, query_id);
        assert_eq!(target.window_label, "plugin-a");
        assert_eq!(target.page_token, "page-a");
        assert_eq!(target.page_url, provider.page_url);
        assert_eq!(target.feature_id.as_deref(), Some("search"));
    }

    #[test]
    fn opaque_keys_have_stable_hex_shape() {
        let store = LauncherProviderStore::default();
        let id = store
            .register_provider(registration("plugin-a", "alpha", "page-a"))
            .unwrap();
        let provider = store.registration_for_window("plugin-a").unwrap();
        let (query_id, _) = store.begin_query("q".to_string(), vec![provider.clone()]);
        store
            .complete_provider(
                &query_id,
                id,
                "page-a",
                &provider.page_url,
                vec![item("one")],
            )
            .unwrap();
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        let key = &response.results[0].key;
        assert_eq!(key.len(), KEY_HEX_BYTES);
        assert!(key.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn native_provider_completes_query_with_opaque_target_and_supersedes_old_query() {
        let store = LauncherProviderStore::default();
        let (query_id, cancellations, native_regs) = store.begin_query_with_native(
            "report".to_string(),
            Vec::new(),
            vec![NativeProviderDescriptor {
                plugin_id: "local-search".to_string(),
                plugin_name: "本地搜索".to_string(),
                provider_name: "本地搜索".to_string(),
            }],
        );
        assert!(cancellations.is_empty());
        assert_eq!(native_regs.len(), 1);
        let reg = &native_regs[0];

        store
            .complete_native_provider(
                &query_id,
                reg.registration_id,
                Some("本地搜索".to_string()),
                vec![item("lsp-1")],
            )
            .unwrap();
        let response = done_response(store.wait_for_query(&query_id, Duration::from_millis(100)));
        assert_eq!(response.results.len(), 1);
        let target = store.activation_target(&response.results[0].key).unwrap();
        assert!(target.is_native);
        assert_eq!(target.plugin_id, "local-search");
        assert_eq!(target.item_id, "lsp-1");

        let (next_query, _, _) =
            store.begin_query_with_native("other".to_string(), Vec::new(), Vec::new());
        assert_ne!(next_query, query_id);
        assert!(store
            .complete_native_provider(&query_id, reg.registration_id, None, vec![item("late")])
            .is_err());
    }
}
