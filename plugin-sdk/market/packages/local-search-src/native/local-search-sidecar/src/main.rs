//! Everything SDK 轻量本地搜索 sidecar。
//!
//! 协议：JSON-RPC 2.0 over stdio，一行一个对象。stdout 只写协议响应，日志写 stderr。
//!
//! 主 UI 与快捷面板 provider 使用两个独立的结果 registry。快捷面板查询只替换
//! transient launcher registry，不会让主 UI 当前结果的 ID 失效；打开文件也只接受
//! 当前 transient registry 中的 opaque ID。

mod everything;
mod platform;
mod preview;
mod search;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use search::{
    select_launcher_files, short_path, truncate_utf8, LauncherPreferences, SearchError, SearchItem,
    SearchParams,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum LauncherTarget {
    OpenPath(PathBuf),
    OpenWindow(String),
}

struct ResultRegistry<T> {
    prefix: &'static str,
    sequence: u64,
    entries: HashMap<String, T>,
}

impl<T: Clone> ResultRegistry<T> {
    fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            sequence: 0,
            entries: HashMap::new(),
        }
    }

    fn next_id(&mut self) -> String {
        self.sequence = self.sequence.saturating_add(1);
        format!(
            "{}-{:x}-{:x}",
            self.prefix,
            std::process::id(),
            self.sequence
        )
    }

    fn resolve(&self, id: &str) -> Result<T, String> {
        self.entries
            .get(id)
            .cloned()
            .ok_or_else(|| "搜索结果已过期，请重新搜索".to_string())
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.sequence = self.sequence.saturating_add(1);
    }
}

impl ResultRegistry<PathBuf> {
    fn replace(&mut self, items: &mut [SearchItem]) {
        self.entries.clear();
        self.sequence = self.sequence.saturating_add(1);
        for item in items {
            let id = self.next_id();
            self.entries.insert(id.clone(), PathBuf::from(&item.path));
            item.id = id;
        }
    }
}

impl ResultRegistry<LauncherTarget> {
    fn replace_targets(
        &mut self,
        items: Vec<(LauncherTarget, String, Option<String>)>,
    ) -> Vec<Value> {
        self.entries.clear();
        self.sequence = self.sequence.saturating_add(1);
        let mut out = Vec::with_capacity(items.len());
        for (target, title, subtitle) in items {
            let id = self.next_id();
            self.entries.insert(id.clone(), target);
            let mut obj = json!({ "id": id, "title": title });
            if let Some(sub) = subtitle {
                obj["subtitle"] = Value::String(sub);
            }
            out.push(obj);
        }
        out
    }
}

static RESULTS: OnceLock<Mutex<ResultRegistry<PathBuf>>> = OnceLock::new();
static LAUNCHER_RESULTS: OnceLock<Mutex<ResultRegistry<LauncherTarget>>> = OnceLock::new();

fn results() -> &'static Mutex<ResultRegistry<PathBuf>> {
    RESULTS.get_or_init(|| Mutex::new(ResultRegistry::new("ls")))
}

fn launcher_results() -> &'static Mutex<ResultRegistry<LauncherTarget>> {
    LAUNCHER_RESULTS.get_or_init(|| Mutex::new(ResultRegistry::new("lsp")))
}

fn main() {
    eprintln!("[local-search-sidecar] 已启动");
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Some(response) = handle_line(&line) else {
            continue;
        };
        let mut output = stdout.lock();
        if writeln!(output, "{response}").is_err() || output.flush().is_err() {
            break;
        }
    }
}

fn handle_line(line: &str) -> Option<String> {
    let request = serde_json::from_str::<Value>(line).ok()?;
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let response = match dispatch(method, params) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": message }
        }),
    };
    Some(response.to_string())
}

