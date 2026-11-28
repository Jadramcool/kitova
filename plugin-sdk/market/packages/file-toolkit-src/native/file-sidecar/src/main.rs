//! 文件工具箱的原生 sidecar：文件选择、扫描、哈希、批量重命名与重复查找。
//!
//! 协议是 JSON-RPC 2.0 over stdio，每行一个 JSON。所有文件操作只在用户主动
//! 选择或确认后执行；重命名会预检全部目标并在失败时回滚。

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha512};
use walkdir::WalkDir;

const DEFAULT_MAX_FILES: usize = 10_000;
const MAX_SCAN_FILES: usize = 100_000;
const HASH_BUFFER: usize = 1024 * 1024;

fn main() {
    eprintln!("[file-sidecar] 已启动，等待 JSON-RPC 请求…");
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
        let mut out = stdout.lock();
        let _ = writeln!(out, "{response}");
        let _ = out.flush();
    }
}

fn handle_line(line: &str) -> Option<String> {
    let request: Value = serde_json::from_str(line).ok()?;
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
        "pick_files" => pick_files(),
        "pick_folder" => pick_folder(),
        "scan_files" => scan_files(params),
        "hash_files" => hash_files(params),
        "rename_files" => rename_files(params),
        "undo_rename" => undo_rename(params),
        "find_duplicates" => find_duplicates(params),
        "reveal_path" => reveal_path(params),
        other => Err(format!("method not found: {other}")),
    }
}

#[derive(Clone, Debug)]
struct FileEntry {
    path: PathBuf,
    name: String,
    extension: String,
    size: u64,
    modified_ms: u64,
}

impl FileEntry {
    fn from_path(path: PathBuf) -> Result<Self, String> {
        let metadata = fs::metadata(&path)
            .map_err(|error| format!("读取文件信息失败 {}: {error}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!("不是文件：{}", path.display()));
        }
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_string();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let modified_ms = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        Ok(Self {
            path,
            name,
            extension,
            size: metadata.len(),
            modified_ms,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "path": self.path.to_string_lossy(),
            "name": self.name,
            "extension": self.extension,
            "size": self.size,
            "modifiedMs": self.modified_ms,
        })
    }
}

fn path_strings(params: &Value) -> Result<Vec<PathBuf>, String> {
    let Some(items) = params.get("paths").and_then(Value::as_array) else {
        return Err("缺少 paths 参数".into());
    };
    let paths: Vec<PathBuf> = items
        .iter()
        .filter_map(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .collect();
    if paths.is_empty() {
        return Err("paths 不能为空".into());
    }
    Ok(paths)
}

fn allowed_extensions(params: &Value) -> HashSet<String> {
    params
        .get("extensions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|value| value.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|value| !value.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn scan_limit(params: &Value) -> usize {
    params
        .get("maxFiles")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(DEFAULT_MAX_FILES)
        .clamp(1, MAX_SCAN_FILES)
}

fn file_allowed(path: &Path, extensions: &HashSet<String>) -> bool {
    if extensions.is_empty() {
        return true;
    }
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    extensions.contains(&ext)
}

fn collect_files(params: &Value) -> Result<(Vec<FileEntry>, usize, bool), String> {
    let paths = path_strings(params)?;
    let recursive = params
        .get("recursive")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let extensions = allowed_extensions(params);
    let limit = scan_limit(params);
    let mut files = Vec::new();
    let mut skipped = 0usize;
    let mut truncated = false;

    for root in paths {
        let metadata = fs::metadata(&root)
            .map_err(|error| format!("读取路径失败 {}: {error}", root.display()))?;
        if metadata.is_file() {
            if file_allowed(&root, &extensions) {
                if let Ok(entry) = FileEntry::from_path(root) {
                    files.push(entry);
                } else {
                    skipped += 1;
                }
            }
            continue;
        }
        if !metadata.is_dir() {
            skipped += 1;
            continue;
        }

        if recursive {
            for item in WalkDir::new(&root)
                .follow_links(false)
                .max_depth(32)
                .into_iter()
            {
                let Ok(item) = item else {
                    skipped += 1;
                    continue;
                };
                if !item.file_type().is_file() || !file_allowed(item.path(), &extensions) {
                    continue;
                }
                match FileEntry::from_path(item.path().to_path_buf()) {
                    Ok(entry) => {
                        if files.len() >= limit {
                            truncated = true;
                            break;
                        }
                        files.push(entry);
                    }
                    Err(_) => skipped += 1,
                }
            }
        } else {
            let Ok(entries) = fs::read_dir(&root) else {
                skipped += 1;
                continue;
            };
            for item in entries {
                let Ok(item) = item else {
                    skipped += 1;
                    continue;
                };
                let path = item.path();
                if !file_allowed(&path, &extensions) {
                    continue;
                }
                match FileEntry::from_path(path) {
                    Ok(entry) => {
                        if files.len() >= limit {
                            truncated = true;
                            break;
                        }
                        files.push(entry);
                    }
                    Err(_) => skipped += 1,
                }
            }
        }
        if truncated {
            break;
        }
    }
    Ok((files, skipped, truncated))
}

fn pick_files() -> Result<Value, String> {
    let selected = rfd::FileDialog::new()
        .set_title("选择文件")
        .pick_files()
        .unwrap_or_default();
    let files: Vec<Value> = selected
        .into_iter()
        .filter_map(|path| FileEntry::from_path(path).ok())
        .map(|entry| entry.to_json())
        .collect();
    Ok(json!({ "files": files }))
}

fn pick_folder() -> Result<Value, String> {
    let selected = rfd::FileDialog::new().set_title("选择文件夹").pick_folder();
    Ok(json!({
        "path": selected.map(|path| path.to_string_lossy().to_string())
    }))
}

fn scan_files(params: Value) -> Result<Value, String> {
    let (files, skipped, truncated) = collect_files(&params)?;
    Ok(json!({
        "files": files.iter().map(FileEntry::to_json).collect::<Vec<_>>(),
        "skipped": skipped,
        "truncated": truncated,
    }))
}

fn hash_file(path: &Path, algorithm: &str) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("打开文件失败 {}: {error}", path.display()))?;
    let mut buffer = vec![0u8; HASH_BUFFER];
    match algorithm {
        "sha256" => {
            let mut digest = Sha256::new();
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| format!("读取文件失败 {}: {error}", path.display()))?;
                if read == 0 {
                    break;
                }
                digest.update(&buffer[..read]);
            }
            Ok(format!("{:x}", digest.finalize()))
        }
        "sha512" => {
            let mut digest = Sha512::new();
            loop {
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| format!("读取文件失败 {}: {error}", path.display()))?;
                if read == 0 {
                    break;
                }
                digest.update(&buffer[..read]);
            }
            Ok(format!("{:x}", digest.finalize()))
        }
        other => Err(format!("不支持的哈希算法 '{other}'")),
    }
}

