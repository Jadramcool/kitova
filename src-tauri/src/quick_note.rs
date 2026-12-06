//! 速记：挥手即来的独立便签窗口。
//!
//! 设计取舍：
//! - 关闭前保存速记；再次唤起时从磁盘恢复；
//! - 文本与贴图落在 `app_data/quick-notes.json`，使用原子写避免半截文件；
//! - 贴图只接受常见位图 data URL，拒绝 SVG 等可携带脚本的内容；
//! - 语音优先走 Windows 本机 `System.Speech`，不依赖 WebView 的云端语音权限。

use serde::{Deserialize, Serialize};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, Runtime};

use crate::store::atomic;

pub const WINDOW_LABEL: &str = "quick-note";
const WINDOW_TITLE: &str = "速记";
const WINDOW_WIDTH: f64 = 860.0;
const WINDOW_HEIGHT: f64 = 620.0;
const WINDOW_MIN_WIDTH: f64 = 640.0;
const WINDOW_MIN_HEIGHT: f64 = 460.0;

const STORE_VERSION: u32 = 3;
const MAX_NOTES: usize = 200;
const MAX_TITLE_BYTES: usize = 512;
const MAX_TEXT_BYTES: usize = 200 * 1024;
const MAX_IMAGES_PER_NOTE: usize = 12;
const MAX_IMAGE_DATA_URL_BYTES: usize = 12 * 1024 * 1024;
const MAX_TOTAL_IMAGE_BYTES: usize = 48 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNote {
    #[serde(default)]
    pub id: String,
    /// 正文格式。当前固定为 Markdown；老数据缺字段时按 markdown 读取。
    #[serde(default = "markdown_format")]
    pub format: String,
    /// 独立标题。老版本数据没有该字段时读取为空串，正文不受影响。
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

fn markdown_format() -> String {
    "markdown".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteStore {
    #[serde(default = "store_version")]
    pub version: u32,
    #[serde(default)]
    pub notes: Vec<QuickNote>,
    #[serde(default)]
    pub selected_id: Option<String>,
}

fn store_version() -> u32 {
    STORE_VERSION
}

impl Default for QuickNoteStore {
    fn default() -> Self {
        Self {
            version: STORE_VERSION,
            notes: Vec::new(),
            selected_id: None,
        }
    }
}

fn notes_file<R: Runtime>(app: &AppHandle<R>) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("quick-notes.json"))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn validate_image(data_url: &str) -> Result<usize, String> {
    const PREFIXES: [&str; 5] = [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/jpg;base64,",
        "data:image/webp;base64,",
        "data:image/gif;base64,",
    ];
    if !PREFIXES.iter().any(|p| data_url.starts_with(p)) {
        return Err("贴图格式不受支持，仅支持 PNG / JPEG / WebP / GIF".into());
    }
    if data_url.len() > MAX_IMAGE_DATA_URL_BYTES {
        return Err("单张贴图不能超过 12 MB".into());
    }
    Ok(data_url.len())
}

/// 校验并归一化。坏文件读入后也要能恢复到可用状态，因此这里不直接信任磁盘内容。
fn validate_store(mut store: QuickNoteStore) -> Result<QuickNoteStore, String> {
    if store.notes.len() > MAX_NOTES {
        return Err(format!("速记最多保留 {MAX_NOTES} 条，请先删除部分记录"));
    }
    let mut total_images = 0usize;
    let mut seen = std::collections::HashSet::new();
    for note in &mut store.notes {
        note.id = note.id.trim().to_string();
        if note.id.is_empty() {
            return Err("速记条目的 id 不能为空".into());
        }
        if !seen.insert(note.id.clone()) {
            return Err(format!("速记条目 id 重复：{}", note.id));
        }
        note.format = note.format.trim().to_lowercase();
        if note.format.is_empty() {
            note.format = markdown_format();
        }
        if note.format != "markdown" {
            return Err(format!("不支持的速记正文格式：{}", note.format));
        }
        note.title = note.title.trim().to_string();
        if note.title.len() > MAX_TITLE_BYTES {
            return Err("单条速记标题不能超过 512 字节".into());
        }
        if note.text.len() > MAX_TEXT_BYTES {
            return Err("单条速记文本不能超过 200 KB".into());
        }
        if note.images.len() > MAX_IMAGES_PER_NOTE {
            return Err(format!("单条速记最多附加 {MAX_IMAGES_PER_NOTE} 张贴图"));
        }
        for image in &note.images {
            total_images = total_images.saturating_add(validate_image(image)?);
            if total_images > MAX_TOTAL_IMAGE_BYTES {
                return Err("速记贴图总量不能超过 48 MB".into());
            }
        }
        if note.created_at == 0 {
            note.created_at = note.updated_at.max(now_ms());
        }
        if note.updated_at == 0 {
            note.updated_at = note.created_at;
        }
    }
    store.version = STORE_VERSION;
    if store
        .selected_id
        .as_ref()
        .is_none_or(|id| !store.notes.iter().any(|n| &n.id == id))
    {
        store.selected_id = store.notes.first().map(|n| n.id.clone());
    }
    Ok(store)
}

fn load_from(path: &std::path::Path) -> QuickNoteStore {
    let Ok(text) = std::fs::read_to_string(path) else {
        return QuickNoteStore::default();
    };
    match serde_json::from_str::<QuickNoteStore>(&text) {
        Ok(store) => validate_store(store).unwrap_or_else(|e| {
            eprintln!("[Kitova] 速记数据校验失败，使用空数据: {e}");
            QuickNoteStore::default()
        }),
        Err(e) => {
            eprintln!("[Kitova] 速记数据解析失败，使用空数据: {e}");
            QuickNoteStore::default()
        }
    }
}

fn save_to(path: &std::path::Path, store: QuickNoteStore) -> Result<u64, String> {
    let store = validate_store(store)?;
    let text = serde_json::to_string_pretty(&store).map_err(|e| e.to_string())?;
    atomic::write(path, text).map_err(|e| format!("保存速记失败：{e}"))?;
    Ok(now_ms())
}

#[tauri::command]
pub async fn quick_note_load(app: AppHandle) -> QuickNoteStore {
    tauri::async_runtime::spawn_blocking(move || {
        notes_file(&app)
            .map(|path| load_from(&path))
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn quick_note_save(app: AppHandle, store: QuickNoteStore) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = notes_file(&app)?;
        let _guard = save_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        save_to(&path, store)
    })
    .await
    .map_err(|error| format!("保存速记任务失败：{error}"))?
}

fn save_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn window_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn ensure_window<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    crate::plugin_window::assert_off_main_thread(
        "打开速记窗口",
        crate::plugin_window::main_thread_id(),
    );
    let _guard = window_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if app.get_webview_window(WINDOW_LABEL).is_some() {
        return Ok(());
    }

    tauri::WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/quick-note".into()),
    )
    .title(WINDOW_TITLE)
    .inner_size(WINDOW_WIDTH, WINDOW_HEIGHT)
    .min_inner_size(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT)
    .resizable(true)
    .center()
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()
    .map_err(|e| format!("创建速记窗口失败：{e}"))?;

    Ok(())
}

