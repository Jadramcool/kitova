use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LAUNCH_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ENV_FILE_BYTES: u64 = 512 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchIssue {
    severity: String,
    field: Option<String>,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchConfiguration {
    id: String,
    name: String,
    #[serde(rename = "type")]
    config_type: String,
    request: String,
    program: String,
    cwd: String,
    args: Vec<String>,
    tool_args: Vec<String>,
    env: HashMap<String, String>,
    env_file: Option<String>,
    vm_service_uri: Option<String>,
    device_id: Option<String>,
    mode: String,
    no_debug: bool,
    stop_on_entry: bool,
    run_via_flutter: bool,
    custom_tool: Option<String>,
    sdk_path: Option<String>,
    raw: Value,
    warnings: Vec<LaunchIssue>,
    unsupported_fields: Vec<String>,
    applicable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchCompound {
    name: String,
    configurations: Vec<String>,
    raw: Value,
    warnings: Vec<LaunchIssue>,
}

pub fn import(params: Value) -> Result<Value, String> {
    let project_path = params
        .get("projectPath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("缺少 projectPath")?;
    let project = PathBuf::from(project_path)
        .canonicalize()
        .map_err(|error| format!("项目目录无效：{error}"))?;
    let workspace = params
        .get("workspacePath")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| PathBuf::from(value).canonicalize().ok());
    let launch_path = locate_launch_file(&project, workspace.as_deref())
        .ok_or_else(|| "未在项目和上层工作区找到 .vscode/launch.json".to_string())?;
    if !launch_path.is_file() {
        return Err(format!("未找到 {}", launch_path.display()));
    }
    let metadata = fs::metadata(&launch_path)
        .map_err(|error| format!("读取 launch.json 元数据失败：{error}"))?;
    if metadata.len() > MAX_LAUNCH_FILE_BYTES {
        return Err(format!(
            "launch.json 超过 {} KiB 导入上限",
            MAX_LAUNCH_FILE_BYTES / 1024
        ));
    }
    let text = fs::read_to_string(&launch_path)
        .map_err(|error| format!("读取 launch.json 失败：{error}"))?;
    let document = parse_jsonc(&text)?;
    let workspace_folder = launch_path
        .parent()
        .and_then(Path::parent)
        .ok_or("无法确定 launch.json 工作区目录")?;
    let configurations_value = document
        .get("configurations")
        .and_then(Value::as_array)
        .ok_or("launch.json 缺少 configurations 数组")?;

    let mut configurations = Vec::with_capacity(configurations_value.len());
    for (index, raw) in configurations_value.iter().enumerate() {
        configurations.push(normalize_configuration(workspace_folder, raw, index)?);
    }
    let compounds = document
        .get("compounds")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(index, raw)| normalize_compound(raw, index))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(json!({
        "path": display_path(&launch_path),
        "projectPath": display_path(&project),
        "workspaceFolder": display_path(workspace_folder),
        "importedAt": now_ms(),
        "version": document.get("version").cloned().unwrap_or(Value::Null),
        "configurations": configurations,
        "compounds": compounds,
        "inputs": document.get("inputs").cloned().unwrap_or_else(|| json!([])),
    }))
}

fn locate_launch_file(project: &Path, workspace: Option<&Path>) -> Option<PathBuf> {
    let mut current = Some(project);
    while let Some(directory) = current {
        if let Some(workspace) = workspace {
            if !is_within(directory, workspace) {
                break;
            }
        }
        let candidate = directory.join(".vscode").join("launch.json");
        if candidate.is_file() {
            return Some(candidate);
        }
        if workspace.is_some_and(|workspace| same_path(directory, workspace)) {
            break;
        }
        current = directory.parent();
    }
    let fallback = project.join(".vscode").join("launch.json");
    fallback.is_file().then_some(fallback)
}

fn is_within(path: &Path, root: &Path) -> bool {
    let path = path.to_string_lossy().to_ascii_lowercase();
    let root = root.to_string_lossy().to_ascii_lowercase();
    let prefix = format!("{root}{}", std::path::MAIN_SEPARATOR);
    path == root || path.starts_with(&prefix)
}

fn same_path(left: &Path, right: &Path) -> bool {
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

fn normalize_configuration(
    project: &Path,
    raw: &Value,
    index: usize,
) -> Result<LaunchConfiguration, String> {
    let object = raw
        .as_object()
        .ok_or_else(|| format!("configurations[{index}] 不是对象"))?;
    let mut warnings = Vec::new();
    let mut unsupported_fields = Vec::new();
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("未命名配置 {}", index + 1));
    let config_type = object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("dart")
        .to_string();
    let request = object
        .get("request")
        .and_then(Value::as_str)
        .unwrap_or("launch")
        .to_ascii_lowercase();
    if request != "launch" && request != "attach" {
        warning(
            &mut warnings,
            Some("request".into()),
            format!("不支持的 request：{request}"),
        );
    }
    if config_type != "dart" && config_type != "flutter" {
        warning(
            &mut warnings,
            Some("type".into()),
            format!("非 Dart/Flutter 启动类型：{config_type}"),
        );
    }

    let tool_args = string_array(object.get("toolArgs"), "toolArgs", &mut warnings);
    let args = string_array(object.get("args"), "args", &mut warnings);
    let detected_device = device_from_tool_args(&tool_args);
    let detected_mode = mode_from_tool_args(&tool_args);
    let direct_device = object
        .get("deviceId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let mode = object
        .get("flutterMode")
        .or_else(|| object.get("mode"))
        .and_then(Value::as_str)
        .map(|value| value.to_ascii_lowercase())
        .filter(|value| matches!(value.as_str(), "debug" | "profile" | "release"))
        .or(detected_mode)
        .unwrap_or_else(|| "debug".into());

    let (program, mut expansion_warnings) =
        expand_vscode_variables(string_value(object.get("program")), project);
    let configured_cwd = expand_vscode_variables(string_value(object.get("cwd")), project).0;
    let cwd = if configured_cwd.trim().is_empty() {
        display_path(project)
    } else {
        normalize_project_relative(project, &configured_cwd)
    };
    warnings.append(&mut expansion_warnings);

    let env_file = object
        .get("envFile")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| expand_vscode_variables(value, project).0);
    let mut env = HashMap::new();
    if let Some(path) = env_file.as_deref() {
        let path = normalize_project_relative(project, path);
        match read_env_file(Path::new(&path)) {
            Ok(values) => env.extend(values),
            Err(error) => warning(
                &mut warnings,
                Some("envFile".into()),
                format!("{error}：{path}"),
            ),
        }
    }
    if let Some(values) = object.get("env").and_then(Value::as_object) {
        for (key, value) in values {
            if let Some(value) = scalar_string(value) {
                env.insert(key.clone(), value);
            } else {
                warning(
                    &mut warnings,
                    Some(format!("env.{key}")),
                    "环境变量值不是字符串，已跳过",
                );
            }
        }
    }

    let vm_service_uri = object
        .get("vmServiceUri")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if request == "attach" && vm_service_uri.is_none() {
        warning(
            &mut warnings,
            Some("vmServiceUri".into()),
            "attach 配置缺少 vmServiceUri，应用后需要补充",
        );
    }
    let sdk_path = object
        .get("flutterSdkPath")
        .or_else(|| object.get("dartSdkPath"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| expand_vscode_variables(value, project).0);
    let custom_tool = object
        .get("customTool")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let no_debug = object
        .get("noDebug")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let stop_on_entry = object
        .get("stopOnEntry")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let run_via_flutter = object
        .get("runViaFlutter")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let known: HashSet<&str> = [
        "name",
        "type",
        "request",
        "program",
        "cwd",
        "args",
        "toolArgs",
        "env",
        "envFile",
        "vmServiceUri",
        "deviceId",
        "flutterMode",
        "mode",
        "noDebug",
        "stopOnEntry",
        "runViaFlutter",
        "customTool",
        "flutterSdkPath",
        "dartSdkPath",
    ]
    .into_iter()
    .collect();
    for field in object.keys() {
        if !known.contains(field.as_str()) {
            unsupported_fields.push(field.clone());
            warning(
                &mut warnings,
                Some(field.clone()),
                "字段已保留在原始配置中，但当前启动器不会应用",
            );
        }
    }

    let applicable = matches!(request.as_str(), "launch" | "attach")
        && matches!(config_type.as_str(), "dart" | "flutter");
    Ok(LaunchConfiguration {
        id: format!("launch-{index}-{}", slug(&name)),
        name,
        config_type,
        request,
        program,
        cwd,
        args,
        tool_args,
        env,
        env_file,
        vm_service_uri,
        device_id: direct_device.or(detected_device),
        mode,
        no_debug,
        stop_on_entry,
        run_via_flutter,
        custom_tool,
        sdk_path,
        raw: raw.clone(),
        warnings,
        unsupported_fields,
        applicable,
    })
}

fn normalize_compound(raw: &Value, index: usize) -> LaunchCompound {
    let object = raw.as_object();
    let name = object
        .and_then(|value| value.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("未命名复合配置")
        .to_owned();
    let mut warnings = Vec::new();
    let configurations = object
        .and_then(|value| value.get("configurations"))
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if configurations.is_empty() {
        warning(
            &mut warnings,
            Some(format!("compounds[{index}].configurations")),
            "复合配置没有可导入的成员",
        );
    }
    if object
        .and_then(|value| value.get("preLaunchTask"))
        .is_some()
    {
        warning(
            &mut warnings,
            Some(format!("compounds[{index}].preLaunchTask")),
            "VS Code 任务不会自动执行",
        );
    }
    LaunchCompound {
        name,
        configurations,
        raw: raw.clone(),
        warnings,
    }
}

fn string_array(
    value: Option<&Value>,
    field: &str,
    warnings: &mut Vec<LaunchIssue>,
) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        if value.is_some() {
            warning(warnings, Some(field.into()), "字段不是字符串数组，已跳过");
        }
        return Vec::new();
    };
    let mut result = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(value) = scalar_string(item) {
            result.push(value);
        } else {
            warning(
                warnings,
                Some(format!("{field}[{index}]")),
                "数组项不是字符串，已跳过",
            );
        }
    }
    result
}