fn hash_files(params: Value) -> Result<Value, String> {
    let paths = path_strings(&params)?;
    let algorithm = params
        .get("algorithm")
        .and_then(Value::as_str)
        .unwrap_or("sha256")
        .to_ascii_lowercase();
    if !matches!(algorithm.as_str(), "sha256" | "sha512") {
        return Err(format!("不支持的哈希算法 '{algorithm}'"));
    }
    let results: Vec<Value> = paths
        .into_iter()
        .map(|path| match hash_file(&path, &algorithm) {
            Ok(hash) => {
                let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                json!({
                    "ok": true,
                    "path": path.to_string_lossy(),
                    "hash": hash,
                    "size": size,
                })
            }
            Err(error) => json!({
                "ok": false,
                "path": path.to_string_lossy(),
                "error": error,
            }),
        })
        .collect();
    Ok(json!({ "algorithm": algorithm, "results": results }))
}

fn validate_file_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("文件名不能为空".into());
    }
    if trimmed.chars().any(|ch| {
        ch.is_control() || matches!(ch, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*')
    }) {
        return Err(format!("文件名包含 Windows 非法字符：{name}"));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(format!("文件名不能以点或空格结尾：{name}"));
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "CONIN$",
        "CONOUT$",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return Err(format!("文件名是 Windows 保留名：{name}"));
    }
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn rename_one(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    if to.exists() {
        if same_file(from, to) {
            let temp = from.with_file_name(format!(
                ".kitova-rename-{}-{}",
                std::process::id(),
                from.file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("file")
            ));
            fs::rename(from, &temp).map_err(|error| format!("准备大小写重命名失败: {error}"))?;
            if let Err(error) = fs::rename(&temp, to) {
                let _ = fs::rename(&temp, from);
                return Err(format!("完成大小写重命名失败: {error}"));
            }
            return Ok(());
        }
        return Err(format!("目标已存在：{}", to.display()));
    }
    fs::rename(from, to)
        .map_err(|error| format!("重命名失败 {} → {}: {error}", from.display(), to.display()))
}

fn perform_moves(moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    let mut completed: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (from, to) in moves {
        if let Err(error) = rename_one(from, to) {
            let mut rollback_errors = Vec::new();
            for (done_from, done_to) in completed.iter().rev() {
                if let Err(rollback) = rename_one(done_to, done_from) {
                    rollback_errors.push(rollback);
                }
            }
            if rollback_errors.is_empty() {
                return Err(format!("{error}；已完成的重命名已回滚"));
            }
            return Err(format!("{error}；回滚失败：{}", rollback_errors.join("；")));
        }
        completed.push((from.clone(), to.clone()));
    }
    Ok(())
}

fn rename_files(params: Value) -> Result<Value, String> {
    let Some(items) = params.get("items").and_then(Value::as_array) else {
        return Err("缺少 items 参数".into());
    };
    if items.is_empty() {
        return Err("没有需要重命名的文件".into());
    }
    let mut moves = Vec::with_capacity(items.len());
    let mut targets = HashSet::new();
    for item in items {
        let path = item
            .get("path")
            .and_then(Value::as_str)
            .ok_or("重命名项缺少 path")?;
        let new_name = item
            .get("newName")
            .and_then(Value::as_str)
            .ok_or("重命名项缺少 newName")?;
        validate_file_name(new_name)?;
        let source = PathBuf::from(path);
        if !source.is_file() {
            return Err(format!("源文件不存在：{}", source.display()));
        }
        let parent = source.parent().ok_or("无法确定源文件目录")?;
        let target = parent.join(new_name);
        let key = target.to_string_lossy().to_ascii_lowercase();
        if !targets.insert(key) {
            return Err(format!("多个文件会重命名为同一名称：{new_name}"));
        }
        if target.exists() && !same_file(&source, &target) {
            return Err(format!("目标已存在：{}", target.display()));
        }
        moves.push((source, target));
    }
    perform_moves(&moves)?;
    Ok(json!({
        "moves": moves.iter().map(|(from, to)| json!({
            "from": from.to_string_lossy(),
            "to": to.to_string_lossy(),
        })).collect::<Vec<_>>()
    }))
}

fn undo_rename(params: Value) -> Result<Value, String> {
    let Some(items) = params.get("moves").and_then(Value::as_array) else {
        return Err("缺少 moves 参数".into());
    };
    let mut moves = Vec::with_capacity(items.len());
    for item in items.iter().rev() {
        let from = item
            .get("from")
            .and_then(Value::as_str)
            .ok_or("撤销项缺少 from")?;
        let to = item
            .get("to")
            .and_then(Value::as_str)
            .ok_or("撤销项缺少 to")?;
        let current = PathBuf::from(to);
        let original = PathBuf::from(from);
        if !current.exists() {
            return Err(format!("待撤销文件不存在：{}", current.display()));
        }
        if original.exists() && !same_file(&current, &original) {
            return Err(format!("原路径已被占用：{}", original.display()));
        }
        moves.push((current, original));
    }
    perform_moves(&moves)?;
    Ok(json!({ "restored": moves.len() }))
}

fn find_duplicates(params: Value) -> Result<Value, String> {
    let (files, skipped, truncated) = collect_files(&params)?;
    let mut by_size: BTreeMap<u64, Vec<FileEntry>> = BTreeMap::new();
    for file in files {
        by_size.entry(file.size).or_default().push(file);
    }
    let scanned = by_size.values().map(Vec::len).sum::<usize>();
    let mut groups = Vec::new();
    let mut total_wasted = 0u64;
    for (size, candidates) in by_size {
        if candidates.len() < 2 {
            continue;
        }
        let mut by_hash: BTreeMap<String, Vec<FileEntry>> = BTreeMap::new();
        for file in candidates {
            if let Ok(hash) = hash_file(&file.path, "sha256") {
                by_hash.entry(hash).or_default().push(file);
            }
        }
        for (hash, mut same) in by_hash {
            if same.len() < 2 {
                continue;
            }
            same.sort_by(|a, b| a.path.cmp(&b.path));
            let wasted = size * (same.len() as u64 - 1);
            total_wasted += wasted;
            groups.push(json!({
                "hash": hash,
                "size": size,
                "wastedBytes": wasted,
                "files": same.iter().map(FileEntry::to_json).collect::<Vec<_>>(),
            }));
        }
    }
    groups.sort_by(|left, right| {
        right
            .get("wastedBytes")
            .and_then(Value::as_u64)
            .cmp(&left.get("wastedBytes").and_then(Value::as_u64))
    });
    Ok(json!({
        "groups": groups,
        "totalWastedBytes": total_wasted,
        "scanned": scanned,
        "skipped": skipped,
        "truncated": truncated,
    }))
}

fn reveal_path(params: Value) -> Result<Value, String> {
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or("缺少 path")?;
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err(format!("路径不存在：{}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        let argument = format!("/select,{}", path.display());
        Command::new("explorer.exe")
            .arg(argument)
            .spawn()
            .map_err(|error| format!("打开资源管理器失败: {error}"))?;
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "kitova-file-sidecar-test-{}-{label}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn filename_validation_blocks_windows_paths_and_reserved_names() {
        assert!(validate_file_name("report.pdf").is_ok());
        assert!(validate_file_name("report:final.pdf").is_err());
        assert!(validate_file_name("CON.txt").is_err());
        assert!(validate_file_name("../escape").is_err());
        assert!(validate_file_name("trailing.").is_err());
        assert!(validate_file_name("trailing ").is_err());
        assert!(validate_file_name("control\u{0000}char").is_err());
        assert!(validate_file_name("CONOUT$.txt").is_err());
    }

    #[test]
    fn sha256_matches_the_known_abc_vector() {
        let path = std::env::temp_dir().join(format!(
            "kitova-file-sidecar-test-{}-abc.txt",
            std::process::id()
        ));
        fs::write(&path, b"abc").unwrap();
        let hash = hash_file(&path, "sha256").unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn file_entry_keeps_lowercase_extension() {
        let path = std::env::temp_dir().join(format!(
            "kitova-file-sidecar-test-{}.PDF",
            std::process::id()
        ));
        fs::write(&path, b"x").unwrap();
        let entry = FileEntry::from_path(path.clone()).unwrap();
        let _ = fs::remove_file(path);
        assert_eq!(entry.extension, "pdf");
        assert_eq!(entry.size, 1);
    }

    #[test]
    fn scan_limit_marks_truncated_only_when_another_file_exists() {
        let dir = temp_dir("scan-limit");
        fs::write(dir.join("one.txt"), b"1").unwrap();
        let (files, skipped, truncated) = collect_files(&json!({
            "paths": [dir.to_string_lossy()],
            "recursive": true,
            "extensions": ["txt"],
            "maxFiles": 1
        }))
        .unwrap();
        assert_eq!((files.len(), skipped, truncated), (1, 0, false));

        fs::write(dir.join("two.txt"), b"2").unwrap();
        let (files, skipped, truncated) = collect_files(&json!({
            "paths": [dir.to_string_lossy()],
            "recursive": true,
            "extensions": ["txt"],
            "maxFiles": 1
        }))
        .unwrap();
        assert_eq!((files.len(), skipped, truncated), (1, 0, true));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rename_preflight_failure_does_not_change_earlier_sources() {
        let dir = temp_dir("rename-preflight");
        let first = dir.join("first.txt");
        let second = dir.join("second.txt");
        let occupied = dir.join("occupied.txt");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        fs::write(&occupied, b"occupied").unwrap();

        let error = rename_files(json!({
            "items": [
                { "path": first.to_string_lossy(), "newName": "renamed.txt" },
                { "path": second.to_string_lossy(), "newName": "occupied.txt" }
            ]
        }))
        .unwrap_err();
        assert!(error.contains("目标已存在"));
        assert!(first.exists());
        assert!(second.exists());
        assert!(!dir.join("renamed.txt").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_hash_algorithm_is_rejected_before_reading_files() {
        let error = hash_files(json!({
            "paths": ["definitely-missing.txt"],
            "algorithm": "md5"
        }))
        .unwrap_err();
        assert!(error.contains("不支持的哈希算法"));
    }
}