/// 工具箱与全局热键共用的入口：不可见则显示并聚焦，已可见则收起。
pub fn toggle<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    ensure_window(app)?;
    let window = app
        .get_webview_window(WINDOW_LABEL)
        .ok_or_else(|| "速记窗口没能创建".to_string())?;
    let visible = window.is_visible().unwrap_or(false);
    let minimized = window.is_minimized().unwrap_or(false);
    if should_hide(visible, minimized) {
        window.close().map_err(|e| e.to_string())?;
        return Ok("速记已收起".into());
    }
    // `show()` 不会自动恢复最小化窗口。用户点过标题栏最小化后，热键再次唤起
    // 必须显式 unminimize，否则窗口仍留在任务栏最小化状态，看起来像“没有打开”。
    if minimized {
        window.unminimize().map_err(|e| e.to_string())?;
    }
    window.show().map_err(|e| e.to_string())?;
    let _ = window.set_focus();
    Ok("速记已打开".into())
}

fn should_hide(visible: bool, minimized: bool) -> bool {
    visible && !minimized
}

fn utf16le_base64(script: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((triple >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((triple >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(triple & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn windows_dictation_script() -> &'static str {
    r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Speech
$recognizer = New-Object System.Speech.Recognition.SpeechRecognitionEngine
try {
  $recognizer.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
  $recognizer.SetInputToDefaultAudioDevice()
  $result = $recognizer.Recognize([TimeSpan]::FromSeconds(15))
  if ($null -eq $result -or [string]::IsNullOrWhiteSpace($result.Text)) {
    [Console]::Error.WriteLine('没有识别到语音，请确认麦克风可用并安装中文语音识别语言包')
    exit 2
  }
  [Console]::Out.Write($result.Text)
} finally {
  $recognizer.Dispose()
}
"#
}

fn dictate_once() -> Result<String, String> {
    #[cfg(not(windows))]
    {
        return Err("本机语音听写目前仅支持 Windows".into());
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let encoded = utf16le_base64(windows_dictation_script());
        let output = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-EncodedCommand",
                &encoded,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("启动 Windows 语音识别失败：{e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "Windows 语音识别没有返回结果".into()
            } else {
                stderr
            });
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() {
            return Err("没有识别到语音".into());
        }
        Ok(text)
    }
}

#[tauri::command]
pub async fn quick_note_dictate() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(dictate_once)
        .await
        .map_err(|e| format!("语音识别任务失败：{e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_rejects_unsafe_image_and_keeps_bitmaps() {
        assert!(validate_image("data:image/png;base64,AAAA").is_ok());
        assert!(validate_image("data:image/svg+xml;base64,AAAA").is_err());
        assert!(validate_image("https://example.com/a.png").is_err());
    }

    #[test]
    fn selection_falls_back_to_first_note() {
        let store = QuickNoteStore {
            selected_id: Some("missing".into()),
            notes: vec![QuickNote {
                id: "n1".into(),
                format: "markdown".into(),
                title: "标题".into(),
                text: "hello".into(),
                images: vec![],
                created_at: 1,
                updated_at: 2,
            }],
            ..QuickNoteStore::default()
        };
        assert_eq!(
            validate_store(store).unwrap().selected_id.as_deref(),
            Some("n1")
        );
    }

    #[test]
    fn store_roundtrip_uses_camel_case_and_atomic_file() {
        let dir = std::env::temp_dir().join("kitova-test-quick-note");
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("quick-notes.json");
        let store = QuickNoteStore {
            notes: vec![QuickNote {
                id: "note-1".into(),
                format: "markdown".into(),
                title: "独立标题".into(),
                text: "第一行".into(),
                images: vec![],
                created_at: 10,
                updated_at: 20,
            }],
            selected_id: Some("note-1".into()),
            ..QuickNoteStore::default()
        };
        save_to(&file, store).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"selectedId\""), "{text}");
        assert!(text.contains("\"title\": \"独立标题\""), "{text}");
        assert!(text.contains("\"format\": \"markdown\""), "{text}");
        let loaded = load_from(&file);
        assert_eq!(loaded.notes[0].format, "markdown");
        assert_eq!(loaded.notes[0].title, "独立标题");
        assert_eq!(loaded.notes[0].text, "第一行");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let note = QuickNote {
            id: "same".into(),
            format: "markdown".into(),
            title: String::new(),
            text: String::new(),
            images: vec![],
            created_at: 1,
            updated_at: 1,
        };
        let store = QuickNoteStore {
            notes: vec![note.clone(), note],
            ..QuickNoteStore::default()
        };
        assert!(validate_store(store).is_err());
    }

    #[test]
    fn encoded_command_is_utf16le_base64() {
        assert_eq!(utf16le_base64("A"), "QQA=");
    }

    #[test]
    fn minimized_window_is_restored_instead_of_hidden() {
        assert!(should_hide(true, false));
        assert!(!should_hide(true, true));
        assert!(!should_hide(false, false));
        assert!(!should_hide(false, true));
    }

    #[test]
    fn old_note_without_title_loads_with_empty_title() {
        let note: QuickNote = serde_json::from_str(r#"{"id":"n1","text":"正文"}"#).unwrap();
        assert_eq!(note.format, "markdown");
        assert_eq!(note.title, "");
        assert_eq!(note.text, "正文");
    }

    #[test]
    fn title_is_trimmed_and_size_checked() {
        let mut note = QuickNote {
            id: "n1".into(),
            format: "markdown".into(),
            title: "  标题  ".into(),
            text: String::new(),
            images: vec![],
            created_at: 1,
            updated_at: 1,
        };
        let store = QuickNoteStore {
            notes: vec![note.clone()],
            ..QuickNoteStore::default()
        };
        assert_eq!(validate_store(store).unwrap().notes[0].title, "标题");

        note.title = "x".repeat(MAX_TITLE_BYTES + 1);
        let store = QuickNoteStore {
            notes: vec![note],
            ..QuickNoteStore::default()
        };
        assert!(validate_store(store).is_err());
    }

    #[test]
    fn unsupported_note_format_is_rejected() {
        let note = QuickNote {
            id: "n1".into(),
            format: "html".into(),
            title: String::new(),
            text: "# hi".into(),
            images: vec![],
            created_at: 1,
            updated_at: 1,
        };
        let store = QuickNoteStore {
            notes: vec![note],
            ..QuickNoteStore::default()
        };
        assert!(validate_store(store).is_err());
    }
}
