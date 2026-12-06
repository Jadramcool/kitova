use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::log::{spawn_text_reader, LogBuffer, LogPage, SharedLogBuffer};
use crate::process::OwnedProcess;
use crate::sdk::{environment_for_sdk, resolve_sdk};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskConfig {
    #[serde(default)]
    pub task_id: Option<String>,
    pub project_path: String,
    #[serde(default)]
    pub sdk_path: Option<String>,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub output_directory: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub artifact_prefix: Option<String>,
    #[serde(default)]
    pub artifact_name: Option<String>,
}

fn default_kind() -> String {
    "command".into()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSnapshot {
    pub id: String,
    pub project_path: String,
    pub kind: String,
    pub target: Option<String>,
    pub command: Option<String>,
    pub sdk_path: Option<String>,
    pub sdk_source: Option<String>,
    pub sdk_version: Option<String>,
    pub state: String,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub started_ms: u64,
    pub elapsed_ms: u64,
    pub artifact: Option<String>,
    pub output_directory: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskPage {
    pub snapshot: TaskSnapshot,
    pub lines: Vec<crate::log::LogLine>,
    pub next_cursor: u64,
    pub dropped_before: u64,
}

struct TaskRuntime {
    state: String,
    exit_code: Option<i32>,
    artifact: Option<String>,
    output_directory: Option<String>,
    error: Option<String>,
}

struct Task {
    id: String,
    config: TaskConfig,
    sdk_path: Option<String>,
    sdk_source: Option<String>,
    sdk_version: Option<String>,
    command_text: Option<String>,
    started_ms: u64,
    runtime: Mutex<TaskRuntime>,
    logs: SharedLogBuffer,
    process: Mutex<Option<OwnedProcess>>,
    cancelled: AtomicBool,
}

pub struct TaskManager {
    tasks: Mutex<HashMap<String, Arc<Task>>>,
    next_id: AtomicU64,
}

type PreparedCommand = (
    Command,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

impl TaskManager {
    pub fn new() -> Self {
        Self {
            tasks: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn start(&self, mut config: TaskConfig) -> Result<TaskSnapshot, String> {
        let project = PathBuf::from(&config.project_path);
        if !project.is_dir() {
            return Err(format!("项目目录不存在：{}", project.display()));
        }
        if !project.join("pubspec.yaml").is_file() {
            return Err("项目目录缺少 pubspec.yaml".into());
        }

        if config.kind == "build" {
            let (_, version, _) = crate::parse_pubspec(&project.join("pubspec.yaml"));
            config.version = Some(version);
            let already_running = self
                .tasks
                .lock()
                .map_err(|_| "任务表锁已中毒")?
                .values()
                .any(|task| {
                    task.snapshot().project_path == config.project_path
                        && task.snapshot().kind == "build"
                        && task.snapshot().running
                });
            if already_running {
                return Err("该项目已有正在运行的构建任务".into());
            }
        }

        let (mut command, sdk_path, sdk_source, sdk_version, command_text) =
            build_command(&project, &config)?;
        command.current_dir(&project).env("PYTHONUTF8", "1");
        let mut process = OwnedProcess::spawn_command(command)?;
        let stdout = process.take_stdout().ok_or("无法读取任务 stdout")?;
        let stderr = process.take_stderr().ok_or("无法读取任务 stderr")?;
        let logs = Arc::new(Mutex::new(LogBuffer::new(5_000, 2 * 1024 * 1024)));
        let id = config
            .task_id
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                format!(
                    "task-{}-{}",
                    now_ms(),
                    self.next_id.fetch_add(1, Ordering::Relaxed)
                )
            });
        let task = Arc::new(Task {
            id: id.clone(),
            config,
            sdk_path,
            sdk_source,
            sdk_version,
            command_text: Some(command_text),
            started_ms: now_ms(),
            runtime: Mutex::new(TaskRuntime {
                state: "running".into(),
                exit_code: None,
                artifact: None,
                output_directory: None,
                error: None,
            }),
            logs: Arc::clone(&logs),
            process: Mutex::new(Some(process)),
            cancelled: AtomicBool::new(false),
        });

        let out_logs = Arc::clone(&logs);
        spawn_text_reader(stdout, "stdout", move |_, text| {
            if let Ok(mut logs) = out_logs.lock() {
                logs.push("stdout", text);
            }
        });
        let err_logs = Arc::clone(&logs);
        spawn_text_reader(stderr, "stderr", move |_, text| {
            if let Ok(mut logs) = err_logs.lock() {
                logs.push("stderr", text);
            }
        });

        let waiter = Arc::clone(&task);
        thread::spawn(move || wait_for_task(&waiter));

        let snapshot = task.snapshot();
        let mut tasks = self.tasks.lock().map_err(|_| "任务表锁已中毒")?;
        tasks.insert(id, task);
        trim_finished(&mut tasks);
        Ok(snapshot)
    }

    fn get(&self, id: &str) -> Result<Arc<Task>, String> {
        self.tasks
            .lock()
            .map_err(|_| "任务表锁已中毒")?
            .get(id)
            .cloned()
            .ok_or_else(|| format!("未知任务：{id}"))
    }

    pub fn list(&self) -> Result<Vec<TaskSnapshot>, String> {
        let tasks = self
            .tasks
            .lock()
            .map_err(|_| "任务表锁已中毒")?
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let mut snapshots = tasks.iter().map(|task| task.snapshot()).collect::<Vec<_>>();
        snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.started_ms));
        Ok(snapshots)
    }

    pub fn shutdown(&self) {
        let tasks = self
            .tasks
            .lock()
            .map(|mut tasks| tasks.drain().map(|(_, value)| value).collect::<Vec<_>>())
            .unwrap_or_default();
        for task in tasks {
            task.cancel();
        }
    }
}

impl Task {
    pub fn snapshot(&self) -> TaskSnapshot {
        let runtime = self.runtime.lock().unwrap();
        TaskSnapshot {
            id: self.id.clone(),
            project_path: self.config.project_path.clone(),
            kind: self.config.kind.clone(),
            target: self.config.target.clone(),
            command: self.command_text.clone(),
            sdk_path: self.sdk_path.clone(),
            sdk_source: self.sdk_source.clone(),
            sdk_version: self.sdk_version.clone(),
            state: runtime.state.clone(),
            running: matches!(runtime.state.as_str(), "starting" | "running" | "stopping"),
            exit_code: runtime.exit_code,
            started_ms: self.started_ms,
            elapsed_ms: now_ms().saturating_sub(self.started_ms),
            artifact: runtime.artifact.clone(),
            output_directory: runtime.output_directory.clone(),
            version: self.config.version.clone(),
            error: runtime.error.clone(),
        }
    }

    pub fn page(&self, cursor: u64, limit: usize) -> TaskPage {
        let page: LogPage = self.logs.lock().unwrap().query(cursor, limit);
        TaskPage {
            snapshot: self.snapshot(),
            lines: page.lines,
            next_cursor: page.next_cursor,
            dropped_before: page.dropped_before,
        }
    }

    pub fn cancel(&self) {
        if !self.snapshot().running {
            return;
        }
        self.cancelled.store(true, Ordering::SeqCst);
        {
            let mut runtime = self.runtime.lock().unwrap();
            runtime.state = "stopping".into();
        }
        if let Ok(mut process) = self.process.lock() {
            if let Some(process) = process.as_mut() {
                let _ = process.terminate(Duration::from_secs(2));
            }
        }
    }
}

fn build_command(project: &Path, config: &TaskConfig) -> Result<PreparedCommand, String> {
    if config.kind == "build" {
        let target = config.target.as_deref().ok_or("构建任务缺少 target")?;
        validate_target(target)?;
        let sdk = resolve_sdk(project, config.sdk_path.as_deref())?;
        let mut command = sdk.command()?;
        let mut args = vec!["build".to_string(), target.to_string()];
        args.extend(strip_package_version_overrides(&config.args));
        if let Some(version) = config.version.as_deref() {
            append_pubspec_version_args(&mut args, target, version);
        }
        if matches!(target, "apk" | "appbundle") {
            if !args
                .iter()
                .any(|arg| arg == "--android-skip-build-dependency-validation")
                && crate::android_compat::dependency_validation_bypass_reason(&sdk, project)
                    .is_some()
            {
                args.push("--android-skip-build-dependency-validation".into());
            }
            if !args
                .iter()
                .any(|arg| arg == "--android-project-arg=kotlin.incremental=false")
                && crate::android_compat::should_disable_kotlin_incremental(project)
            {
                args.push("--android-project-arg=kotlin.incremental=false".into());
            }
        }
        command.args(&args).envs(environment_for_sdk(&sdk)?);
        let text = format!("flutter {}", args.join(" "));
        return Ok((
            command,
            Some(sdk.project_path()),
            Some(sdk.source),
            Some(sdk.version),
            text,
        ));
    }

    if config.kind == "test" {
        let sdk = resolve_sdk(project, config.sdk_path.as_deref())?;
        let mut command = sdk.command()?;
        let mut args = vec!["test".to_string(), "--machine".to_string()];
        args.extend(config.args.clone());
        command.args(&args).envs(environment_for_sdk(&sdk)?);
        let text = format!("flutter {}", args.join(" "));
        return Ok((
            command,
            Some(sdk.project_path()),
            Some(sdk.source),
            Some(sdk.version),
            text,
        ));
    }

    let text = config
        .command
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or("自定义任务缺少命令")?
        .trim()
        .to_owned();
    let wrapped = format!(
        "$ErrorActionPreference='Continue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; $OutputEncoding=[Text.Encoding]::UTF8; {text}; exit $LASTEXITCODE"
    );
    let mut command = Command::new("powershell.exe");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &wrapped,
    ]);
    let explicit = config
        .sdk_path
        .as_deref()
        .filter(|path| !path.trim().is_empty());
    let sdk = match resolve_sdk(project, explicit) {
        Ok(sdk) => Some(sdk),
        Err(error) if explicit.is_some() => return Err(error),
        Err(_) => None,
    };
    if let Some(sdk) = sdk {
        command.envs(environment_for_sdk(&sdk)?);
        return Ok((
            command,
            Some(sdk.project_path()),
            Some(sdk.source),
            Some(sdk.version),
            text,
        ));
    }
    Ok((command, None, None, None, text))
}

