//! 快捷面板粘贴内容的一次性交接区。
//!
//! 快捷面板与插件运行在不同 WebView，`File` / `Blob` 不能直接跨窗口传递。
//! 快捷面板先把用户主动粘贴的内容交给宿主，启动插件时再绑定到具体功能；
//! 插件只能按窗口身份一次取走并消费对应令牌。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tauri::{State, WebviewWindow};

use crate::core::quick_input::QuickInputType;

const INPUT_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_ENTRIES: usize = 8;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_FILE_COUNT: usize = 50;
const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const PREVIEW_CHARS: usize = 180;

static NEXT_INPUT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickInputStageInput {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<QuickInputFileInput>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickInputFileInput {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime: String,
    /// 原始文件字节的标准 Base64。
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickInputFileMeta {
    pub name: String,
    pub mime: String,
    pub size: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickInputDescriptor {
    pub id: String,
    pub types: Vec<QuickInputType>,
    pub text_preview: Option<String>,
    pub files: Vec<QuickInputFileMeta>,
    pub total_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickInputFileData {
    pub name: String,
    pub mime: String,
    pub size: usize,
    pub data: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickInputPayload {
    pub id: String,
    pub types: Vec<QuickInputType>,
    pub text: Option<String>,
    pub json: Option<serde_json::Value>,
    pub files: Vec<QuickInputFileData>,
}

#[derive(Debug, Clone)]
struct StoredFile {
    meta: QuickInputFileMeta,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct InputTarget {
    plugin_id: String,
    feature_id: String,
    accepted_types: Vec<QuickInputType>,
}

#[derive(Debug)]
struct StoredInput {
    descriptor: QuickInputDescriptor,
    text: String,
    json: Option<serde_json::Value>,
    files: Vec<StoredFile>,
    target: Option<InputTarget>,
    created_at: Instant,
}

/// 宿主内存中的短期交接区；数据不落盘，插件取走后立即删除。
#[derive(Default)]
pub struct QuickInputStore {
    entries: Mutex<HashMap<String, StoredInput>>,
}

impl QuickInputStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, StoredInput>> {
        self.entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn prune_expired(entries: &mut HashMap<String, StoredInput>) {
        let now = Instant::now();
        entries.retain(|_, entry| now.duration_since(entry.created_at) < INPUT_TTL);
    }

    fn prune_for_insert(entries: &mut HashMap<String, StoredInput>) {
        Self::prune_expired(entries);
        while entries.len() >= MAX_ENTRIES {
            let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, entry)| entry.created_at)
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            entries.remove(&oldest);
        }
    }

    pub fn stage(&self, input: QuickInputStageInput) -> Result<QuickInputDescriptor, String> {
        if input.text.len() > MAX_TEXT_BYTES {
            return Err(format!(
                "粘贴文本超过 {} MB 上限",
                MAX_TEXT_BYTES / 1024 / 1024
            ));
        }
        if input.files.len() > MAX_FILE_COUNT {
            return Err(format!("一次最多粘贴 {MAX_FILE_COUNT} 个文件"));
        }

        let mut files = Vec::with_capacity(input.files.len());
        let mut total_file_bytes = 0usize;
        for (index, file) in input.files.into_iter().enumerate() {
            let bytes = BASE64
                .decode(file.data.trim())
                .map_err(|_| format!("第 {} 个粘贴文件不是有效的 Base64", index + 1))?;
            if bytes.len() > MAX_FILE_BYTES {
                return Err(format!(
                    "单个粘贴文件超过 {} MB 上限",
                    MAX_FILE_BYTES / 1024 / 1024
                ));
            }
            total_file_bytes = total_file_bytes.saturating_add(bytes.len());
            if total_file_bytes > MAX_TOTAL_BYTES {
                return Err(format!(
                    "粘贴文件总大小超过 {} MB 上限",
                    MAX_TOTAL_BYTES / 1024 / 1024
                ));
            }
            files.push(StoredFile {
                meta: QuickInputFileMeta {
                    name: safe_file_name(&file.name, index),
                    mime: safe_mime(&file.mime),
                    size: bytes.len(),
                },
                bytes,
            });
        }

        let text = input.text;
        let trimmed = text.trim();
        let json = if trimmed.is_empty() {
            None
        } else {
            serde_json::from_str(trimmed).ok()
        };
        let types = detect_types(&text, json.is_some(), &files);
        if types.is_empty() {
            return Err("剪贴板中没有可交给插件的文本或文件".to_string());
        }

        let id = new_input_id();
        let text_preview = if trimmed.is_empty() {
            None
        } else {
            Some(
                trimmed
                    .chars()
                    .take(PREVIEW_CHARS)
                    .collect::<String>()
                    .replace(['\r', '\n', '\t'], " "),
            )
        };
        let descriptor = QuickInputDescriptor {
            id: id.clone(),
            types,
            text_preview,
            files: files.iter().map(|file| file.meta.clone()).collect(),
            total_bytes: text.len().saturating_add(total_file_bytes),
        };
        let entry = StoredInput {
            descriptor: descriptor.clone(),
            text,
            json,
            files,
            target: None,
            created_at: Instant::now(),
        };

        let mut entries = self.lock();
        Self::prune_for_insert(&mut entries);
        entries.insert(id, entry);
        Ok(descriptor)
    }

    pub fn bind(
        &self,
        id: &str,
        plugin_id: &str,
        feature_id: &str,
        accepted_types: &[QuickInputType],
    ) -> Result<(), String> {
        let mut entries = self.lock();
        Self::prune_expired(&mut entries);
        let entry = entries
            .get_mut(id)
            .ok_or_else(|| "快捷面板输入已过期或已被使用，请重新粘贴".to_string())?;
        let overlap = compatible_types(&entry.descriptor.types, accepted_types);
        if overlap.is_empty() {
            return Err(format!(
                "功能 '{feature_id}' 没有声明可接收当前粘贴内容（{})",
                type_names(&entry.descriptor.types)
            ));
        }
        if let Some(target) = &entry.target {
            if target.plugin_id != plugin_id || target.feature_id != feature_id {
                return Err("该快捷面板输入已绑定到其他功能，请重新粘贴".to_string());
            }
        }
        entry.target = Some(InputTarget {
            plugin_id: plugin_id.to_string(),
            feature_id: feature_id.to_string(),
            accepted_types: accepted_types.to_vec(),
        });
        Ok(())
    }

    /// 窗口打开失败时回滚一次绑定；保留输入本身，用户可以直接重试。
    ///
    /// 只清掉仍指向本次插件的绑定，避免竞态下误伤后来成功打开的另一个目标。
    pub fn unbind(&self, id: &str, plugin_id: &str, feature_id: &str) {
        let mut entries = self.lock();
        Self::prune_expired(&mut entries);
        let Some(entry) = entries.get_mut(id) else {
            return;
        };
        let matches_target = entry
            .target
            .as_ref()
            .is_some_and(|target| target.plugin_id == plugin_id && target.feature_id == feature_id);
        if matches_target {
            entry.target = None;
        }
    }

    pub fn take(
        &self,
        id: &str,
        plugin_id: &str,
        feature_id: &str,
    ) -> Result<QuickInputPayload, String> {
        let mut entries = self.lock();
        Self::prune_expired(&mut entries);
        let entry = entries
            .get(id)
            .ok_or_else(|| "快捷面板输入已过期或已被使用，请重新粘贴".to_string())?;
        let target = entry
            .target
            .as_ref()
            .ok_or_else(|| "快捷面板输入尚未绑定到插件功能".to_string())?;
        if target.plugin_id != plugin_id || target.feature_id != feature_id {
            return Err("该快捷面板输入不属于当前插件功能".to_string());
        }
        let types = compatible_types(&entry.descriptor.types, &target.accepted_types);
        if types.is_empty() {
            return Err("当前功能没有声明可接收此粘贴内容".to_string());
        }
        let include_text = types
            .iter()
            .any(|kind| matches!(kind, QuickInputType::Text | QuickInputType::Json));
        let include_json = types.contains(&QuickInputType::Json);
        let include_all_files = types.contains(&QuickInputType::Files);
        let include_images = types.contains(&QuickInputType::Images);
        let files = entry
            .files
            .iter()
            .filter(|file| {
                include_all_files || (include_images && file.meta.mime.starts_with("image/"))
            })
            .map(|file| QuickInputFileData {
                name: file.meta.name.clone(),
                mime: file.meta.mime.clone(),
                size: file.meta.size,
                data: BASE64.encode(&file.bytes),
            })
            .collect();
        let text = include_text.then(|| entry.text.clone());
        let json = include_json.then(|| entry.json.clone()).flatten();
        let payload = QuickInputPayload {
            id: id.to_string(),
            types,
            text,
            json,
            files,
        };
        entries.remove(id);
        Ok(payload)
    }
}

fn new_input_id() -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let sequence = NEXT_INPUT_ID.fetch_add(1, Ordering::Relaxed);
    format!("qi-{stamp:x}-{sequence:x}")
}

fn safe_file_name(raw: &str, index: usize) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('.')
        .chars()
        .take(180)
        .collect::<String>();
    if base.is_empty() {
        format!("clipboard-{}", index + 1)
    } else {
        base
    }
}

fn safe_mime(raw: &str) -> String {
    let value = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if value.len() <= 100
        && !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '+' | '-' | '.'))
    {
        value
    } else {
        "application/octet-stream".to_string()
    }
}

