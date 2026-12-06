//! 搜索语义：构造 Everything 查询、限制候选、补充按需元数据并做轻量排序。

use crate::everything::{sdk_error_message, with_api};
use serde::{Deserialize, Serialize};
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

pub fn search(params: SearchParams) -> Result<SearchResponse, String> {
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
        return Err(format!("搜索词不能超过 {MAX_QUERY_CHARS} 个字符"));
    }

    let effective_limit = params.limit.clamp(1, HARD_RESULT_LIMIT);
    let candidate_limit = (effective_limit * 6).clamp(160, 800);
    let everything_query = build_query(query, &params.kind, &params.extensions);

    let raw = with_api(|api| {
        api.reset();
        api.configure(&everything_query, params.match_path, candidate_limit);
        if !api.query() {
            return Err(sdk_error_message(api.last_error()));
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
}