fn validate_target(target: &str) -> Result<(), String> {
    if matches!(
        target,
        "apk"
            | "appbundle"
            | "ios"
            | "ipa"
            | "web"
            | "macos"
            | "windows"
            | "linux"
            | "aar"
            | "bundle"
    ) {
        Ok(())
    } else {
        Err(format!("不支持的 Flutter 构建目标：{target}"))
    }
}

fn strip_package_version_overrides(args: &[String]) -> Vec<String> {
    let mut result = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        let trimmed = arg.trim();
        if trimmed == "--build-name" || trimmed == "--build-number" {
            skip_next = true;
            continue;
        }
        if trimmed.starts_with("--build-name=")
            || trimmed.starts_with("--build-name ")
            || trimmed.starts_with("--build-number=")
            || trimmed.starts_with("--build-number ")
        {
            continue;
        }
        result.push(arg.clone());
    }
    result
}

fn append_pubspec_version_args(args: &mut Vec<String>, target: &str, version: &str) {
    if !matches!(target, "apk" | "appbundle" | "ios" | "ipa") {
        return;
    }
    let version = version.trim();
    if version.is_empty() {
        return;
    }
    let (build_name, build_number) = version
        .split_once('+')
        .map(|(name, number)| (name.trim(), number.trim()))
        .unwrap_or((version, ""));
    if !build_name.is_empty() {
        args.push("--build-name".into());
        args.push(build_name.into());
    }
    if !build_number.is_empty() && build_number.chars().all(|value| value.is_ascii_digit()) {
        args.push("--build-number".into());
        args.push(build_number.into());
    }
}

