//! Flutter Packager 的原生 sidecar。
//!
//! 能力包括：扫描 Flutter 工程、异步运行自定义命令、Git 快捷操作、Windows
//! release 产物检测，以及复用项目 NSIS 脚本或生成通用 NSIS 安装包。

mod adb;
mod android_compat;
mod dap;
mod launch;
mod log;
mod package;
mod process;
mod sdk;
mod session;
mod source;
mod task;
#[path = "tests.rs"]
mod test_discovery;

use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

fn main() {
    eprintln!("[flutter-sidecar] 已启动，等待 JSON-RPC 请求…");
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
    task::cleanup();
    session::cleanup();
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
        "pick_folder" => pick_folder(
            if params.get("purpose").and_then(Value::as_str) == Some("sdk") {
                "选择 Flutter SDK 根目录"
            } else {
                "选择 Flutter 项目根目录"
            },
        ),
        "list_sdks" => {
            let saved: Vec<String> = serde_json::from_value(params["paths"].clone())
                .map_err(|error| format!("SDK 路径列表无效：{error}"))?;
            Ok(json!(sdk::discover_sdks(&saved)))
        }
        "launch_config_import" => launch::import(params),
        "scan_projects" => scan_projects(params),
        "task_start" => task::start_task(params),
        "task_poll" => task::poll_task(params),
        "task_cancel" => task::cancel_task(params),
        "task_list" => task::list_tasks(),
        "task_remove" => task::remove_task(params),
        "tests_discover" => test_discovery::discover(params),
        "source_read" => source::read(params),
        "session_start" => session::start_session(params),
        "session_poll" => session::poll_session(params),
        "session_action" => session::session_action(params),
        "session_request" => session::session_request(params),
        "session_open_devtools" => session::open_devtools(params),
        "session_open_devtools_external" => session::open_devtools_external(params),
        "session_network_profile" => session::network_profile(params),
        "session_network_request_detail" => session::network_request_detail(params),
        "session_network_clear" => session::clear_network_profile(params),
        "session_list" => session::list_sessions(),
        "session_remove" => session::remove_session(params),
        "resolve_sdk" => resolve_sdk(params),
        "git_status" => git_status(params),
        "git_action" => git_action(params),
        "list_devices" => list_devices(params),
        "adb_status" => adb::status(params),
        "adb_pair" => adb::pair(params),
        "adb_connect" => adb::connect(params),
        "adb_disconnect" => adb::disconnect(params),
        "adb_restart" => adb::restart(params),
        "adb_tcpip" => adb::tcpip(params),
        "adb_qr_start" => adb::qr_start(params),
        "adb_qr_poll" => adb::qr_poll(params),
        "adb_qr_pair" => adb::qr_pair(params),
        "adb_qr_cancel" => adb::qr_cancel(params),
        "package_start" => package::start(params),
        "package_poll" => package::poll(params),
        "package_cancel" => package::cancel(params),
        "artifact_archive" => package::archive(params),
        "artifact_delete" => package::delete(params),
        "reveal_path" => reveal_path(params),
        other => Err(format!("method not found: {other}")),
    }
}

fn required_string(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("缺少 {key}"))
}

fn pick_folder(title: &str) -> Result<Value, String> {
    let path = rfd::FileDialog::new().set_title(title).pick_folder();
    Ok(json!({
        "path": path.map(|value| value.to_string_lossy().to_string())
    }))
}

pub(crate) fn parse_pubspec(path: &Path) -> (String, String, String) {
    let mut name = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .unwrap_or("flutter-project")
        .to_string();
    let mut version = String::new();
    let mut description = String::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("name:") {
                name = value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
            } else if let Some(value) = line.strip_prefix("version:") {
                version = value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
            } else if let Some(value) = line.strip_prefix("description:") {
                description = value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
            }
        }
    }
    (name, version, description)
}

fn git_capture(cwd: &Path, args: &[&str]) -> Result<(i32, String), String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|error| format!("运行 git 失败：{error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((
        output.status.code().unwrap_or(-1),
        format!("{stdout}{stderr}").trim().to_string(),
    ))
}

fn git_string(cwd: &Path, args: &[&str]) -> String {
    git_capture(cwd, args)
        .ok()
        .filter(|(code, _)| *code == 0)
        .map(|(_, output)| output)
        .unwrap_or_default()
}

