use crate::weather::WeatherSettings;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEEPSEEK_BALANCE_URL: &str = "https://api.deepseek.com/user/balance";
const OPENCODE_USAGE_URL: &str = "https://opencode.ai/inference/go/v1/usage";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeepSeekSettings {
    pub enabled: bool,
    pub api_key: String,
    pub minimum_balance: Option<f64>,
    pub monthly_budget: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OpenCodeSettings {
    pub enabled: bool,
    pub api_key: String,
    pub plan: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AntigravitySettings {
    pub enabled: bool,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MobileDisplaySettings {
    pub process_layout: String,
    pub show_weather: bool,
    pub show_media: bool,
    pub oled_protection: String,
}

impl Default for MobileDisplaySettings {
    fn default() -> Self {
        Self {
            process_layout: "split".into(),
            show_weather: true,
            show_media: true,
            oled_protection: "standard".into(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_lan_port() -> u16 {
    19288
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LanSettings {
    pub auto_start: bool,
    #[serde(default = "default_true")]
    pub keep_alive_on_close: bool,
    pub remember_token: bool,
    pub saved_token: String,
}

impl Default for LanSettings {
    fn default() -> Self {
        Self {
            auto_start: false,
            keep_alive_on_close: true,
            remember_token: false,
            saved_token: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    #[serde(default = "default_lan_port")]
    pub lan_port: u16,
    pub deepseek: DeepSeekSettings,
    pub opencode: OpenCodeSettings,
    pub antigravity: AntigravitySettings,
    pub weather: WeatherSettings,
    pub mobile: MobileDisplaySettings,
    pub lan: LanSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            lan_port: default_lan_port(),
            deepseek: DeepSeekSettings {
                enabled: true,
                ..DeepSeekSettings::default()
            },
            opencode: OpenCodeSettings {
                enabled: true,
                plan: "go".into(),
                ..OpenCodeSettings::default()
            },
            antigravity: AntigravitySettings {
                enabled: true,
                ..AntigravitySettings::default()
            },
            weather: WeatherSettings::default(),
            mobile: MobileDisplaySettings::default(),
            lan: LanSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDiagnostics {
    pub state: String,
    pub configured: bool,
    pub message: Option<String>,
    pub updated_at_ms: Option<u64>,
}

impl ProviderDiagnostics {
    fn disabled(message: &str) -> Self {
        Self {
            state: "disabled".into(),
            configured: false,
            message: Some(message.into()),
            updated_at_ms: None,
        }
    }

    fn unconfigured(message: &str) -> Self {
        Self {
            state: "unconfigured".into(),
            configured: false,
            message: Some(message.into()),
            updated_at_ms: None,
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            state: "error".into(),
            configured: true,
            message: Some(message.into()),
            updated_at_ms: Some(unix_timestamp_ms()),
        }
    }

    fn connected() -> Self {
        Self {
            state: "connected".into(),
            configured: true,
            message: None,
            updated_at_ms: Some(unix_timestamp_ms()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekSnapshot {
    #[serde(flatten)]
    pub meta: ProviderDiagnostics,
    pub available: bool,
    pub currency: String,
    pub total_balance: Option<f64>,
    pub granted_balance: Option<f64>,
    pub topped_up_balance: Option<f64>,
    pub minimum_balance: Option<f64>,
    pub monthly_budget: Option<f64>,
    pub balance_ratio: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageMeter {
    pub key: String,
    pub label: String,
    pub used_percent: f64,
    pub remaining_percent: f64,
    pub status: String,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeSnapshot {
    #[serde(flatten)]
    pub meta: ProviderDiagnostics,
    pub plan: String,
    pub plan_label: String,
    pub plan_price_usd: f64,
    pub meters: Vec<UsageMeter>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravitySnapshot {
    #[serde(flatten)]
    pub meta: ProviderDiagnostics,
    pub command: Option<String>,
    pub meters: Vec<UsageMeter>,
    pub raw_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSnapshot {
    pub refreshed_at_ms: Option<u64>,
    pub refresh_duration_ms: Option<u64>,
    pub deepseek: DeepSeekSnapshot,
    pub opencode: OpenCodeSnapshot,
    pub antigravity: AntigravitySnapshot,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureResponse {
    pub ok: bool,
    pub warnings: Vec<String>,
    pub antigravity_command: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityDetectResponse {
    pub found: bool,
    pub command: Option<String>,
    pub version: Option<String>,
    pub message: String,
}

pub struct ProviderManager {
    settings: AppSettings,
    cache: AiSnapshot,
    cache_at: Option<Instant>,
    refreshing: bool,
    generation: u64,
}

impl ProviderManager {
    pub fn new() -> Self {
        let settings = AppSettings::default();
        Self {
            cache: empty_snapshot(&settings),
            settings,
            cache_at: None,
            refreshing: false,
            generation: 0,
        }
    }

    pub fn mobile_settings(&self) -> MobileDisplaySettings {
        self.settings.mobile.clone()
    }

    pub fn keep_alive_on_close(&self) -> bool {
        self.settings.lan.keep_alive_on_close
    }

    pub fn configure(&mut self, mut settings: AppSettings) -> ConfigureResponse {
        settings.deepseek.api_key = settings.deepseek.api_key.trim().to_string();
        settings.opencode.api_key = settings.opencode.api_key.trim().to_string();
        settings.antigravity.command = settings.antigravity.command.trim().to_string();
        settings.weather.city = settings.weather.city.trim().to_string();
        settings.lan.saved_token = settings.lan.saved_token.trim().to_string();
        if !matches!(
            settings.opencode.plan.as_str(),
            "go" | "go-plus" | "go-teams"
        ) {
            settings.opencode.plan = "go".into();
        }
        if !matches!(settings.mobile.process_layout.as_str(), "split" | "merged") {
            settings.mobile.process_layout = "split".into();
        }
        if !matches!(
            settings.mobile.oled_protection.as_str(),
            "standard" | "strict"
        ) {
            settings.mobile.oled_protection = "standard".into();
        }

        let mut warnings = Vec::new();
        if !settings.deepseek.api_key.is_empty() && !settings.deepseek.api_key.starts_with("sk-") {
            warnings.push("DeepSeek API Key 通常以 sk- 开头，请确认仍在有效状态".into());
        }
        if !settings.opencode.api_key.is_empty() && !settings.opencode.api_key.starts_with("oc_sk_")
        {
            warnings.push("OpenCode Console API Key 通常以 oc_sk_ 开头".into());
        }

        let detected = locate_antigravity(&settings.antigravity.command);
        if settings.antigravity.command.is_empty() {
            if let Some(command) = detected.as_ref() {
                settings.antigravity.command = command.clone();
            }
        }

        let ai_unchanged = self.cache_at.is_some()
            && self.settings.deepseek == settings.deepseek
            && self.settings.opencode == settings.opencode
            && self.settings.antigravity == settings.antigravity;

        self.generation = self.generation.wrapping_add(1);
        self.settings = settings;
        if !ai_unchanged {
            self.cache = empty_snapshot(&self.settings);
            self.cache_at = None;
            self.refreshing = false;
        }

        ConfigureResponse {
            ok: true,
            warnings,
            antigravity_command: detected,
        }
    }

    pub fn snapshot_cached_or_background(
        manager_arc: &Arc<Mutex<Self>>,
        max_age: Duration,
    ) -> Result<AiSnapshot, String> {
        let (should_refresh, generation, settings, cached) = {
            let mut guard = manager_arc
                .lock()
                .map_err(|_| "AI 状态缓存锁失败".to_string())?;
            let expired = guard
                .cache_at
                .map(|at| at.elapsed() >= max_age)
                .unwrap_or(true);
            let should_refresh = expired && !guard.refreshing;
            if should_refresh {
                guard.refreshing = true;
            }
            (
                should_refresh,
                guard.generation,
                guard.settings.clone(),
                guard.cache.clone(),
            )
        };

        if should_refresh {
            let target = Arc::clone(manager_arc);
            std::thread::spawn(move || {
                let fresh = query_all_providers(&settings);
                if let Ok(mut guard) = target.lock() {
                    if guard.generation == generation {
                        guard.cache = fresh;
                        guard.cache_at = Some(Instant::now());
                        guard.refreshing = false;
                    }
                }
            });
        }

        Ok(cached)
    }

    pub fn snapshot(&mut self, force: bool, max_age: Duration) -> AiSnapshot {
        if !force {
            if let Some(cache_at) = self.cache_at {
                if cache_at.elapsed() < max_age {
                    return self.cache.clone();
                }
            }
        }

        let snapshot = query_all_providers(&self.settings);
        self.cache = snapshot.clone();
        self.cache_at = Some(Instant::now());
        self.refreshing = false;
        snapshot
    }
}

fn query_all_providers(settings: &AppSettings) -> AiSnapshot {
    let started = Instant::now();
    let deepseek = &settings.deepseek;
    let opencode = &settings.opencode;
    let antigravity = &settings.antigravity;
    let (deepseek, opencode, antigravity) = std::thread::scope(|scope| {
        let deepseek_handle = scope.spawn(move || query_deepseek(deepseek));
        let opencode_handle = scope.spawn(move || query_opencode(opencode));
        let antigravity_handle = scope.spawn(move || query_antigravity(antigravity));
        (
            deepseek_handle
                .join()
                .unwrap_or_else(|_| DeepSeekSnapshot::error("DeepSeek 查询线程异常退出")),
            opencode_handle.join().unwrap_or_else(|_| {
                OpenCodeSnapshot::error("OpenCode 查询线程异常退出", &OpenCodeSettings::default())
            }),
            antigravity_handle.join().unwrap_or_else(|_| {
                AntigravitySnapshot::error(
                    "Antigravity 查询线程异常退出",
                    &AntigravitySettings::default(),
                )
            }),
        )
    });

    AiSnapshot {
        refreshed_at_ms: Some(unix_timestamp_ms()),
        refresh_duration_ms: Some(started.elapsed().as_millis() as u64),
        deepseek,
        opencode,
        antigravity,
    }
}

fn empty_snapshot(settings: &AppSettings) -> AiSnapshot {
    AiSnapshot {
        refreshed_at_ms: None,
        refresh_duration_ms: None,
        deepseek: if settings.deepseek.enabled {
            DeepSeekSnapshot::unconfigured()
        } else {
            DeepSeekSnapshot::disabled()
        },
        opencode: if settings.opencode.enabled {
            OpenCodeSnapshot::unconfigured(&settings.opencode.plan)
        } else {
            OpenCodeSnapshot::disabled(&settings.opencode.plan)
        },
        antigravity: if settings.antigravity.enabled {
            AntigravitySnapshot::unconfigured()
        } else {
            AntigravitySnapshot::disabled()
        },
    }
}

fn query_deepseek(settings: &DeepSeekSettings) -> DeepSeekSnapshot {
    if !settings.enabled {
        return DeepSeekSnapshot::disabled();
    }
    if settings.api_key.is_empty() {
        return DeepSeekSnapshot::unconfigured();
    }
    let response = match http_client()
        .get(DEEPSEEK_BALANCE_URL)
        .bearer_auth(&settings.api_key)
        .header("Accept", "application/json")
        .send()
    {
        Ok(response) => response,
        Err(error) => return DeepSeekSnapshot::error(format!("DeepSeek 请求失败: {error}")),
    };
    let status = response.status();
    let body = response.text().unwrap_or_default();
    if !status.is_success() {
        return DeepSeekSnapshot::error(http_error_message("DeepSeek", status.as_u16(), &body));
    }
    let value: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => return DeepSeekSnapshot::error(format!("DeepSeek 响应解析失败: {error}")),
    };
    let mut balances = value
        .get("balance_infos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    balances.sort_by_key(|entry| {
        let currency = entry
            .get("currency")
            .and_then(Value::as_str)
            .unwrap_or_default();
        u8::from(currency != "CNY" && currency != "USD")
    });
    let selected = balances
        .iter()
        .find(|entry| entry.get("currency").and_then(Value::as_str) == Some("CNY"))
        .or_else(|| balances.first());
    let currency = selected
        .and_then(|entry| entry.get("currency"))
        .and_then(Value::as_str)
        .unwrap_or("CNY")
        .to_string();
    let total_balance = selected.and_then(|entry| value_as_f64(entry.get("total_balance")));
    let granted_balance = selected.and_then(|entry| value_as_f64(entry.get("granted_balance")));
    let topped_up_balance = selected.and_then(|entry| value_as_f64(entry.get("topped_up_balance")));
    let balance_ratio = match (total_balance, settings.monthly_budget) {
        (Some(balance), Some(budget)) if budget > 0.0 => Some(balance / budget * 100.0),
        _ => None,
    };

    DeepSeekSnapshot {
        meta: ProviderDiagnostics::connected(),
        available: value
            .get("is_available")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        currency,
        total_balance,
        granted_balance,
        topped_up_balance,
        minimum_balance: settings.minimum_balance,
        monthly_budget: settings.monthly_budget,
        balance_ratio,
    }
}

fn query_opencode(settings: &OpenCodeSettings) -> OpenCodeSnapshot {
    if !settings.enabled {
        return OpenCodeSnapshot::disabled(&settings.plan);
    }
    if settings.api_key.is_empty() {
        return OpenCodeSnapshot::unconfigured(&settings.plan);
    }
    let response = match http_client()
        .get(OPENCODE_USAGE_URL)
        .bearer_auth(&settings.api_key)
        .header("Accept", "application/json")
        .send()
    {
        Ok(response) => response,
        Err(error) => {
            return OpenCodeSnapshot::error(format!("OpenCode 请求失败: {error}"), settings)
        }
    };
    let status = response.status();
    let body = response.text().unwrap_or_default();
    if !status.is_success() {
        return OpenCodeSnapshot::error(
            http_error_message("OpenCode", status.as_u16(), &body),
            settings,
        );
    }
    let value: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => {
            return OpenCodeSnapshot::error(format!("OpenCode 响应解析失败: {error}"), settings)
        }
    };
    let usage = value.get("usage").unwrap_or(&value);
    let mut meters = Vec::new();
    for (key, label) in [
        ("rolling", "5 小时"),
        ("weekly", "每周"),
        ("monthly", "每月"),
    ] {
        if let Some(meter_value) = usage.get(key) {
            if let Some(meter) = parse_opencode_meter(key, label, meter_value) {
                meters.push(meter);
            }
        }
    }
    if meters.is_empty() {
        return OpenCodeSnapshot::error(
            "OpenCode 响应中未找到 rolling/weekly/monthly 配额",
            settings,
        );
    }
    let (plan_label, plan_price_usd) = opencode_plan(&settings.plan);
    OpenCodeSnapshot {
        meta: ProviderDiagnostics::connected(),
        plan: settings.plan.clone(),
        plan_label: plan_label.into(),
        plan_price_usd,
        meters,
    }
}

fn parse_opencode_meter(key: &str, label: &str, value: &Value) -> Option<UsageMeter> {
    let used = value_as_f64(value.get("percent"))
        .or_else(|| value_as_f64(value.get("used_percent")))
        .or_else(|| value_as_f64(value.get("usedPercent")))?;
    let used_percent = used.clamp(0.0, 100.0);
    Some(UsageMeter {
        key: key.into(),
        label: label.into(),
        used_percent,
        remaining_percent: 100.0 - used_percent,
        status: value
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("ok")
            .into(),
        resets_at: value
            .get("resetsAt")
            .or_else(|| value.get("resets_at"))
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn query_antigravity(settings: &AntigravitySettings) -> AntigravitySnapshot {
    if !settings.enabled {
        return AntigravitySnapshot::disabled();
    }
    let command = match locate_antigravity(&settings.command) {
        Some(command) => command,
        None => {
            return AntigravitySnapshot::error(
                "未找到 Antigravity CLI。请安装 agy 或在“AI 服务”页填写可执行路径。",
                settings,
            )
        }
    };

    let json_output = match run_program(&command, &["usage", "--json"], COMMAND_TIMEOUT) {
        Ok(output) => output,
        Err(error) => {
            return AntigravitySnapshot::error(
                format!("Antigravity CLI 执行失败: {error}"),
                settings,
            )
        }
    };
    if let Ok(value) = serde_json::from_str::<Value>(&json_output) {
        let meters = parse_antigravity_json(&value);
        if !meters.is_empty() {
            return AntigravitySnapshot {
                meta: ProviderDiagnostics::connected(),
                command: Some(command),
                meters,
                raw_summary: None,
            };
        }
    }

    let text_output =
        run_program(&command, &["usage"], COMMAND_TIMEOUT).unwrap_or_else(|_| json_output.clone());
    let meters = parse_antigravity_text(&text_output);
    if meters.is_empty() {
        return AntigravitySnapshot::error(
            "agy usage 未返回可识别的配额数据，请升级 Antigravity CLI 后重试。",
            settings,
        );
    }
    AntigravitySnapshot {
        meta: ProviderDiagnostics::connected(),
        command: Some(command),
        meters,
        raw_summary: Some(text_output.lines().take(8).collect::<Vec<_>>().join("\n")),
    }
}

fn parse_antigravity_json(value: &Value) -> Vec<UsageMeter> {
    let mut meters = Vec::new();
    walk_antigravity_json(value, None, None, &mut meters);
    let mut seen = std::collections::HashSet::new();
    meters.retain(|meter| seen.insert(meter.key.clone()));
    meters.truncate(8);
    meters
}

fn walk_antigravity_json(
    value: &Value,
    inherited_label: Option<&str>,
    inherited_window: Option<&str>,
    meters: &mut Vec<UsageMeter>,
) {
    match value {
        Value::Array(items) => {
            for item in items {
                walk_antigravity_json(item, inherited_label, inherited_window, meters);
            }
        }
        Value::Object(object) => {
            let label = [
                "displayName",
                "display_name",
                "modelGroup",
                "model_group",
                "group",
                "label",
                "name",
                "model",
                "tier",
            ]
            .iter()
            .find_map(|key| object.get(*key).and_then(Value::as_str))
            .or(inherited_label)
            .unwrap_or("模型配额")
            .to_string();

            if let Some((field, raw_percent)) =
                find_percent_field(object).or_else(|| find_count_ratio_field(object))
            {
                let used_percent = normalize_percent(raw_percent, field);
                let window = inherited_window
                    .map(str::to_string)
                    .or_else(|| window_from_key(field))
                    .unwrap_or_default();
                let reason = format_label(&label, &window);
                meters.push(UsageMeter {
                    key: slugify(&reason),
                    label: reason,
                    used_percent,
                    remaining_percent: 100.0 - used_percent,
                    status: object
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("ok")
                        .into(),
                    resets_at: find_reset_value(object),
                });
            }

            for (key, child) in object {
                if !child.is_object() && !child.is_array() {
                    continue;
                }
                let child_window =
                    window_from_key(key).or_else(|| inherited_window.map(str::to_string));
                walk_antigravity_json(child, Some(&label), child_window.as_deref(), meters);
            }
        }
        _ => {}
    }
}

fn find_percent_field(object: &serde_json::Map<String, Value>) -> Option<(&str, f64)> {
    let mut candidates = Vec::new();
    for (key, value) in object {
        let lower = key.to_ascii_lowercase();
        if !(lower.contains("percent") || lower.ends_with("pct")) {
            continue;
        }
        if let Some(value) = value_as_f64(Some(value)) {
            let priority = if lower.contains("remaining") || lower.contains("left") {
                0
            } else if lower.contains("used") || lower.contains("usage") {
                1
            } else {
                2
            };
            candidates.push((priority, key.as_str(), value));
        }
    }
    candidates.sort_by_key(|candidate| candidate.0);
    candidates
        .first()
        .map(|candidate| (candidate.1, candidate.2))
}

fn find_count_ratio_field(object: &serde_json::Map<String, Value>) -> Option<(&'static str, f64)> {
    let remaining = [
        "remaining",
        "remainingCount",
        "remaining_count",
        "remainingQuota",
        "remaining_quota",
        "left",
    ]
    .iter()
    .find_map(|key| value_as_f64(object.get(*key)))?;
    let total = [
        "limit",
        "total",
        "quota",
        "max",
        "totalCount",
        "total_count",
    ]
    .iter()
    .find_map(|key| value_as_f64(object.get(*key)))?;
    if total <= 0.0 {
        return None;
    }
    let used = ((total - remaining) / total * 100.0).clamp(0.0, 100.0);
    Some(("usedPercent", used))
}

fn normalize_percent(value: f64, field: &str) -> f64 {
    let lower = field.to_ascii_lowercase();
    let mut percent = if (0.0..=1.0).contains(&value) {
        value * 100.0
    } else {
        value
    };
    if lower.contains("remaining") || lower.contains("left") {
        percent = 100.0 - percent;
    }
    percent.clamp(0.0, 100.0)
}

fn find_reset_value(object: &serde_json::Map<String, Value>) -> Option<String> {
    [
        "resetsAt",
        "resets_at",
        "resetAt",
        "reset_at",
        "resetTime",
        "reset_time",
        "expiresAt",
        "expires_at",
    ]
    .iter()
    .find_map(|key| object.get(*key).and_then(Value::as_str))
    .map(str::to_string)
}

fn window_from_key(key: &str) -> Option<String> {
    let lower = key.to_ascii_lowercase().replace(['_', '-', ' '], "");
    if lower.contains("rolling")
        || lower.contains("fivehour")
        || lower.contains("5hour")
        || lower == "5h"
    {
        Some("5 小时".into())
    } else if lower.contains("weekly") || lower.contains("week") {
        Some("每周".into())
    } else if lower.contains("monthly") || lower.contains("month") {
        Some("每月".into())
    } else if lower.contains("daily") || lower.contains("day") {
        Some("每日".into())
    } else {
        None
    }
}

fn parse_antigravity_text(text: &str) -> Vec<UsageMeter> {
    let mut meters = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains('%') {
            continue;
        }
        let Some(percent) = first_percent(trimmed) else {
            continue;
        };
        let lower = trimmed.to_ascii_lowercase();
        let remaining =
            lower.contains("remaining") || lower.contains("left") || trimmed.contains("剩余");
        let used = if remaining { 100.0 - percent } else { percent };
        let window = if lower.contains("5h")
            || lower.contains("5-hour")
            || lower.contains("5 hour")
            || lower.contains("five hour")
        {
            "5 小时"
        } else if lower.contains("weekly") || lower.contains("week") {
            "每周"
        } else if lower.contains("monthly") || lower.contains("month") {
            "每月"
        } else {
            ""
        };
        let label_source = trimmed
            .split("  ")
            .next()
            .unwrap_or(trimmed)
            .split(':')
            .next()
            .unwrap_or(trimmed)
            .trim();
        let label = format_label(label_source, window);
        let resets_at = extract_reset_timestamp(trimmed);
        meters.push(UsageMeter {
            key: slugify(&label),
            label,
            used_percent: used.clamp(0.0, 100.0),
            remaining_percent: (100.0 - used).clamp(0.0, 100.0),
            status: if used >= 100.0 {
                "rate-limited".into()
            } else {
                "ok".into()
            },
            resets_at,
        });
        if meters.len() >= 8 {
            break;
        }
    }
    meters
}

fn first_percent(text: &str) -> Option<f64> {
    let percent_index = text.find('%')?;
    let prefix = &text[..percent_index];
    let start = prefix
        .rfind(|character: char| !character.is_ascii_digit() && character != '.')
        .map(|index| index + 1)
        .unwrap_or(0);
    prefix[start..].trim().parse::<f64>().ok()
}

fn extract_reset_timestamp(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let reset_index = lower.find("reset")?;
    let tail = &text[reset_index..];
    let date_start = tail.find(|character: char| character.is_ascii_digit())?;
    let candidate = tail[date_start..]
        .split_whitespace()
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    if candidate.is_empty() {
        None
    } else {
        Some(candidate)
    }
}

fn format_label(label: &str, window: &str) -> String {
    let label = label.trim().trim_end_matches(':').trim();
    if window.is_empty() || label.contains(window) {
        label.to_string()
    } else {
        format!("{label} · {window}")
    }
}

fn slugify(text: &str) -> String {
    let mut output = String::new();
    for character in text.chars() {
        if character.is_ascii_alphanumeric() {
            output.push(character.to_ascii_lowercase());
        } else if !output.ends_with('-') {
            output.push('-');
        }
    }
    output.trim_matches('-').to_string()
}

impl DeepSeekSnapshot {
    fn disabled() -> Self {
        Self::from_meta(ProviderDiagnostics::disabled("DeepSeek 监控已停用"))
    }

    fn unconfigured() -> Self {
        Self::from_meta(ProviderDiagnostics::unconfigured(
            "尚未配置 DeepSeek API Key",
        ))
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            meta: ProviderDiagnostics::error(message),
            available: false,
            currency: "CNY".into(),
            total_balance: None,
            granted_balance: None,
            topped_up_balance: None,
            minimum_balance: None,
            monthly_budget: None,
            balance_ratio: None,
        }
    }

    fn from_meta(meta: ProviderDiagnostics) -> Self {
        Self {
            meta,
            available: false,
            currency: "CNY".into(),
            total_balance: None,
            granted_balance: None,
            topped_up_balance: None,
            minimum_balance: None,
            monthly_budget: None,
            balance_ratio: None,
        }
    }
}

impl OpenCodeSnapshot {
    fn disabled(plan: &str) -> Self {
        Self::from_meta(ProviderDiagnostics::disabled("OpenCode 监控已停用"), plan)
    }

    fn unconfigured(plan: &str) -> Self {
        Self::from_meta(
            ProviderDiagnostics::unconfigured("尚未配置 OpenCode Console API Key"),
            plan,
        )
    }

    fn error(message: impl Into<String>, settings: &OpenCodeSettings) -> Self {
        let (plan_label, plan_price_usd) = opencode_plan(&settings.plan);
        Self {
            meta: ProviderDiagnostics::error(message),
            plan: settings.plan.clone(),
            plan_label: plan_label.into(),
            plan_price_usd,
            meters: Vec::new(),
        }
    }

    fn from_meta(meta: ProviderDiagnostics, plan: &str) -> Self {
        let (plan_label, plan_price_usd) = opencode_plan(plan);
        Self {
            meta,
            plan: plan.into(),
            plan_label: plan_label.into(),
            plan_price_usd,
            meters: Vec::new(),
        }
    }
}

impl AntigravitySnapshot {
    fn disabled() -> Self {
        Self::from_meta(
            ProviderDiagnostics::disabled("Antigravity 监控已停用"),
            None,
        )
    }

    fn unconfigured() -> Self {
        Self::from_meta(
            ProviderDiagnostics::unconfigured("正在检测 Antigravity CLI"),
            None,
        )
    }

    fn error(message: impl Into<String>, settings: &AntigravitySettings) -> Self {
        Self::from_meta(
            ProviderDiagnostics::error(message),
            (!settings.command.is_empty()).then(|| settings.command.clone()),
        )
    }

    fn from_meta(meta: ProviderDiagnostics, command: Option<String>) -> Self {
        Self {
            meta,
            command,
            meters: Vec::new(),
            raw_summary: None,
        }
    }
}

fn opencode_plan(plan: &str) -> (&'static str, f64) {
    match plan {
        "go-plus" => ("Go Plus", 40.0),
        "go-teams" => ("Go Teams", 20.0),
        _ => ("Go", 10.0),
    }
}

fn http_client() -> Client {
    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .user_agent("Kitova-SysAI/1.0")
        .build()
        .unwrap_or_else(|_| Client::new())
}

fn value_as_f64(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse::<f64>().ok()))
}

fn http_error_message(provider: &str, status: u16, body: &str) -> String {
    let summary = sanitize_body(body);
    if summary.is_empty() {
        format!("{provider} 返回 HTTP {status}")
    } else {
        format!("{provider} 返回 HTTP {status}: {summary}")
    }
}

fn sanitize_body(body: &str) -> String {
    let compact = body.split_whitespace().collect::<Vec<_>>().join(" ");
    compact.chars().take(220).collect()
}

pub fn detect_antigravity(custom: &str) -> AntigravityDetectResponse {
    let Some(command) = locate_antigravity(custom) else {
        return AntigravityDetectResponse {
            found: false,
            command: None,
            version: None,
            message: "未在 PATH 或常见安装目录中找到 agy".into(),
        };
    };
    let version = run_program(&command, &["--version"], Duration::from_secs(2))
        .ok()
        .map(|output| output.lines().next().unwrap_or_default().trim().to_string())
        .filter(|value| !value.is_empty());
    AntigravityDetectResponse {
        found: true,
        command: Some(command.clone()),
        version: version.clone(),
        message: match version {
            Some(version) => format!("已检测到 {command} · {version}"),
            None => format!("已检测到 {command}"),
        },
    }
}

fn locate_antigravity(custom: &str) -> Option<String> {
    if !custom.trim().is_empty() {
        return resolve_command(custom);
    }
    if let Some(command) = which_command("agy") {
        return Some(command);
    }
    let mut candidates = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local);
        candidates.extend([
            base.join("Programs")
                .join("Antigravity")
                .join("bin")
                .join("agy.exe"),
            base.join("Programs").join("Antigravity").join("agy.exe"),
            base.join("Programs")
                .join("antigravity")
                .join("bin")
                .join("agy.exe"),
            base.join("agy").join("bin").join("agy.exe"),
        ]);
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let base = PathBuf::from(home);
        candidates.extend([
            base.join(".antigravity").join("bin").join("agy.exe"),
            base.join(".local").join("bin").join("agy"),
        ]);
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().to_string())
}

fn resolve_command(value: &str) -> Option<String> {
    let path = Path::new(value);
    if path.is_file() {
        return Some(path.to_string_lossy().to_string());
    }
    which_command(value)
}

fn which_command(name: &str) -> Option<String> {
    #[cfg(windows)]
    let finder = ("where.exe", vec![name.to_string()]);
    #[cfg(not(windows))]
    let finder = ("which", vec![name.to_string()]);
    let output = Command::new(finder.0)
        .args(finder.1)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

fn run_program(program: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut command = command_for_program(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动 {program}: {error}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(35));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} 超过 {} 秒未返回", timeout.as_secs()));
            }
            Err(error) => {
                let _ = child.kill();
                return Err(format!("等待 {program} 失败: {error}"));
            }
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("读取 {program} 输出失败: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        Ok(stdout)
    } else if stderr.is_empty() {
        Err(format!("{program} 退出码 {:?}", output.status.code()))
    } else {
        Err(stderr.chars().take(260).collect())
    }
}

#[cfg(windows)]
fn command_for_program(program: &str) -> Command {
    let extension = Path::new(program)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension == "cmd" || extension == "bat" {
        let mut command = Command::new("cmd.exe");
        command.arg("/C").arg("call").arg(program);
        command
    } else {
        Command::new(program)
    }
}

#[cfg(not(windows))]
fn command_for_program(program: &str) -> Command {
    Command::new(program)
}

fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_opencode_meters() {
        let meter = parse_opencode_meter(
            "rolling",
            "5 小时",
            &json!({"status":"ok","percent":30,"resetsAt":"2026-11-21T15:00:00Z"}),
        )
        .expect("meter");
        assert_eq!(meter.used_percent, 30.0);
        assert_eq!(meter.remaining_percent, 70.0);
    }

    #[test]
    fn parses_antigravity_nested_percentages() {
        let value = json!({
            "quotas": [{
                "modelGroup": "Gemini Flash",
                "fiveHour": {"remainingPercent": 80, "resetsAt": "2026-12-11T12:00:00Z"},
                "weekly": {"remainingPercent": 0.4, "resetsAt": "2026-12-15T00:00:00Z"}
            }]
        });
        let meters = parse_antigravity_json(&value);
        assert_eq!(meters.len(), 2);
        assert!(meters[0].label.contains("Gemini Flash"));
        assert!((meters[0].used_percent - 20.0).abs() < f64::EPSILON);
        assert!((meters[1].used_percent - 60.0).abs() < f64::EPSILON);
    }

    #[test]
    fn parses_antigravity_count_quotas() {
        let value = json!({
            "name": "Gemini Pro",
            "window": "weekly",
            "remaining": 188,
            "limit": 600,
            "resetsAt": "2026-12-15T00:00:00Z"
        });
        let meters = parse_antigravity_json(&value);
        assert_eq!(meters.len(), 1);
        assert!((meters[0].used_percent - 68.666_666_666_666_67).abs() < 0.001);
    }

    #[test]
    fn parses_antigravity_text_fallback() {
        let meters = parse_antigravity_text(
            "Gemini Flash · 5 小时  72% remaining  resets 2026-12-11T12:00:00Z\nGemini Pro · weekly  15% used",
        );
        assert_eq!(meters.len(), 2);
        assert!((meters[0].used_percent - 28.0).abs() < f64::EPSILON);
    }

    #[test]
    fn formats_http_error_without_losing_status() {
        let message = http_error_message("Demo", 401, "invalid token");
        assert!(message.contains("HTTP 401"));
        assert!(message.contains("invalid token"));
    }

    #[test]
    fn lan_settings_default_and_preserve_ai_cache_when_unchanged() {
        let parsed: AppSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(parsed.lan_port, 19288);
        assert!(!parsed.lan.auto_start);
        assert!(parsed.lan.keep_alive_on_close);
        assert!(!parsed.lan.remember_token);
        assert!(parsed.lan.saved_token.is_empty());

        let mut manager = ProviderManager::new();
        let initial = AppSettings {
            deepseek: DeepSeekSettings {
                enabled: false,
                ..DeepSeekSettings::default()
            },
            opencode: OpenCodeSettings {
                enabled: false,
                ..OpenCodeSettings::default()
            },
            antigravity: AntigravitySettings {
                enabled: false,
                ..AntigravitySettings::default()
            },
            ..AppSettings::default()
        };
        manager.configure(initial.clone());
        let _ = manager.snapshot(true, Duration::from_secs(60));
        assert!(manager.cache_at.is_some());

        let mut updated = initial;
        updated.lan.auto_start = true;
        updated.lan.remember_token = true;
        manager.configure(updated);
        assert!(manager.cache_at.is_some());
    }
}