fn wait_for_task(task: &Arc<Task>) {
    loop {
        let status = {
            let Ok(mut process) = task.process.lock() else {
                return;
            };
            match process.as_mut() {
                Some(process) => process.try_wait().unwrap_or_default(),
                None => return,
            }
        };
        if let Some(status) = status {
            let mut runtime = task.runtime.lock().unwrap();
            runtime.exit_code = status.code();
            if task.cancelled.load(Ordering::SeqCst) {
                runtime.state = "cancelled".into();
                return;
            }
            if status.success() {
                drop(runtime);
                let artifact_result = infer_artifact(task)
                    .map(|artifact| finalize_artifact(task, artifact))
                    .transpose();
                let mut runtime = task.runtime.lock().unwrap();
                match artifact_result {
                    Ok(artifact) => {
                        runtime.state = "succeeded".into();
                        runtime.artifact = artifact.clone();
                        runtime.output_directory = artifact.and_then(parent_directory);
                    }
                    Err(error) => {
                        runtime.state = "failed".into();
                        runtime.error = Some(error);
                    }
                }
            } else {
                runtime.state = "failed".into();
                runtime.error = Some(format!("命令退出码 {}", status.code().unwrap_or(-1)));
            }
            return;
        }
        thread::sleep(Duration::from_millis(120));
    }
}

