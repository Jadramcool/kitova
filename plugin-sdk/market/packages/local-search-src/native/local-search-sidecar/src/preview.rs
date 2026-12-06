//! 文本和图片的轻量预览。所有内容都由 sidecar 按结果 ID 读取，前端不传路径。

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{Read, Take};
use std::path::Path;

const MAX_TEXT_BYTES: u64 = 256 * 1024;
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub kind: String,
    pub mime: String,
    pub text: Option<String>,
    pub data_url: Option<String>,
    pub size: u64,
    pub truncated: bool,
    pub message: Option<String>,
}

pub fn preview_file(path: &Path) -> Result<FilePreview, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("读取预览信息失败：{error}"))?;
    if metadata.is_dir() {
        return Ok(unsupported(metadata.len(), "文件夹不提供内容预览"));
    }
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if is_text_extension(&extension) {
        return preview_text(path, metadata.len(), &extension);
    }
    if let Some(mime) = image_mime(&extension) {
        if metadata.len() > MAX_IMAGE_BYTES {
            return Ok(unsupported(
                metadata.len(),
                "图片超过 8 MB，已跳过预览；仍可直接打开。",
            ));
        }
        let bytes = fs::read(path).map_err(|error| format!("读取图片失败：{error}"))?;
        let encoded = STANDARD.encode(bytes);
        return Ok(FilePreview {
            kind: "image".into(),
            mime: mime.into(),
            text: None,
            data_url: Some(format!("data:{mime};base64,{encoded}")),
            size: metadata.len(),
            truncated: false,
            message: None,
        });
    }

    Ok(unsupported(
        metadata.len(),
        "当前版本暂不内嵌预览此格式；可使用默认应用打开。",
    ))
}

fn preview_text(path: &Path, size: u64, extension: &str) -> Result<FilePreview, String> {
    let file = File::open(path).map_err(|error| format!("读取文本预览失败：{error}"))?;
    let mut reader: Take<File> = file.take(MAX_TEXT_BYTES + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取文本预览失败：{error}"))?;
    let truncated = bytes.len() as u64 > MAX_TEXT_BYTES;
    if truncated {
        bytes.truncate(MAX_TEXT_BYTES as usize);
    }
    if bytes.iter().take(4096).any(|byte| *byte == 0) && !has_utf16_bom(&bytes) {
        return Ok(unsupported(size, "检测到二进制内容，无法作为文本预览。"));
    }
    Ok(FilePreview {
        kind: "text".into(),
        mime: text_mime(extension).into(),
        text: Some(decode_text(&bytes)),
        data_url: None,
        size,
        truncated,
        message: truncated.then(|| "文件较大，仅显示前 256 KB。".to_string()),
    })
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).to_string()
}

fn has_utf16_bom(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF])
}

fn unsupported(size: u64, message: &str) -> FilePreview {
    FilePreview {
        kind: "unsupported".into(),
        mime: "application/octet-stream".into(),
        text: None,
        data_url: None,
        size,
        truncated: false,
        message: Some(message.into()),
    }
}

fn is_text_extension(extension: &str) -> bool {
    matches!(
        extension,
        "txt"
            | "md"
            | "markdown"
            | "json"
            | "jsonc"
            | "xml"
            | "yaml"
            | "yml"
            | "toml"
            | "ini"
            | "conf"
            | "log"
            | "csv"
            | "tsv"
            | "js"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "jsx"
            | "vue"
            | "svelte"
            | "css"
            | "scss"
            | "less"
            | "html"
            | "htm"
            | "rs"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "kts"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "cs"
            | "php"
            | "rb"
            | "sh"
            | "bash"
            | "zsh"
            | "ps1"
            | "bat"
            | "cmd"
            | "sql"
            | "graphql"
            | "gql"
            | "env"
            | "gitignore"
            | "dockerignore"
            | "editorconfig"
    )
}

fn text_mime(extension: &str) -> &'static str {
    match extension {
        "md" | "markdown" => "text/markdown",
        "json" | "jsonc" => "application/json",
        "xml" | "html" | "htm" | "svg" => "text/xml",
        "css" | "scss" | "less" => "text/css",
        _ => "text/plain",
    }
}

fn image_mime(extension: &str) -> Option<&'static str> {
    match extension {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kitova-local-search-preview-{}-{nonce}-{name}",
            std::process::id()
        ));
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn previews_utf8_text() {
        let path = temp_file("note.md", b"# Hello\nlocal search");
        let preview = preview_file(&path).unwrap();
        let _ = fs::remove_file(path);
        assert_eq!(preview.kind, "text");
        assert!(preview.text.unwrap().contains("Hello"));
    }

    #[test]
    fn previews_png_as_data_url() {
        let path = temp_file("pixel.png", &[0x89, b'P', b'N', b'G']);
        let preview = preview_file(&path).unwrap();
        let _ = fs::remove_file(path);
        assert_eq!(preview.kind, "image");
        assert!(preview
            .data_url
            .unwrap()
            .starts_with("data:image/png;base64,"));
    }

    #[test]
    fn unsupported_binary_returns_message() {
        let path = temp_file("file.bin", &[0, 1, 2, 3]);
        let preview = preview_file(&path).unwrap();
        let _ = fs::remove_file(path);
        assert_eq!(preview.kind, "unsupported");
        assert!(preview.message.is_some());
    }
}
