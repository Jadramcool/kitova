use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024;

pub fn read(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(
        params
            .get("projectPath")
            .and_then(Value::as_str)
            .ok_or("缺少 projectPath")?,
    );
    let requested = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or("缺少 path")?;
    let line = params.get("line").and_then(Value::as_u64).unwrap_or(1) as usize;
    let context = params.get("context").and_then(Value::as_u64).unwrap_or(80) as usize;
    let sdk_root = params
        .get("sdkPath")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);

    let normalized = normalize_source_path(requested);
    let path = if Path::new(&normalized).is_absolute() {
        PathBuf::from(normalized)
    } else {
        project.join(normalized)
    };
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("源码路径无效：{error}"))?;
    if canonical.extension().and_then(|value| value.to_str()) != Some("dart") {
        return Err("只允许读取 Dart 源码".into());
    }
    let metadata = canonical
        .metadata()
        .map_err(|error| format!("读取源码信息失败：{error}"))?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return Err("源码文件超过 2 MiB 限制".into());
    }
    let project_root = project
        .canonicalize()
        .map_err(|error| format!("项目目录无效：{error}"))?;
    let allowed_sdk = sdk_root
        .and_then(|root| root.canonicalize().ok())
        .is_some_and(|root| path_starts_with(&canonical, &root));
    let allowed_pub_cache = pub_cache_roots()
        .into_iter()
        .filter_map(|root| root.canonicalize().ok())
        .any(|root| path_starts_with(&canonical, &root));
    if !path_starts_with(&canonical, &project_root) && !allowed_sdk && !allowed_pub_cache {
        return Err("调试源码不在当前项目或所选 Flutter SDK 内".into());
    }

    let content =
        std::fs::read_to_string(&canonical).map_err(|error| format!("读取源码失败：{error}"))?;
    let all_lines = content.lines().collect::<Vec<_>>();
    let center = line.max(1).min(all_lines.len().max(1));
    let start = center.saturating_sub(context).max(1);
    let end = (center + context).min(all_lines.len());
    let lines = if all_lines.is_empty() {
        Vec::new()
    } else {
        all_lines[start - 1..end]
            .iter()
            .map(|line| line.to_string())
            .collect()
    };
    Ok(json!({
        "path": canonical.to_string_lossy(),
        "startLine": start,
        "endLine": end,
        "line": center,
        "lines": lines,
    }))
}

fn normalize_source_path(value: &str) -> String {
    if let Some(rest) = value.strip_prefix("file:///") {
        return rest.replace('/', "\\");
    }
    value.to_owned()
}

fn path_starts_with(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

fn pub_cache_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("Pub/Cache"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(profile).join(".pub-cache"));
    }
    if let Some(app_data) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(app_data).join("Pub/Cache"));
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_file_uri() {
        assert_eq!(
            normalize_source_path("file:///C:/work/lib/main.dart"),
            r"C:\work\lib\main.dart"
        );
    }
}