fn infer_artifact(task: &Task) -> Option<String> {
    if let Some(output) = &task.config.output_directory {
        let path = resolve_output_directory(&task.config.project_path, output);
        if path.exists() {
            return Some(path.to_string_lossy().into_owned());
        }
    }
    if task.config.kind != "build" {
        return task
            .logs
            .lock()
            .ok()
            .and_then(|logs| extract_built_path(&logs.snapshot_text(), &task.config.project_path));
    }
    let project = Path::new(&task.config.project_path);
    let target = task.config.target.as_deref().unwrap_or_default();
    let candidates: Vec<PathBuf> = match target {
        "apk" => vec![
            project.join("build/app/outputs/flutter-apk/app-release.apk"),
            project.join("build/app/outputs/flutter-apk/app-profile.apk"),
            project.join("build/app/outputs/flutter-apk/app-debug.apk"),
        ],
        "appbundle" => vec![project.join("build/app/outputs/bundle/release/app-release.aab")],
        "web" => vec![project.join("build/web")],
        "windows" => vec![
            project.join("build/windows/x64/runner/Release"),
            project.join("build/windows/runner/Release"),
        ],
        "linux" => vec![project.join("build/linux/x64/release/bundle")],
        "macos" => vec![project.join("build/macos/Build/Products/Release")],
        "ios" => vec![project.join("build/ios/iphoneos/Runner.app")],
        "ipa" => latest_file_with_extension(&project.join("build/ios/ipa"), "ipa")
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    candidates
        .into_iter()
        .find(|path| path.exists())
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| {
            task.logs.lock().ok().and_then(|logs| {
                extract_built_path(&logs.snapshot_text(), &task.config.project_path)
            })
        })
}

fn resolve_output_directory(project_path: &str, output: &str) -> PathBuf {
    let configured = PathBuf::from(output);
    if configured.is_absolute() {
        configured
    } else {
        Path::new(project_path).join(configured)
    }
}

fn latest_file_with_extension(directory: &Path, extension: &str) -> Option<PathBuf> {
    let mut files = std::fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(|value| value.eq_ignore_ascii_case(extension))
                    .unwrap_or(false)
        })
        .collect::<Vec<_>>();
    files.sort();
    files.pop()
}

fn finalize_artifact(task: &Task, artifact: String) -> Result<String, String> {
    let stem = if let Some(prefix) = task
        .config
        .artifact_prefix
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let version = task.config.version.as_deref().unwrap_or("0.0.0");
        Some(format!(
            "{}-{}",
            prefix.trim_end_matches('-'),
            package_version_file_name(version)
        ))
    } else {
        task.config
            .artifact_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let Some(stem) = stem else {
        return Ok(artifact);
    };
    let source = PathBuf::from(&artifact);
    let Some(destination) = renamed_artifact_path(&source, &stem) else {
        return Ok(artifact);
    };
    if source == destination {
        return Ok(destination.to_string_lossy().into_owned());
    }
    if destination.exists() {
        if destination.is_dir() {
            std::fs::remove_dir_all(&destination)
        } else {
            std::fs::remove_file(&destination)
        }
        .map_err(|error| format!("清理旧打包产物失败：{error}"))?;
    }
    std::fs::rename(&source, &destination)
        .map_err(|error| format!("重命名打包产物失败：{error}"))?;
    Ok(destination.to_string_lossy().into_owned())
}

fn package_version_file_name(version: &str) -> String {
    let trimmed = version.trim();
    let separator = trimmed.find('+');
    let build_name = separator
        .map(|index| trimmed[..index].trim())
        .unwrap_or(trimmed);
    let build_name = if build_name.is_empty() {
        "0.0.0"
    } else {
        build_name
    };
    let build_number = separator
        .map(|index| trimmed[index + 1..].trim())
        .unwrap_or("");
    if build_number.is_empty() {
        build_name.to_string()
    } else {
        format!("{build_name}.{build_number}")
    }
}