fn dispatch(method: &str, params: Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!("pong")),
        "background_status" => Ok(json!({ "keepAlive": true })),
        "health" => serde_json::to_value(everything::health()).map_err(|error| error.to_string()),
        "launch_client" => {
            let path = platform::launch_client()?;
            Ok(json!({ "clientPath": path }))
        }
        "open_client" => {
            platform::open_client()?;
            Ok(Value::Null)
        }
        "search" => {
            let params = serde_json::from_value::<SearchParams>(params)
                .map_err(|error| format!("搜索参数无效：{error}"))?;
            let mut response = search::search(params).map_err(SearchError::into_message)?;
            results()
                .lock()
                .map_err(|_| "搜索结果锁已中毒".to_string())?
                .replace(&mut response.items);
            serde_json::to_value(response).map_err(|error| error.to_string())
        }
        "launcher_query" => {
            let raw_query = params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if raw_query.is_empty() {
                launcher_results()
                    .lock()
                    .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                    .clear();
                return Ok(json!({ "providerName": "本地搜索", "items": [] }));
            }
            let prefs = LauncherPreferences::from_storage(params.get("storage"));
            let max_results = params
                .get("maxResults")
                .and_then(Value::as_u64)
                .unwrap_or(5)
                .clamp(1, 20) as usize;
            let items = match search::search(SearchParams {
                query: raw_query.clone(),
                match_path: prefs.match_path,
                kind: prefs.kind,
                extensions: prefs.extensions,
                limit: 120,
            }) {
                Ok(response) => build_launcher_entries(
                    &raw_query,
                    response.items,
                    response.total,
                    &prefs.sort_mode,
                    max_results,
                ),
                Err(error) => {
                    if let Some(hint) =
                        build_unavailable_launcher_entries(&raw_query, &error, || {
                            platform::find_client_path_cached().is_some()
                        })
                    {
                        hint
                    } else {
                        return Err(error.into_message());
                    }
                }
            };
            let serialized = launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .replace_targets(items);
            Ok(json!({
                "providerName": "本地搜索",
                "items": serialized
            }))
        }
        "launcher_activate" => {
            let id = required_string(&params, "id")?;
            let target = launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .resolve(&id)?;
            match target {
                LauncherTarget::OpenPath(path) => {
                    platform::open_path(&path)?;
                    Ok(json!({ "action": "handled" }))
                }
                LauncherTarget::OpenWindow(initial_query) => Ok(json!({
                    "action": "openWindow",
                    "featureId": "search",
                    "initialQuery": initial_query
                })),
            }
        }
        "launcher_search" => {
            let params = serde_json::from_value::<SearchParams>(params)
                .map_err(|error| format!("快捷面板搜索参数无效：{error}"))?;
            let mut response = search::search(params).map_err(SearchError::into_message)?;
            let entries = response
                .items
                .iter()
                .map(|item| {
                    (
                        LauncherTarget::OpenPath(PathBuf::from(&item.path)),
                        item.name.clone(),
                        (!item.parent_path.is_empty()).then(|| item.parent_path.clone()),
                    )
                })
                .collect();
            let serialized = launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .replace_targets(entries);
            for (item, obj) in response.items.iter_mut().zip(serialized.iter()) {
                if let Some(id) = obj.get("id").and_then(Value::as_str) {
                    item.id = id.to_string();
                }
            }
            serde_json::to_value(response).map_err(|error| error.to_string())
        }
        "open_entry" => {
            let id = required_string(&params, "id")?;
            let path = results()
                .lock()
                .map_err(|_| "搜索结果锁已中毒".to_string())?
                .resolve(&id)?;
            platform::open_path(&path)?;
            Ok(Value::Null)
        }
        "launcher_open_entry" => {
            let id = required_string(&params, "id")?;
            let target = launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .resolve(&id)?;
            match target {
                LauncherTarget::OpenPath(path) => platform::open_path(&path)?,
                LauncherTarget::OpenWindow(_) => return Err("无效的文件结果 ID".to_string()),
            }
            Ok(Value::Null)
        }
        "launcher_clear" => {
            launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .clear();
            Ok(Value::Null)
        }
        "reveal_entry" => {
            let id = required_string(&params, "id")?;
            let path = results()
                .lock()
                .map_err(|_| "搜索结果锁已中毒".to_string())?
                .resolve(&id)?;
            platform::reveal_path(&path)?;
            Ok(Value::Null)
        }
        "preview_entry" => {
            let id = required_string(&params, "id")?;
            let path = results()
                .lock()
                .map_err(|_| "搜索结果锁已中毒".to_string())?
                .resolve(&id)?;
            serde_json::to_value(preview::preview_file(&path)?).map_err(|error| error.to_string())
        }
        other => Err(format!("method not found: {other}")),
    }
}

fn build_launcher_entries(
    raw_query: &str,
    items: Vec<SearchItem>,
    total: u64,
    sort_mode: &str,
    max_results: usize,
) -> Vec<(LauncherTarget, String, Option<String>)> {
    if total == 0 && items.is_empty() {
        return Vec::new();
    }
    let file_limit = max_results.saturating_sub(1).min(4);
    let selected = select_launcher_files(items, sort_mode, file_limit);
    let mut entries: Vec<(LauncherTarget, String, Option<String>)> = selected
        .into_iter()
        .map(|item| {
            let parent = item.parent_path.trim();
            let subtitle = (!parent.is_empty()).then(|| short_path(parent, 88));
            (
                LauncherTarget::OpenPath(PathBuf::from(&item.path)),
                truncate_utf8(&item.name, 512),
                subtitle,
            )
        })
        .collect();

    if max_results >= 1 {
        let preview_query = short_path(raw_query, 32);
        let subtitle = format!("关键词 “{preview_query}” · 共 {total} 项");
        entries.push((
            LauncherTarget::OpenWindow(raw_query.to_string()),
            "在本地搜索中查看全部结果".to_string(),
            Some(subtitle),
        ));
    }
    entries
}

