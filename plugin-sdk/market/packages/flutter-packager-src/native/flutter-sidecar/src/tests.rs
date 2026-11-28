use serde_json::{json, Value};
use std::path::PathBuf;
use walkdir::WalkDir;

pub fn discover(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(
        params
            .get("projectPath")
            .and_then(Value::as_str)
            .ok_or("缺少 projectPath")?,
    );
    let test_root = project.join("test");
    if !test_root.is_dir() {
        return Ok(json!({"tests": []}));
    }
    let mut tests = Vec::new();
    for entry in WalkDir::new(&test_root)
        .max_depth(16)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file()
            || entry.path().extension().and_then(|value| value.to_str()) != Some("dart")
        {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if !name.ends_with("_test.dart") {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(&project)
            .unwrap_or_else(|_| entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        let size = entry.metadata().map(|value| value.len()).unwrap_or(0);
        tests.push(json!({
            "path": relative,
            "name": name,
            "size": size,
        }));
    }
    tests.sort_by(|left, right| {
        left.get("path")
            .and_then(Value::as_str)
            .cmp(&right.get("path").and_then(Value::as_str))
    });
    Ok(json!({"tests": tests}))
}