fn renamed_artifact_path(source: &Path, stem: &str) -> Option<PathBuf> {
    let extension = source.extension().and_then(|value| value.to_str())?;
    if !matches!(
        extension.to_ascii_lowercase().as_str(),
        "apk" | "aab" | "ipa" | "app"
    ) {
        return None;
    }
    Some(source.with_file_name(format!("{}.{}", safe_artifact_stem(stem), extension)))
}

fn safe_artifact_stem(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    let value = cleaned.trim().trim_end_matches(['.', ' ']);
    if value.is_empty() {
        "Flutter-App".into()
    } else {
        value.to_string()
    }
}

fn extract_built_path(text: &str, project_path: &str) -> Option<String> {
    for line in text.lines().rev() {
        let Some(index) = line.find("Built ") else {
            continue;
        };
        let value = line[index + "Built ".len()..]
            .trim()
            .trim_matches('"')
            .trim_end_matches('.');
        if value.is_empty() {
            continue;
        }
        let path = PathBuf::from(value);
        let absolute = if path.is_absolute() {
            path
        } else {
            Path::new(project_path).join(path)
        };
        if absolute.exists() {
            return Some(absolute.to_string_lossy().into_owned());
        }
    }
    None
}

fn parent_directory(path: String) -> Option<String> {
    let path = PathBuf::from(path);
    let parent = if path.is_file() {
        path.parent()?
    } else {
        path.as_path()
    };
    Some(parent.to_string_lossy().into_owned())
}