fn build_unavailable_launcher_entries(
    raw_query: &str,
    error: &SearchError,
    is_installed: impl FnOnce() -> bool,
) -> Option<Vec<(LauncherTarget, String, Option<String>)>> {
    let (title, subtitle) = match error {
        SearchError::ClientUnavailable(_) => {
            if is_installed() {
                (
                    "未启动 Everything".to_string(),
                    "回车打开本地搜索，启动客户端或检查 IPC 设置".to_string(),
                )
            } else {
                (
                    "未检测到完整版 Everything".to_string(),
                    "安装完整版 Everything（非 Lite 版）后可用 · 回车查看详情".to_string(),
                )
            }
        }
        SearchError::DatabaseLoading(_) => (
            "Everything 正在加载索引".to_string(),
            "索引就绪后自动返回结果 · 回车打开本地搜索".to_string(),
        ),
        SearchError::SdkMissing(_) => (
            "本地搜索组件暂不可用".to_string(),
            "缺少 Everything SDK · 回车打开本地搜索查看详情".to_string(),
        ),
        SearchError::InvalidInput(_) | SearchError::Other(_) => return None,
    };

    Some(vec![(
        LauncherTarget::OpenWindow(raw_query.to_string()),
        title,
        Some(subtitle),
    )])
}

fn required_string(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("缺少参数 '{key}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str) -> SearchItem {
        SearchItem {
            id: String::new(),
            name: path.rsplit('\\').next().unwrap_or(path).into(),
            path: path.into(),
            parent_path: String::new(),
            kind: "file".into(),
            extension: String::new(),
            size: 0,
            modified_at: 0,
            available: true,
        }
    }

    #[test]
    fn registry_replaces_old_results_and_resolves_ids() {
        let mut registry = ResultRegistry::<PathBuf>::new("ls");
        let mut first = vec![item("D:\\a.txt")];
        registry.replace(&mut first);
        assert_eq!(
            registry.resolve(&first[0].id).unwrap(),
            PathBuf::from("D:\\a.txt")
        );

        let mut second = vec![item("D:\\b.txt")];
        registry.replace(&mut second);
        assert!(registry.resolve(&first[0].id).is_err());
        assert_eq!(
            registry.resolve(&second[0].id).unwrap(),
            PathBuf::from("D:\\b.txt")
        );
    }

    #[test]
    fn launcher_registry_does_not_replace_main_registry() {
        let mut main = ResultRegistry::<PathBuf>::new("ls");
        let mut launcher = ResultRegistry::<LauncherTarget>::new("lsp");
        let mut main_items = vec![item("D:\\main.txt")];
        main.replace(&mut main_items);
        let launcher_items = launcher.replace_targets(vec![(
            LauncherTarget::OpenPath(PathBuf::from("D:\\launcher.txt")),
            "launcher.txt".into(),
            None,
        )]);
        let launcher_id = launcher_items[0]["id"].as_str().unwrap().to_string();

        assert_eq!(
            main.resolve(&main_items[0].id).unwrap(),
            PathBuf::from("D:\\main.txt")
        );
        assert_eq!(
            launcher.resolve(&launcher_id).unwrap(),
            LauncherTarget::OpenPath(PathBuf::from("D:\\launcher.txt"))
        );
        assert!(main.resolve(&launcher_id).is_err());
        assert!(launcher.resolve(&main_items[0].id).is_err());
    }

    #[test]
    fn launcher_registry_invalidates_old_ids_when_replaced_or_cleared() {
        let mut registry = ResultRegistry::<LauncherTarget>::new("lsp");
        let first = registry.replace_targets(vec![(
            LauncherTarget::OpenPath(PathBuf::from("D:\\first.txt")),
            "first.txt".into(),
            None,
        )]);
        let old_id = first[0]["id"].as_str().unwrap().to_string();

        let second = registry.replace_targets(vec![(
            LauncherTarget::OpenPath(PathBuf::from("D:\\second.txt")),
            "second.txt".into(),
            None,
        )]);
        let current_id = second[0]["id"].as_str().unwrap().to_string();
        assert!(registry.resolve(&old_id).is_err());
        assert!(registry.resolve(&current_id).is_ok());

        registry.clear();
        assert!(registry.resolve(&current_id).is_err());
    }

    #[test]
    fn launcher_clear_does_not_invalidate_main_window_results() {
        let mut main = ResultRegistry::<PathBuf>::new("ls");
        let mut launcher = ResultRegistry::<LauncherTarget>::new("lsp");
        let mut main_items = vec![item("D:\\main.txt")];
        main.replace(&mut main_items);
        let launcher_items = launcher.replace_targets(vec![(
            LauncherTarget::OpenPath(PathBuf::from("D:\\launcher.txt")),
            "launcher.txt".into(),
            None,
        )]);
        let main_id = main_items[0].id.clone();
        let launcher_id = launcher_items[0]["id"].as_str().unwrap().to_string();

        launcher.clear();

        assert_eq!(
            main.resolve(&main_id).unwrap(),
            PathBuf::from("D:\\main.txt")
        );
        assert!(launcher.resolve(&launcher_id).is_err());
    }

    #[test]
    fn empty_launcher_query_returns_empty_response() {
        let value = dispatch("launcher_query", json!({ "query": "" })).unwrap();
        assert_eq!(value["providerName"], "本地搜索");
        assert_eq!(value["items"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn background_status_enables_keep_alive() {
        let value = dispatch("background_status", json!({})).unwrap();
        assert_eq!(value["keepAlive"], true);
    }

    #[test]
    fn build_launcher_entries_caps_files_and_appends_open_window_item() {
        let sample: Vec<SearchItem> = (1..=6)
            .map(|idx| SearchItem {
                id: String::new(),
                name: format!("doc-{idx}.pdf"),
                path: format!("D:\\Docs\\doc-{idx}.pdf"),
                parent_path: "D:\\Docs".into(),
                kind: "file".into(),
                extension: "pdf".into(),
                size: 100,
                modified_at: idx as u64,
                available: true,
            })
            .collect();
        let entries = build_launcher_entries("doc", sample, 12, "modified_desc", 5);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0].1, "doc-6.pdf");
        assert_eq!(entries[4].0, LauncherTarget::OpenWindow("doc".to_string()));
        assert_eq!(entries[4].1, "在本地搜索中查看全部结果");
        assert_eq!(entries[4].2.as_deref(), Some("关键词 “doc” · 共 12 项"));

        let empty = build_launcher_entries("none", Vec::new(), 0, "modified_desc", 5);
        assert!(empty.is_empty());
    }

    #[test]
    fn missing_entry_id_is_rejected() {
        assert!(required_string(&json!({}), "id").is_err());
    }

    #[test]
    fn ping_has_a_json_rpc_response() {
        let response = handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":null}"#)
            .expect("response");
        let value: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(value["result"], "pong");
    }

    #[test]
    fn unavailable_everything_becomes_friendly_launcher_hint() {
        let not_running = build_unavailable_launcher_entries(
            "鹅鹅鹅",
            &SearchError::ClientUnavailable("Everything 客户端未运行，或 IPC 不可用".into()),
            || true,
        )
        .expect("should return hint");
        assert_eq!(not_running.len(), 1);
        assert_eq!(
            not_running[0].0,
            LauncherTarget::OpenWindow("鹅鹅鹅".to_string())
        );
        assert_eq!(not_running[0].1, "未启动 Everything");
        assert!(not_running[0]
            .2
            .as_deref()
            .unwrap()
            .contains("打开本地搜索"));

        let not_installed = build_unavailable_launcher_entries(
            "report",
            &SearchError::ClientUnavailable("Everything 客户端未运行，或 IPC 不可用".into()),
            || false,
        )
        .expect("should return hint");
        assert_eq!(not_installed[0].1, "未检测到完整版 Everything");

        let loading = build_unavailable_launcher_entries(
            "report",
            &SearchError::DatabaseLoading("loading".into()),
            || true,
        )
        .expect("should return hint");
        assert_eq!(loading[0].1, "Everything 正在加载索引");

        let sdk_missing = build_unavailable_launcher_entries(
            "report",
            &SearchError::SdkMissing("missing".into()),
            || true,
        )
        .expect("should return hint");
        assert_eq!(sdk_missing[0].1, "本地搜索组件暂不可用");

        assert!(build_unavailable_launcher_entries(
            "report",
            &SearchError::InvalidInput("too long".into()),
            || true
        )
        .is_none());
    }
}
