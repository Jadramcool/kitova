//! 搜索语义：构造 Everything 查询、限制候选、补充按需元数据并做轻量排序。

use crate::everything::{classify_query_error, with_api, EverythingError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

const MAX_QUERY_CHARS: usize = 512;
const MAX_EXTENSIONS: usize = 12;
const HARD_RESULT_LIMIT: u32 = 200;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchParams {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub match_path: bool,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

impl Default for SearchParams {
    fn default() -> Self {
        Self {
            query: String::new(),
            match_path: false,
            kind: default_kind(),
            extensions: Vec::new(),
            limit: default_limit(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub parent_path: String,
    pub kind: String,
    pub extension: String,
    pub size: u64,
    pub modified_at: u64,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub items: Vec<SearchItem>,
    pub total: u64,
    pub truncated: bool,
    pub elapsed_ms: u64,
}

#[derive(Debug)]
struct Candidate {
    item: SearchItem,
    score: u32,
    path_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    InvalidInput(String),
    SdkMissing(String),
    ClientUnavailable(String),
    DatabaseLoading(String),
    Other(String),
}

impl SearchError {
    pub fn into_message(self) -> String {
        match self {
            Self::InvalidInput(message)
            | Self::SdkMissing(message)
            | Self::ClientUnavailable(message)
            | Self::DatabaseLoading(message)
            | Self::Other(message) => message,
        }
    }
}

impl From<EverythingError> for SearchError {
    fn from(error: EverythingError) -> Self {
        match error {
            EverythingError::SdkMissing(message) => Self::SdkMissing(message),
            EverythingError::ClientUnavailable(message) => Self::ClientUnavailable(message),
            EverythingError::DatabaseLoading(message) => Self::DatabaseLoading(message),
            EverythingError::LockPoisoned(message) | EverythingError::Sdk(message) => {
                Self::Other(message)
            }
        }
    }
}

pub fn search(params: SearchParams) -> Result<SearchResponse, SearchError> {
    let started = Instant::now();
    let query = params.query.trim();
    if query.is_empty() {
        return Ok(SearchResponse {
            items: Vec::new(),
            total: 0,
            truncated: false,
            elapsed_ms: 0,
        });
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(SearchError::InvalidInput(format!(
            "搜索词不能超过 {MAX_QUERY_CHARS} 个字符"
        )));
    }

    let effective_limit = params.limit.clamp(1, HARD_RESULT_LIMIT);
    let candidate_limit = (effective_limit * 6).clamp(160, 800);
    let everything_query = build_query(query, &params.kind, &params.extensions);

    let raw = with_api(|api| {
        api.reset();
        api.configure(&everything_query, params.match_path, candidate_limit);
        if !api.query() {
            return Err(classify_query_error(
                api.last_error(),
                api.version(),
                api.db_loaded(),
            ));
        }
        let total = api.total_results();
        let count = api.result_count();
        let mut rows = Vec::with_capacity(count as usize);
        for index in 0..count {
            let Some(name) = api.result_file_name(index) else {
                continue;
            };
            let path_part = api.result_path(index).unwrap_or_default();
            rows.push((name, path_part));
        }
        Ok((total, rows))
    })?;

    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for (name, path_part) in raw.1 {
        let path = if path_part.is_empty() {
            PathBuf::from(&name)
        } else {
            Path::new(&path_part).join(&name)
        };
        let path_string = path.to_string_lossy().to_string();
        let path_key = path_string.to_lowercase();
        if !seen.insert(path_key.clone()) {
            continue;
        }

        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let parent_path = path
            .parent()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        let score = rank_match(query, &name, &path_string, params.match_path);

        candidates.push(Candidate {
            item: SearchItem {
                id: String::new(),
                name,
                path: path_string,
                parent_path,
                kind: "file".into(),
                extension,
                size: 0,
                modified_at: 0,
                available: true,
            },
            score,
            path_key,
        });
    }

    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| {
                left.item
                    .name
                    .to_lowercase()
                    .cmp(&right.item.name.to_lowercase())
            })
            .then_with(|| left.path_key.cmp(&right.path_key))
    });

    let items = candidates
        .into_iter()
        .take(effective_limit as usize)
        .filter_map(|candidate| {
            let path = Path::new(&candidate.item.path);
            let metadata = fs::metadata(path).ok();
            let is_dir = metadata.as_ref().is_some_and(|value| value.is_dir());
            if params.kind.eq_ignore_ascii_case("file") && is_dir {
                return None;
            }
            if params.kind.eq_ignore_ascii_case("folder") && !is_dir {
                return None;
            }
            let size = metadata
                .as_ref()
                .filter(|value| value.is_file())
                .map_or(0, fs::Metadata::len);
            let modified_at = metadata
                .as_ref()
                .and_then(|value| value.modified().ok())
                .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |value| value.as_millis() as u64);
            Some(SearchItem {
                kind: if is_dir { "folder" } else { "file" }.into(),
                size,
                modified_at,
                available: metadata.is_some(),
                ..candidate.item
            })
        })
        .collect::<Vec<_>>();

    Ok(SearchResponse {
        truncated: u64::from(raw.0) > items.len() as u64,
        total: u64::from(raw.0),
        items,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn build_query(query: &str, kind: &str, extensions: &[String]) -> String {
    let normalized_kind = kind.trim().to_ascii_lowercase();
    let mut parts = Vec::new();
    if normalized_kind == "file" {
        parts.push("file:".to_string());
    } else if normalized_kind == "folder" {
        parts.push("folder:".to_string());
    }
    parts.push(query.to_string());

    let extensions = normalize_extensions(extensions);
    if !extensions.is_empty() {
        parts.push(format!("ext:{}", extensions.join(";")));
    }
    parts.join(" ")
}

fn normalize_extensions(extensions: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    for extension in extensions.iter().take(MAX_EXTENSIONS) {
        let value = extension
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        if value.is_empty() || value.len() > 32 {
            continue;
        }
        if !value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '*' | '?')
        }) {
            continue;
        }
        if !result.contains(&value) {
            result.push(value);
        }
    }
    result
}

fn rank_match(query: &str, name: &str, path: &str, match_path: bool) -> u32 {
    let query = query.trim().to_lowercase();
    let name = name.to_lowercase();
    let path = path.to_lowercase();
    if name == query {
        return 1_000;
    }
    if name.starts_with(&query) {
        return 850;
    }
    if name.contains(&query) {
        return 700;
    }
    let terms = query.split_whitespace().filter(|term| !term.is_empty());
    if terms.clone().all(|term| name.contains(term)) {
        return 620;
    }
    if match_path && path.contains(&query) {
        return 420;
    }
    let matched_terms = terms.filter(|term| path.contains(term)).count();
    if matched_terms > 0 {
        return 260 + matched_terms.min(40) as u32;
    }
    120
}

fn default_kind() -> String {
    "all".into()
}

fn default_limit() -> u32 {
    80
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherPreferences {
    pub kind: String,
    pub extensions: Vec<String>,
    pub match_path: bool,
    pub sort_mode: String,
}

impl LauncherPreferences {
    pub fn from_storage(storage: Option<&Value>) -> Self {
        let category = storage
            .and_then(|v| v.get("category"))
            .and_then(Value::as_str)
            .unwrap_or("all");
        let (kind, extensions) = category_filter(category);
        let match_path = storage
            .and_then(|v| v.get("matchPath"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let sort_mode = match storage
            .and_then(|v| v.get("sortMode"))
            .and_then(Value::as_str)
        {
            Some("relevance" | "modified_desc" | "name_asc" | "size_desc") => storage
                .and_then(|v| v.get("sortMode"))
                .and_then(Value::as_str)
                .unwrap_or("modified_desc")
                .to_string(),
            _ => "modified_desc".to_string(),
        };
        Self {
            kind,
            extensions,
            match_path,
            sort_mode,
        }
    }
}

fn category_filter(category: &str) -> (String, Vec<String>) {
    let ext = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect();
    match category {
        "folder" => ("folder".into(), Vec::new()),
        "excel" => ("file".into(), ext(&["xls", "xlsx", "csv"])),
        "word" => ("file".into(), ext(&["doc", "docx", "rtf"])),
        "ppt" => ("file".into(), ext(&["ppt", "pptx"])),
        "pdf" => ("file".into(), ext(&["pdf"])),
        "image" => (
            "file".into(),
            ext(&[
                "png", "jpg", "jpeg", "bmp", "gif", "webp", "ico", "psd", "ai", "svg",
            ]),
        ),
        "video" => (
            "file".into(),
            ext(&[
                "mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "ogv",
            ]),
        ),
        "audio" => (
            "file".into(),
            ext(&["mp3", "wav", "flac", "aac", "ogg", "m4a", "opus", "wma"]),
        ),
        "archive" => (
            "file".into(),
            ext(&["zip", "rar", "7z", "gz", "tar", "bz2", "xz"]),
        ),
        _ => ("all".into(), Vec::new()),
    }
}

pub fn is_sensitive_extension(extension: &str) -> bool {
    let normalized = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "exe" | "msi" | "bat" | "cmd" | "ps1" | "vbs" | "js" | "jar" | "lnk"
    )
}

pub fn sort_search_items(items: &mut [SearchItem], sort_mode: &str) {
    if sort_mode == "relevance" {
        return;
    }
    items.sort_by(|left, right| {
        let primary = match sort_mode {
            "modified_desc" => right.modified_at.cmp(&left.modified_at),
            "size_desc" => right.size.cmp(&left.size),
            _ => Ordering::Equal,
        };
        primary.then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
}

fn normalized_path_key(path: &str) -> String {
    let replaced = path.trim().replace('/', "\\");
    let mut out = String::with_capacity(replaced.len());
    let mut prev_sep = false;
    for ch in replaced.chars() {
        if ch == '\\' {
            if !prev_sep {
                out.push(ch);
            }
            prev_sep = true;
        } else {
            prev_sep = false;
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

pub fn select_launcher_files(
    mut items: Vec<SearchItem>,
    sort_mode: &str,
    limit: usize,
) -> Vec<SearchItem> {
    if limit == 0 {
        return Vec::new();
    }
    sort_search_items(&mut items, sort_mode);
    let mut selected = Vec::new();
    let mut seen_paths = HashSet::new();
    for item in items {
        if !item.available || item.name.is_empty() {
            continue;
        }
        if item.kind == "file" && is_sensitive_extension(&item.extension) {
            continue;
        }
        let key = normalized_path_key(&item.path);
        if key.is_empty() || !seen_paths.insert(key) {
            continue;
        }
        selected.push(item);
        if selected.len() >= limit {
            break;
        }
    }
    selected
}

pub fn short_path(path: &str, max_chars: usize) -> String {
    let count = path.chars().count();
    if count <= max_chars {
        return path.to_string();
    }
    let tail_len = ((max_chars as f64) * 0.58).floor().max(24.0) as usize;
    let skip = count.saturating_sub(tail_len);
    let tail: String = path.chars().skip(skip).collect();
    format!("…{tail}")
}

pub fn truncate_utf8(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    let ellipsis = "…";
    if max_bytes <= ellipsis.len() {
        return String::new();
    }
    let mut end = max_bytes - ellipsis.len();
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ellipsis}", &value[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_adds_kind_and_extension_filters() {
        let query = build_query(
            "report",
            "file",
            &[".PDF".into(), "docx".into(), "bad;ext".into()],
        );
        assert_eq!(query, "file: report ext:pdf;docx");
    }

    #[test]
    fn exact_name_outranks_prefix_and_path() {
        let exact = rank_match("report", "report", "D:\\docs\\report", false);
        let prefix = rank_match("report", "report-final", "D:\\docs\\report-final", false);
        let path = rank_match("report", "summary", "D:\\report\\summary.pdf", true);
        assert!(exact > prefix);
        assert!(prefix > path);
    }

    #[test]
    fn empty_query_returns_empty_response() {
        let response = search(SearchParams::default()).unwrap();
        assert!(response.items.is_empty());
        assert_eq!(response.total, 0);
    }

    #[test]
    fn launcher_selection_filters_sensitive_sorts_and_deduplicates() {
        let sample = vec![
            SearchItem {
                id: "1".into(),
                name: "setup.exe".into(),
                path: "D:\\Downloads\\setup.exe".into(),
                parent_path: "D:\\Downloads".into(),
                kind: "file".into(),
                extension: "exe".into(),
                size: 100,
                modified_at: 900,
                available: true,
            },
            SearchItem {
                id: "2".into(),
                name: "old.pdf".into(),
                path: "D:\\Docs\\old.pdf".into(),
                parent_path: "D:\\Docs".into(),
                kind: "file".into(),
                extension: "pdf".into(),
                size: 100,
                modified_at: 200,
                available: true,
            },
            SearchItem {
                id: "3".into(),
                name: "new.pdf".into(),
                path: "D:\\Docs\\new.pdf".into(),
                parent_path: "D:\\Docs".into(),
                kind: "file".into(),
                extension: "pdf".into(),
                size: 100,
                modified_at: 500,
                available: true,
            },
            SearchItem {
                id: "4".into(),
                name: "new.pdf".into(),
                path: "d:/docs/new.pdf".into(),
                parent_path: "D:\\Docs".into(),
                kind: "file".into(),
                extension: "pdf".into(),
                size: 100,
                modified_at: 500,
                available: true,
            },
        ];
        let picked = select_launcher_files(sample, "modified_desc", 4);
        assert_eq!(picked.len(), 2);
        assert_eq!(picked[0].name, "new.pdf");
        assert_eq!(picked[1].name, "old.pdf");
    }

    #[test]
    fn launcher_preferences_parse_category_match_path_and_sort_mode() {
        let prefs = LauncherPreferences::from_storage(Some(&serde_json::json!({
            "category": "pdf",
            "matchPath": true,
            "sortMode": "name_asc"
        })));
        assert_eq!(prefs.kind, "file");
        assert_eq!(prefs.extensions, vec!["pdf"]);
        assert!(prefs.match_path);
        assert_eq!(prefs.sort_mode, "name_asc");
    }
}