fn string_value(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn warning(warnings: &mut Vec<LaunchIssue>, field: Option<String>, message: impl Into<String>) {
    warnings.push(LaunchIssue {
        severity: "warning".into(),
        field,
        message: message.into(),
    });
}

fn device_from_tool_args(args: &[String]) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if (args[index] == "-d" || args[index] == "--device-id") && index + 1 < args.len() {
            return Some(args[index + 1].clone());
        }
        if let Some(value) = args[index].strip_prefix("--device-id=") {
            return Some(value.to_owned());
        }
        index += 1;
    }
    None
}

fn mode_from_tool_args(args: &[String]) -> Option<String> {
    args.iter().find_map(|arg| match arg.as_str() {
        "--profile" => Some("profile".into()),
        "--release" => Some("release".into()),
        "--debug" => Some("debug".into()),
        _ => None,
    })
}

fn normalize_project_relative(project: &Path, value: &str) -> String {
    let path = PathBuf::from(value);
    let resolved = if path.is_absolute() {
        path
    } else {
        project.join(path)
    };
    display_path(&resolved)
}

fn expand_vscode_variables(value: &str, project: &Path) -> (String, Vec<LaunchIssue>) {
    let project_text = display_path(project);
    let basename = project
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let mut output = value
        .replace("${workspaceFolder}", &project_text)
        .replace("${workspaceFolderBasename}", basename)
        .replace("${pathSeparator}", std::path::MAIN_SEPARATOR_STR);
    let mut warnings = Vec::new();
    let mut unresolved = Vec::new();
    let mut cursor = 0;
    while let Some(start_rel) = output[cursor..].find("${") {
        let start = cursor + start_rel;
        let Some(end_rel) = output[start + 2..].find('}') else {
            break;
        };
        let end = start + 2 + end_rel;
        unresolved.push(output[start..=end].to_owned());
        cursor = end + 1;
    }
    for variable in unresolved {
        warning(
            &mut warnings,
            None,
            format!("VS Code 变量 {variable} 无法在导入时解析，已原样保留"),
        );
    }
    if output.is_empty() {
        output = String::new();
    }
    (output, warnings)
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

fn read_env_file(path: &Path) -> Result<HashMap<String, String>, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("读取 envFile 失败：{error}"))?;
    if metadata.len() > MAX_ENV_FILE_BYTES {
        return Err(format!(
            "envFile 超过 {} KiB 限制",
            MAX_ENV_FILE_BYTES / 1024
        ));
    }
    let text =
        fs::read_to_string(path).map_err(|error| format!("读取 envFile 内容失败：{error}"))?;
    let mut values = HashMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let line = trimmed.strip_prefix("export ").unwrap_or(trimmed);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .or_else(|| {
                value
                    .strip_prefix('\'')
                    .and_then(|value| value.strip_suffix('\''))
            })
            .unwrap_or(value);
        values.insert(key.to_owned(), value.to_owned());
    }
    Ok(values)
}

