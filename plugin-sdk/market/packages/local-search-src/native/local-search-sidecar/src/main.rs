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

use search::{SearchItem, SearchParams};

struct ResultRegistry {
    prefix: &'static str,
    sequence: u64,
    paths: HashMap<String, PathBuf>,
}

impl ResultRegistry {
    fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            sequence: 0,
            paths: HashMap::new(),
        }
    }

    fn replace(&mut self, items: &mut [SearchItem]) {
        self.paths.clear();
        self.sequence = self.sequence.saturating_add(1);
        for item in items {
            self.sequence = self.sequence.saturating_add(1);
            let id = format!(
                "{}-{:x}-{:x}",
                self.prefix,
                std::process::id(),
                self.sequence
            );
            self.paths.insert(id.clone(), PathBuf::from(&item.path));
            item.id = id;
        }
    }

    fn resolve(&self, id: &str) -> Result<PathBuf, String> {
        self.paths
            .get(id)
            .cloned()
            .ok_or_else(|| "搜索结果已过期，请重新搜索".to_string())
    }

    fn clear(&mut self) {
        self.paths.clear();
        self.sequence = self.sequence.saturating_add(1);
    }
}

static RESULTS: OnceLock<Mutex<ResultRegistry>> = OnceLock::new();
static LAUNCHER_RESULTS: OnceLock<Mutex<ResultRegistry>> = OnceLock::new();

fn results() -> &'static Mutex<ResultRegistry> {
    RESULTS.get_or_init(|| Mutex::new(ResultRegistry::new("ls")))
}

fn launcher_results() -> &'static Mutex<ResultRegistry> {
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
            let mut response = search::search(params)?;
            results()
                .lock()
                .map_err(|_| "搜索结果锁已中毒".to_string())?
                .replace(&mut response.items);
            serde_json::to_value(response).map_err(|error| error.to_string())
        }
        "launcher_search" => {
            let params = serde_json::from_value::<SearchParams>(params)
                .map_err(|error| format!("快捷面板搜索参数无效：{error}"))?;
            let mut response = search::search(params)?;
            launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .replace(&mut response.items);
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
            let path = launcher_results()
                .lock()
                .map_err(|_| "快捷面板结果锁已中毒".to_string())?
                .resolve(&id)?;
            platform::open_path(&path)?;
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
        let mut registry = ResultRegistry::new("ls");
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
        let mut main = ResultRegistry::new("ls");
        let mut launcher = ResultRegistry::new("lsp");
        let mut main_items = vec![item("D:\\main.txt")];
        let mut launcher_items = vec![item("D:\\launcher.txt")];
        main.replace(&mut main_items);
        launcher.replace(&mut launcher_items);

        assert_eq!(
            main.resolve(&main_items[0].id).unwrap(),
            PathBuf::from("D:\\main.txt")
        );
        assert_eq!(
            launcher.resolve(&launcher_items[0].id).unwrap(),
            PathBuf::from("D:\\launcher.txt")
        );
        assert!(main.resolve(&launcher_items[0].id).is_err());
        assert!(launcher.resolve(&main_items[0].id).is_err());
    }

    #[test]
    fn launcher_registry_invalidates_old_ids_when_replaced_or_cleared() {
        let mut registry = ResultRegistry::new("lsp");
        let mut first = vec![item("D:\\first.txt")];
        registry.replace(&mut first);
        let old_id = first[0].id.clone();

        let mut second = vec![item("D:\\second.txt")];
        registry.replace(&mut second);
        assert!(registry.resolve(&old_id).is_err());
        assert!(registry.resolve(&second[0].id).is_ok());

        let current_id = second[0].id.clone();
        registry.clear();
        assert!(registry.resolve(&current_id).is_err());
    }

    #[test]
    fn launcher_clear_does_not_invalidate_main_window_results() {
        let mut main = ResultRegistry::new("ls");
        let mut launcher = ResultRegistry::new("lsp");
        let mut main_items = vec![item("D:\\main.txt")];
        let mut launcher_items = vec![item("D:\\launcher.txt")];
        main.replace(&mut main_items);
        launcher.replace(&mut launcher_items);
        let main_id = main_items[0].id.clone();
        let launcher_id = launcher_items[0].id.clone();

        launcher.clear();

        assert_eq!(
            main.resolve(&main_id).unwrap(),
            PathBuf::from("D:\\main.txt")
        );
        assert!(launcher.resolve(&launcher_id).is_err());
    }

    #[test]
    fn empty_launcher_query_returns_empty_response() {
        let value = dispatch("launcher_search", json!({ "query": "" })).unwrap();
        assert_eq!(value["total"], 0);
        assert_eq!(value["items"].as_array().unwrap().len(), 0);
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
}