fn git_summary(project: &Path) -> Value {
    let repo_root = git_string(project, &["rev-parse", "--show-toplevel"]);
    if repo_root.is_empty() {
        return json!({
            "isRepo": false,
            "repoRoot": null,
            "branch": null,
            "dirty": 0,
            "lastCommit": null,
        });
    }
    let root = PathBuf::from(&repo_root);
    let branch = git_string(&root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let porcelain = git_string(&root, &["status", "--porcelain=v1"]);
    let dirty = porcelain
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    let last_commit = git_string(&root, &["log", "-1", "--format=%h %s"]);
    json!({
        "isRepo": true,
        "repoRoot": repo_root,
        "branch": branch,
        "dirty": dirty,
        "lastCommit": last_commit,
    })
}

fn should_skip(path: &Path) -> bool {
    path.components().any(|component| {
        matches!(
            component.as_os_str().to_string_lossy().as_ref(),
            "build"
                | ".dart_tool"
                | "node_modules"
                | ".git"
                | "target"
                | "windows"
                | "android"
                | "ios"
                | "linux"
                | "macos"
                | "web"
        )
    })
}

fn scan_projects(params: Value) -> Result<Value, String> {
    let root = PathBuf::from(required_string(&params, "root")?);
    if !root.is_dir() {
        return Err(format!("目录不存在：{}", root.display()));
    }
    let root_has_pubspec = root.join("pubspec.yaml").is_file();
    let mut projects = Vec::new();
    if !root_has_pubspec {
        let has_windows = root.join("windows").is_dir();
        let release = package::find_release_dir(&root);
        projects.push(json!({
            "path": root.to_string_lossy(),
            "name": root.file_name().and_then(|value| value.to_str()).unwrap_or("workspace"),
            "version": "",
            "description": "项目根目录（工作区）",
            "kind": "workspace",
            "hasAndroid": false,
            "hasIos": false,
            "hasWindows": has_windows,
            "releaseDir": release.map(|path| path.to_string_lossy().to_string()),
            "exePath": Value::Null,
            "installerScript": Value::Null,
            "installerKind": "none",
            "installers": package::list_installer_files(&root),
            "artifacts": package::list_packaging_artifacts(&root),
            "git": git_summary(&root),
        }));
    }
    for item in WalkDir::new(&root)
        .max_depth(4)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| !should_skip(entry.path()))
    {
        let Ok(item) = item else { continue };
        if item.file_name() != "pubspec.yaml" || !item.file_type().is_file() {
            continue;
        }
        let Some(project_path) = item.path().parent() else {
            continue;
        };
        let (name, version, description) = parse_pubspec(item.path());
        let has_windows = project_path.join("windows").is_dir();
        let has_android = project_path.join("android").is_dir();
        let has_ios = project_path.join("ios").is_dir();
        let has_linux = project_path.join("linux").is_dir();
        let has_macos = project_path.join("macos").is_dir();
        let has_web = project_path.join("web").is_dir();
        let kind = if has_windows || has_android || has_ios || has_linux || has_macos || has_web {
            "app"
        } else {
            "library"
        };
        let release = package::find_release_dir(project_path);
        let exe = release
            .as_deref()
            .and_then(|path| package::find_exe(path, &name))
            .map(|path| path.to_string_lossy().to_string());
        let installer = package::find_installer_script(project_path);
        projects.push(json!({
            "path": project_path.to_string_lossy(),
            "name": name,
            "version": version,
            "description": description,
            "kind": kind,
            "hasAndroid": has_android,
            "hasIos": has_ios,
            "hasWindows": has_windows,
            "releaseDir": release.map(|path| path.to_string_lossy().to_string()),
            "exePath": exe,
            "installerScript": installer.as_ref().map(|(path, _)| path.to_string_lossy().to_string()),
            "installerKind": installer.as_ref().map(|(_, kind)| *kind).unwrap_or("none"),
            "installers": package::list_installer_files(project_path),
            "artifacts": package::list_packaging_artifacts(project_path),
            "git": git_summary(project_path),
        }));
    }
    projects.sort_by(|left, right| {
        let rank = |item: &Value| match item.get("kind").and_then(Value::as_str) {
            Some("workspace") => 0,
            Some("app") => 1,
            _ => 2,
        };
        rank(left).cmp(&rank(right)).then_with(|| {
            left.get("name")
                .and_then(Value::as_str)
                .cmp(&right.get("name").and_then(Value::as_str))
        })
    });
    Ok(json!({ "root": root.to_string_lossy(), "projects": projects }))
}

fn resolve_sdk(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    let explicit = params.get("sdkPath").and_then(Value::as_str);
    let sdk = sdk::resolve_sdk(&project, explicit)?;
    Ok(json!({
        "path": sdk.project_path(),
        "source": sdk.source,
        "version": sdk.version,
    }))
}