fn slug(value: &str) -> String {
    let mut output = String::new();
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            output.push(character.to_ascii_lowercase());
        } else if !output.ends_with('-') {
            output.push('-');
        }
    }
    output.trim_matches('-').chars().take(48).collect()
}

fn parse_jsonc(source: &str) -> Result<Value, String> {
    let source = source.trim_start_matches('\u{feff}');
    let without_comments = strip_comments(source)?;
    let without_trailing_commas = strip_trailing_commas(&without_comments);
    serde_json::from_str(&without_trailing_commas)
        .map_err(|error| format!("launch.json JSONC 解析失败：{error}"))
}

fn strip_comments(source: &str) -> Result<String, String> {
    let bytes = source.as_bytes();
    let mut output = Vec::with_capacity(source.len());
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            output.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            output.push(byte);
            index += 1;
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            if index + 1 >= bytes.len() {
                return Err("launch.json 块注释未闭合".into());
            }
            index += 2;
            continue;
        }
        output.push(byte);
        index += 1;
    }
    String::from_utf8(output).map_err(|_| "launch.json 注释清理后不是 UTF-8".into())
}

fn strip_trailing_commas(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut output = Vec::with_capacity(source.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            output.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            output.push(byte);
            index += 1;
            continue;
        }
        if byte == b',' {
            let mut next = index + 1;
            while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                next += 1;
            }
            if next < bytes.len() && matches!(bytes[next], b'}' | b']') {
                index += 1;
                continue;
            }
        }
        output.push(byte);
        index += 1;
    }
    String::from_utf8(output).expect("source was already valid UTF-8")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jsonc_comments_and_trailing_commas() {
        let value = parse_jsonc(
            r#"{
                // comment
                "version": "0.2.0",
                "configurations": [
                    { "name": "开发环境", "type": "dart", },
                ],
            }"#,
        )
        .unwrap();
        assert_eq!(value["configurations"][0]["name"], "开发环境");
    }

    #[test]
    fn derives_device_and_mode_from_tool_args() {
        let args = vec![
            "-d".into(),
            "windows".into(),
            "--profile".into(),
            "--flavor".into(),
            "qa".into(),
        ];
        assert_eq!(device_from_tool_args(&args), Some("windows".into()));
        assert_eq!(mode_from_tool_args(&args), Some("profile".into()));
    }

    #[test]
    fn expands_workspace_variables_and_reports_unknown_ones() {
        let project = Path::new(r"D:\work\app");
        let (value, warnings) =
            expand_vscode_variables("${workspaceFolder}/lib/${input:entry}", project);
        assert!(value.contains(r"D:\work\app"));
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn env_parser_handles_export_and_quotes() {
        let path = std::env::temp_dir().join(format!("kitova-env-{}.env", now_ms()));
        fs::write(
            &path,
            "export API_URL=\"https://example.com\"\nTOKEN='abc'\n",
        )
        .unwrap();
        let values = read_env_file(&path).unwrap();
        assert_eq!(values["API_URL"], "https://example.com");
        assert_eq!(values["TOKEN"], "abc");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn locates_launch_file_from_parent_workspace() {
        let root = std::env::temp_dir().join(format!("kitova-launch-{}", now_ms()));
        let app = root.join("apps").join("demo");
        let launch = root.join(".vscode").join("launch.json");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(launch.parent().unwrap()).unwrap();
        fs::write(&launch, "{}").unwrap();
        assert_eq!(
            locate_launch_file(
                app.canonicalize().unwrap().as_path(),
                Some(&root.canonicalize().unwrap())
            ),
            Some(launch.canonicalize().unwrap())
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn removes_windows_verbatim_prefix_from_display_paths() {
        let project = Path::new(r"\\?\D:\work\repo");
        let value = normalize_project_relative(project, "app_pos");
        assert!(!value.starts_with(r"\\?\"));
        assert!(value.ends_with("app_pos"));
    }
}