fn detect_types(text: &str, is_json: bool, files: &[StoredFile]) -> Vec<QuickInputType> {
    let mut types = Vec::new();
    if !text.trim().is_empty() {
        types.push(QuickInputType::Text);
    }
    if is_json {
        types.push(QuickInputType::Json);
    }
    if !files.is_empty() {
        types.push(QuickInputType::Files);
    }
    if files
        .iter()
        .any(|file| file.meta.mime.starts_with("image/"))
    {
        types.push(QuickInputType::Images);
    }
    types
}

fn compatible_types(
    available: &[QuickInputType],
    accepted: &[QuickInputType],
) -> Vec<QuickInputType> {
    QuickInputType::ALL
        .into_iter()
        .filter(|kind| available.contains(kind) && accepted.contains(kind))
        .collect()
}

fn type_names(types: &[QuickInputType]) -> String {
    types
        .iter()
        .map(|kind| kind.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[tauri::command]
pub fn quick_input_stage(
    window: WebviewWindow,
    store: State<'_, QuickInputStore>,
    input: QuickInputStageInput,
) -> Result<QuickInputDescriptor, String> {
    if window.label() != "quick" {
        return Err("只有快捷面板可以暂存粘贴内容".to_string());
    }
    store.inner().stage(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, mime: &str, bytes: &[u8]) -> QuickInputFileInput {
        QuickInputFileInput {
            name: name.to_string(),
            mime: mime.to_string(),
            data: BASE64.encode(bytes),
        }
    }

    #[test]
    fn detects_json_and_keeps_files_available_to_file_consumers() {
        let store = QuickInputStore::default();
        let descriptor = store
            .stage(QuickInputStageInput {
                text: r#"{"name":"Kitova"}"#.to_string(),
                files: vec![file("shot.png", "image/png", b"png")],
            })
            .unwrap();
        assert_eq!(
            descriptor.types,
            vec![
                QuickInputType::Text,
                QuickInputType::Json,
                QuickInputType::Files,
                QuickInputType::Images
            ]
        );
        assert_eq!(descriptor.files[0].name, "shot.png");
    }

    #[test]
    fn take_is_bound_to_plugin_feature_and_returns_only_accepted_types() {
        let store = QuickInputStore::default();
        let descriptor = store
            .stage(QuickInputStageInput {
                text: "hello".to_string(),
                files: vec![file("shot.png", "image/png", b"png")],
            })
            .unwrap();
        store
            .bind(
                &descriptor.id,
                "image-toolkit",
                "workspace",
                &[QuickInputType::Images],
            )
            .unwrap();

        assert!(store
            .take(&descriptor.id, "other", "workspace")
            .unwrap_err()
            .contains("不属于"));
        let payload = store
            .take(&descriptor.id, "image-toolkit", "workspace")
            .unwrap();
        assert_eq!(payload.types, vec![QuickInputType::Images]);
        assert!(payload.text.is_none());
        assert_eq!(payload.files.len(), 1);
        assert!(store
            .take(&descriptor.id, "image-toolkit", "workspace")
            .is_err());
    }

    #[test]
    fn rejects_functions_that_do_not_accept_any_pasted_type() {
        let store = QuickInputStore::default();
        let descriptor = store
            .stage(QuickInputStageInput {
                text: "hello".to_string(),
                files: Vec::new(),
            })
            .unwrap();
        assert!(store
            .bind(&descriptor.id, "json", "format", &[QuickInputType::Files])
            .is_err());
    }

    #[test]
    fn strips_paths_from_file_names() {
        assert_eq!(safe_file_name(r"C:\Users\me\photo.png", 0), "photo.png");
        assert_eq!(safe_file_name("../photo.png", 0), "photo.png");
    }

    #[test]
    fn unbind_rolls_back_a_failed_launch_without_consuming_input() {
        let store = QuickInputStore::default();
        let descriptor = store
            .stage(QuickInputStageInput {
                text: "hello".to_string(),
                files: Vec::new(),
            })
            .unwrap();
        store
            .bind(&descriptor.id, "json", "format", &[QuickInputType::Text])
            .unwrap();
        store.unbind(&descriptor.id, "json", "format");

        assert!(store
            .take(&descriptor.id, "json", "format")
            .unwrap_err()
            .contains("尚未绑定"));
        store
            .bind(&descriptor.id, "json", "format", &[QuickInputType::Text])
            .unwrap();
        assert_eq!(
            store
                .take(&descriptor.id, "json", "format")
                .unwrap()
                .text
                .as_deref(),
            Some("hello")
        );
    }

    #[test]
    fn bind_and_take_oldest_entry_when_store_is_at_capacity() {
        let store = QuickInputStore::default();
        let mut ids = Vec::new();
        for i in 0..MAX_ENTRIES {
            let desc = store
                .stage(QuickInputStageInput {
                    text: format!("item-{i}"),
                    files: Vec::new(),
                })
                .unwrap();
            ids.push(desc.id);
        }
        store
            .bind(&ids[0], "json", "format", &[QuickInputType::Text])
            .unwrap();
        let taken = store.take(&ids[0], "json", "format").unwrap();
        assert_eq!(taken.text.as_deref(), Some("item-0"));
    }
}
