use super::*;
use std::hash::{Hash, Hasher};

pub(super) fn config_auto_hot_reload(session: &Session) -> bool {
    session.config.auto_hot_reload
        && session.config.mode == "debug"
        && session.config.attach_uri.is_none()
}

pub(super) fn watch_sources(session: &Arc<Session>) {
    let project = PathBuf::from(&session.config.project_path);
    let roots = source_roots(&project);
    let mut last = source_fingerprint(&roots);
    thread::sleep(Duration::from_millis(800));
    loop {
        let snapshot = session.snapshot();
        if matches!(snapshot.state.as_str(), "ended" | "failed" | "stopping") {
            return;
        }
        if snapshot.state != "running" {
            thread::sleep(Duration::from_millis(800));
            continue;
        }
        let next = source_fingerprint(&roots);
        if next == last {
            thread::sleep(Duration::from_millis(900));
            continue;
        }

        // Coalesce editor write batches before compiling.
        thread::sleep(Duration::from_millis(600));
        last = source_fingerprint(&roots);
        if session.snapshot().state != "running" {
            continue;
        }
        session
            .logs
            .lock()
            .unwrap()
            .push("system", "检测到 Dart 文件保存，执行自动热重载".into());
        session.runtime.lock().unwrap().operation = Some("hotReload".into());
        let result = session.request(
            "hotReload",
            json!({"reason":"save"}),
            Duration::from_secs(90),
        );
        session.runtime.lock().unwrap().operation = None;
        match result {
            Ok(_) => session
                .logs
                .lock()
                .unwrap()
                .push("system", "自动热重载完成".into()),
            Err(error) => session
                .logs
                .lock()
                .unwrap()
                .push("error", format!("自动热重载失败：{error}")),
        }
    }
}

fn source_fingerprint(roots: &[PathBuf]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut count = 0_usize;
    'roots: for root in roots {
        for entry in walkdir::WalkDir::new(root)
            .max_depth(32)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if !entry.file_type().is_dir() {
                    return true;
                }
                !matches!(
                    entry.file_name().to_string_lossy().as_ref(),
                    "build"
                        | ".dart_tool"
                        | ".git"
                        | ".fvm"
                        | ".idea"
                        | ".vscode"
                        | "windows"
                        | "android"
                        | "ios"
                        | "linux"
                        | "macos"
                        | "web"
                        | "node_modules"
                )
            })
            .flatten()
        {
            if !entry.file_type().is_file()
                || entry.path().extension().and_then(|value| value.to_str()) != Some("dart")
            {
                continue;
            }
            count += 1;
            if count > 20_000 {
                break 'roots;
            }
            entry.path().to_string_lossy().hash(&mut hasher);
            if let Ok(metadata) = entry.metadata() {
                metadata.len().hash(&mut hasher);
                if let Ok(modified) = metadata.modified() {
                    if let Ok(duration) = modified.duration_since(UNIX_EPOCH) {
                        duration.as_nanos().hash(&mut hasher);
                    }
                }
            }
        }
    }
    hasher.finish()
}

fn source_roots(project: &Path) -> Vec<PathBuf> {
    let primary = project.join("lib");
    let mut roots = vec![if primary.is_dir() {
        primary
    } else {
        project.to_path_buf()
    }];
    let config_path = project.join(".dart_tool/package_config.json");
    let Ok(text) = std::fs::read_to_string(&config_path) else {
        return roots;
    };
    let Ok(config) = serde_json::from_str::<Value>(&text) else {
        return roots;
    };
    let Some(packages) = config.get("packages").and_then(Value::as_array) else {
        return roots;
    };
    for package in packages {
        let Some(root_uri) = package.get("rootUri").and_then(Value::as_str) else {
            continue;
        };
        let Some(path) = package_root(&config_path, root_uri) else {
            continue;
        };
        let lower = path.to_string_lossy().to_ascii_lowercase();
        if lower.contains("pub-cache") || lower.contains("pub\\cache") || lower.contains("hosted") {
            continue;
        }
        let lib_dir = path.join("lib");
        let watch_path = if lib_dir.is_dir() { lib_dir } else { path };
        if !roots.iter().any(|root| root == &watch_path) {
            roots.push(watch_path);
        }
    }
    roots
}

fn package_root(config_path: &Path, root_uri: &str) -> Option<PathBuf> {
    let decoded = percent_decode(root_uri);
    let path = if let Some(rest) = decoded.strip_prefix("file:///") {
        PathBuf::from(rest.replace('/', "\\"))
    } else if decoded.starts_with("file://") {
        PathBuf::from(decoded.trim_start_matches("file://"))
    } else {
        config_path.parent()?.join(decoded)
    };
    path.canonicalize().ok()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &value[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                output.push(byte);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}