fn trim_finished(tasks: &mut HashMap<String, Arc<Task>>) {
    if tasks.len() <= 32 {
        return;
    }
    let mut finished = tasks
        .iter()
        .filter(|(_, task)| !task.snapshot().running)
        .map(|(id, task)| (id.clone(), task.started_ms))
        .collect::<Vec<_>>();
    finished.sort_by_key(|(_, started)| *started);
    for (id, _) in finished.into_iter().take(tasks.len().saturating_sub(31)) {
        tasks.remove(&id);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn manager() -> &'static TaskManager {
    static MANAGER: OnceLock<TaskManager> = OnceLock::new();
    MANAGER.get_or_init(TaskManager::new)
}

pub fn start_task(params: Value) -> Result<Value, String> {
    let config: TaskConfig =
        serde_json::from_value(params).map_err(|error| format!("任务配置无效：{error}"))?;
    Ok(json!(manager().start(config)?))
}

pub fn poll_task(params: Value) -> Result<Value, String> {
    let id = params
        .get("taskId")
        .and_then(Value::as_str)
        .ok_or("缺少 taskId")?;
    let cursor = params.get("cursor").and_then(Value::as_u64).unwrap_or(0);
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(5_000) as usize;
    Ok(json!(manager().get(id)?.page(cursor, limit)))
}

pub fn cancel_task(params: Value) -> Result<Value, String> {
    let id = params
        .get("taskId")
        .and_then(Value::as_str)
        .ok_or("缺少 taskId")?;
    manager().get(id)?.cancel();
    Ok(json!({"cancelled": true}))
}

pub fn list_tasks() -> Result<Value, String> {
    Ok(json!({"tasks": manager().list()?}))
}

pub fn remove_task(params: Value) -> Result<Value, String> {
    let id = params
        .get("taskId")
        .or_else(|| params.get("runId"))
        .and_then(Value::as_str)
        .ok_or("缺少 taskId")?;
    let task = manager().get(id)?;
    if task.snapshot().running {
        return Err("运行中的任务不能移除".into());
    }
    if let Ok(mut tasks) = manager().tasks.lock() {
        tasks.remove(id);
    }
    Ok(json!({"removed": true}))
}

pub fn cleanup() {
    manager().shutdown();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_supported_targets() {
        assert!(validate_target("windows").is_ok());
        assert!(validate_target("apk").is_ok());
        assert!(validate_target("unknown").is_err());
    }

    #[test]
    fn auto_enables_android_dependency_validation_bypass_for_older_toolchains() {
        let root =
            std::env::temp_dir().join(format!("kitova-android-task-compat-{}", std::process::id()));
        let sdk = root.join("flutter");
        let project = root.join("project");
        let dart = if cfg!(windows) { "dart.exe" } else { "dart" };
        for file in [
            sdk.join("bin/cache/dart-sdk/bin").join(dart),
            sdk.join("bin/cache/flutter_tools.snapshot"),
            sdk.join("packages/flutter_tools/.dart_tool/package_config.json"),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        std::fs::write(
            sdk.join("bin/cache/flutter.version.json"),
            r#"{"frameworkVersion":"3.47.7"}"#,
        )
        .unwrap();
        let checker =
            sdk.join("packages/flutter_tools/gradle/src/main/kotlin/DependencyVersionChecker.kt");
        std::fs::create_dir_all(checker.parent().unwrap()).unwrap();
        std::fs::write(
            checker,
            r#"internal val errorGradleVersion: Version = Version(8, 14, 0)
internal val errorAGPVersion: AndroidPluginVersion = AndroidPluginVersion(8, 11, 1)
internal val errorKGPVersion: Version = Version(2, 2, 20)
"--android-skip-build-dependency-validation"
"#,
        )
        .unwrap();
        let wrapper = project.join("android/gradle/wrapper/gradle-wrapper.properties");
        std::fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
        std::fs::write(
            wrapper,
            r"distributionUrl=https\://services.gradle.org/distributions/gradle-8.11.1-all.zip",
        )
        .unwrap();
        std::fs::create_dir_all(project.join("android")).unwrap();
        std::fs::write(
            project.join("android/settings.gradle.kts"),
            r#"plugins {
  id("com.android.application") version "8.9.1" apply false
  id("org.jetbrains.kotlin.android") version "2.1.0" apply false
}
"#,
        )
        .unwrap();
        std::fs::write(
            project.join("pubspec.yaml"),
            "name: demo\nversion: 1.0.0+1\n",
        )
        .unwrap();
        let config = TaskConfig {
            task_id: None,
            project_path: project.to_string_lossy().into_owned(),
            sdk_path: Some(sdk.to_string_lossy().into_owned()),
            kind: "build".into(),
            command: None,
            target: Some("apk".into()),
            args: vec!["--release".into()],
            output_directory: None,
            version: Some("1.0.0+1".into()),
            artifact_prefix: None,
            artifact_name: None,
        };
        let (command, _, _, _, text) = build_command(&project, &config).unwrap();
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--android-skip-build-dependency-validation".into()));
        assert!(text.contains("--android-skip-build-dependency-validation"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn renames_delivery_artifacts_with_build_number() {
        let source = Path::new(r"D:\build\app-release.apk");
        let destination = renamed_artifact_path(source, "魔方管家-preview-0.9.9.26111010").unwrap();
        assert_eq!(
            destination.file_name().and_then(|value| value.to_str()),
            Some("魔方管家-preview-0.9.9.26111010.apk")
        );
    }

    #[test]
    fn derives_delivery_name_from_pubspec_version_and_prefix() {
        assert_eq!(
            package_version_file_name("0.9.9+26111010"),
            "0.9.9.26111010"
        );
        assert_eq!(
            format!(
                "{}-{}",
                "魔方管家-preview",
                package_version_file_name("0.9.9+26111010")
            ),
            "魔方管家-preview-0.9.9.26111010"
        );
    }

    #[test]
    fn enforces_pubspec_version_over_custom_build_arguments() {
        let stripped = strip_package_version_overrides(&[
            "--release".into(),
            "--build-name".into(),
            "1.0.0".into(),
            "--build-number=8".into(),
            "--build-name 2.0.0".into(),
            "--dart-define=ENV=preview".into(),
        ]);
        assert_eq!(stripped, vec!["--release", "--dart-define=ENV=preview"]);

        let mut args = stripped;
        append_pubspec_version_args(&mut args, "apk", "0.9.9+26111010");
        assert_eq!(
            args,
            vec![
                "--release",
                "--dart-define=ENV=preview",
                "--build-name",
                "0.9.9",
                "--build-number",
                "26111010",
            ]
        );
    }

    #[test]
    fn resolves_relative_output_directories_inside_the_project() {
        assert_eq!(
            resolve_output_directory(r"D:\work\demo", r"build\custom"),
            PathBuf::from(r"D:\work\demo\build\custom")
        );
        assert_eq!(
            resolve_output_directory(r"D:\work\demo", r"E:\artifacts"),
            PathBuf::from(r"E:\artifacts")
        );
    }
}