fn parse_devices_json(output: &str) -> Result<Vec<Value>, String> {
    let start = output
        .find('[')
        .ok_or("flutter devices 没有返回 JSON 数组")?;
    let end = output.rfind(']').ok_or("flutter devices 返回内容不完整")?;
    if end < start {
        return Err("flutter devices 返回的 JSON 范围无效".into());
    }
    let parsed: Value = serde_json::from_str(&output[start..=end])
        .map_err(|error| format!("解析 flutter devices 输出失败：{error}"))?;
    let Some(items) = parsed.as_array() else {
        return Err("flutter devices 输出不是数组".into());
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_str)?;
            let name = item.get("name").and_then(Value::as_str).unwrap_or(id);
            let platform = item
                .get("platformType")
                .or_else(|| item.get("targetPlatform"))
                .or_else(|| item.get("platform"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let emulator = item
                .get("emulator")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let supported = item
                .get("isSupported")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            Some(json!({
                "id": id,
                "name": name,
                "platform": platform,
                "emulator": emulator,
                "sdk": item.get("sdk").and_then(Value::as_str),
                "isSupported": supported,
                "capabilities": item.get("capabilities").cloned().unwrap_or(Value::Null),
            }))
        })
        .collect())
}

fn list_devices(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    if !project.is_dir() {
        return Err(format!("工程目录不存在：{}", project.display()));
    }
    let sdk = sdk::resolve_sdk(&project, params.get("sdkPath").and_then(Value::as_str))?;
    let mut command = sdk.command()?;
    command
        .args(["devices", "--machine"])
        .current_dir(&project)
        .envs(sdk::environment_for_sdk(&sdk)?);
    let output = command
        .output()
        .map_err(|error| format!("执行 flutter devices 失败：{error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let devices = parse_devices_json(&stdout)
        .or_else(|_| parse_devices_json(&stderr))
        .map_err(|error| {
            format!(
                "解析 flutter devices 失败：{error}\nstdout: {}\nstderr: {}",
                stdout.trim(),
                stderr.trim()
            )
        })?;
    if !output.status.success() && devices.is_empty() {
        return Err(format!(
            "flutter devices 失败：{}",
            if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            }
        ));
    }
    Ok(json!({
        "devices": devices,
        "sdk": {
            "path": sdk.project_path(),
            "source": sdk.source,
            "version": sdk.version,
        }
    }))
}

fn git_status(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    let summary = git_summary(&project);
    if !summary
        .get("isRepo")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(json!({ "summary": summary, "files": [], "branches": [] }));
    }
    let root = PathBuf::from(
        summary
            .get("repoRoot")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let porcelain = git_string(&root, &["status", "--porcelain=v1"]);
    let files: Vec<Value> = porcelain
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(300)
        .map(|line| {
            let status = line.get(..2).unwrap_or("").trim().to_string();
            let path = line.get(3..).unwrap_or(line).to_string();
            json!({ "status": status, "path": path })
        })
        .collect();
    let branches = git_string(&root, &["branch", "--format=%(refname:short)"])
        .lines()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let upstream = git_string(
        &root,
        &[
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
    );
    let ahead_behind = git_string(
        &root,
        &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
    );
    Ok(json!({
        "summary": summary,
        "files": files,
        "branches": branches,
        "upstream": upstream,
        "aheadBehind": ahead_behind,
    }))
}

fn git_action(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    let action = required_string(&params, "action")?;
    let repo_root = git_string(&project, &["rev-parse", "--show-toplevel"]);
    if repo_root.is_empty() {
        return Err("当前项目不在 Git 仓库中".into());
    }
    let root = PathBuf::from(repo_root);
    let (code, output) = match action.as_str() {
        "fetch" => git_capture(&root, &["fetch", "--prune"]),
        "pull" => git_capture(&root, &["pull", "--ff-only"]),
        "push" => git_capture(&root, &["push"]),
        "commit" => {
            let message = required_string(&params, "message")?;
            if message.trim().is_empty() {
                return Err("提交信息不能为空".into());
            }
            let stage_all = params
                .get("stageAll")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if stage_all {
                let (add_code, add_output) = git_capture(&root, &["add", "-A"])?;
                if add_code != 0 {
                    return Ok(json!({
                        "ok": false,
                        "code": add_code,
                        "output": add_output,
                        "status": git_status(json!({ "projectPath": root.to_string_lossy() }))?,
                    }));
                }
            }
            git_capture(&root, &["commit", "-m", &message])
        }
        "checkout" => {
            let branch = required_string(&params, "branch")?;
            git_capture(&root, &["checkout", &branch])
        }
        other => return Err(format!("不支持的 Git 操作：{other}")),
    }?;
    Ok(json!({
        "ok": code == 0,
        "code": code,
        "output": output,
        "status": git_status(json!({ "projectPath": root.to_string_lossy() }))?,
    }))
}

fn reveal_path(params: Value) -> Result<Value, String> {
    let path = PathBuf::from(required_string(&params, "path")?);
    if !path.exists() {
        return Err(format!("路径不存在：{}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        let target = reveal_directory(&path)
            .ok_or_else(|| format!("无法确定文件所在目录：{}", path.display()))?;
        open_directory(&target)?;
    }
    Ok(Value::Null)
}

#[cfg(target_os = "windows")]
fn open_directory(path: &Path) -> Result<(), String> {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }

    let operation = OsStr::new("open")
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let file = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            1,
        )
    };
    if result > 32 {
        Ok(())
    } else {
        Err(format!("打开资源管理器失败：ShellExecuteW 返回 {result}"))
    }
}

fn reveal_directory(path: &Path) -> Option<PathBuf> {
    let target = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()?.to_path_buf()
    };
    target.is_dir().then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pubspec_name_and_version() {
        let dir = std::env::temp_dir().join(format!("kitova-flutter-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pubspec.yaml");
        fs::write(&path, "name: app_demo\nversion: 1.2.3+456\n").unwrap();
        let (name, version, _) = parse_pubspec(&path);
        let _ = fs::remove_dir_all(dir);
        assert_eq!(name, "app_demo");
        assert_eq!(version, "1.2.3+456");
    }

    #[test]
    fn skips_build_artifacts_when_scanning() {
        assert!(should_skip(Path::new(r"D:\demo\build\windows")));
        assert!(should_skip(Path::new(r"D:\demo\.dart_tool")));
        assert!(!should_skip(Path::new(r"D:\demo\app_pos")));
    }

    #[test]
    fn opens_the_containing_directory_for_a_file() {
        let root =
            std::env::temp_dir().join(format!("kitova-reveal-path-test-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("应用.apk");
        fs::write(&file, b"apk").unwrap();
        assert_eq!(reveal_directory(&file), Some(root.clone()));
        assert_eq!(reveal_directory(&root), Some(root.clone()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn parses_flutter_devices_machine_json() {
        let devices = parse_devices_json(
            r#"[{"id":"windows","name":"Windows (desktop)","platformType":"windows","emulator":false,"sdk":"Windows 11","isSupported":true}]"#,
        )
        .unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(
            devices[0].get("id").and_then(Value::as_str),
            Some("windows")
        );
        assert_eq!(
            devices[0].get("platform").and_then(Value::as_str),
            Some("windows")
        );
    }

    #[test]
    fn workspace_root_is_listed_before_nested_apps_and_libraries() {
        let root = std::env::temp_dir().join(format!(
            "kitova-flutter-workspace-test-{}",
            std::process::id()
        ));
        let app = root.join("app_pos");
        let library = root.join("core");
        fs::create_dir_all(app.join("windows")).unwrap();
        fs::create_dir_all(app.join("android")).unwrap();
        fs::create_dir_all(app.join("ios")).unwrap();
        fs::create_dir_all(app.join("build/app/outputs/flutter-apk")).unwrap();
        fs::write(
            app.join("build/app/outputs/flutter-apk/demo-release.apk"),
            b"apk",
        )
        .unwrap();
        fs::create_dir_all(&library).unwrap();
        fs::write(
            app.join("pubspec.yaml"),
            "name: app_pos\nversion: 1.0.0+1\n",
        )
        .unwrap();
        fs::write(library.join("pubspec.yaml"), "name: core\nversion: 0.1.0\n").unwrap();
        let result = scan_projects(json!({ "root": root.to_string_lossy() })).unwrap();
        let projects = result.get("projects").and_then(Value::as_array).unwrap();
        assert_eq!(
            projects[0].get("kind").and_then(Value::as_str),
            Some("workspace")
        );
        assert!(projects.iter().any(|project| {
            project.get("name").and_then(Value::as_str) == Some("app_pos")
                && project.get("kind").and_then(Value::as_str) == Some("app")
                && project.get("hasAndroid").and_then(Value::as_bool) == Some(true)
                && project.get("hasIos").and_then(Value::as_bool) == Some(true)
                && project
                    .get("artifacts")
                    .and_then(Value::as_array)
                    .is_some_and(|artifacts| {
                        artifacts.len() == 1
                            && artifacts[0].get("kind").and_then(Value::as_str) == Some("apk")
                    })
        }));
        assert!(projects.iter().any(|project| {
            project.get("name").and_then(Value::as_str) == Some("core")
                && project.get("kind").and_then(Value::as_str) == Some("library")
        }));
        let _ = fs::remove_dir_all(root);
    }
}
