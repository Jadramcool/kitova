use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::log::{spawn_text_reader, LogBuffer, SharedLogBuffer};
use crate::process::OwnedProcess;
use crate::{parse_pubspec, required_string};

#[derive(Clone)]
struct PackageRuntime {
    state: String,
    result: Option<Value>,
    error: Option<String>,
    command: Option<String>,
    exit_code: Option<i32>,
}

#[derive(Clone)]
struct PackageJob {
    started_ms: u64,
    cancelled: Arc<AtomicBool>,
    runtime: Arc<Mutex<PackageRuntime>>,
    logs: SharedLogBuffer,
}

impl PackageJob {
    fn running(&self) -> bool {
        self.runtime
            .lock()
            .map(|runtime| runtime.state == "running")
            .unwrap_or(false)
    }

    fn log(&self, stream: &str, text: impl Into<String>) {
        if let Ok(mut logs) = self.logs.lock() {
            logs.push(stream, text.into());
        }
    }

    fn set_command(&self, command: impl Into<String>) {
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.command = Some(command.into());
        }
    }

    fn set_exit_code(&self, exit_code: i32) {
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.exit_code = Some(exit_code);
        }
    }
}

static PACKAGE_JOBS: OnceLock<Mutex<HashMap<String, PackageJob>>> = OnceLock::new();

fn package_jobs() -> &'static Mutex<HashMap<String, PackageJob>> {
    PACKAGE_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn start(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    if !project.is_dir() {
        return Err(format!("工程目录不存在：{}", project.display()));
    }
    let package_id = format!("package-{}", now_ms());
    let mut jobs = package_jobs().lock().map_err(|_| "安装包任务锁已中毒")?;
    if jobs.values().any(PackageJob::running) {
        return Err("已有安装包任务正在执行".into());
    }
    let job = PackageJob {
        started_ms: now_ms(),
        cancelled: Arc::new(AtomicBool::new(false)),
        runtime: Arc::new(Mutex::new(PackageRuntime {
            state: "running".into(),
            result: None,
            error: None,
            command: None,
            exit_code: None,
        })),
        logs: Arc::new(Mutex::new(LogBuffer::new(5_000, 2 * 1024 * 1024))),
    };
    jobs.insert(package_id.clone(), job.clone());
    if jobs.len() > 16 {
        let mut finished = jobs
            .iter()
            .filter(|(_, job)| !job.running())
            .map(|(id, job)| (id.clone(), job.started_ms))
            .collect::<Vec<_>>();
        finished.sort_by_key(|(_, started)| *started);
        for (id, _) in finished.into_iter().take(jobs.len().saturating_sub(15)) {
            jobs.remove(&id);
        }
    }
    drop(jobs);

    let thread_id = package_id.clone();
    thread::spawn(move || {
        job.log("stdout", "开始选择 Windows Release 并生成 NSIS 安装包");
        let response = package_windows(params, &job);
        let cancelled = job.cancelled.load(Ordering::SeqCst);
        if let Ok(mut jobs) = package_jobs().lock() {
            if let Some(stored_job) = jobs.get_mut(&thread_id) {
                if let Ok(mut runtime) = stored_job.runtime.lock() {
                    if cancelled {
                        runtime.state = "cancelled".into();
                        runtime.error = Some("安装包任务已停止".into());
                        job.log("stderr", "安装包任务已停止");
                    } else {
                        match response {
                            Ok(result) => {
                                runtime.state = "succeeded".into();
                                runtime.result = Some(result);
                                job.log("stdout", "安装包生成完成");
                            }
                            Err(error) => {
                                runtime.state = "failed".into();
                                job.log("stderr", error.clone());
                                runtime.error = Some(error);
                            }
                        }
                    }
                }
            }
        }
    });
    Ok(json!({"packageId": package_id}))
}

pub fn poll(params: Value) -> Result<Value, String> {
    let package_id = required_string(&params, "packageId")?;
    let jobs = package_jobs().lock().map_err(|_| "安装包任务锁已中毒")?;
    let job = jobs
        .get(&package_id)
        .cloned()
        .ok_or_else(|| format!("未知安装包任务：{package_id}"))?;
    drop(jobs);
    let cursor = params.get("cursor").and_then(Value::as_u64).unwrap_or(0);
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(5_000) as usize;
    let runtime = job
        .runtime
        .lock()
        .map_err(|_| "安装包任务状态锁已中毒")?
        .clone_fields();
    let page = job
        .logs
        .lock()
        .map_err(|_| "安装包任务日志锁已中毒")?
        .query(cursor, limit);
    Ok(json!({
        "packageId": package_id,
        "state": runtime.state,
        "running": runtime.state == "running",
        "result": runtime.result,
        "error": runtime.error,
        "elapsedMs": now_ms().saturating_sub(job.started_ms),
        "command": runtime.command,
        "exitCode": runtime.exit_code,
        "lines": page.lines,
        "nextCursor": page.next_cursor,
        "droppedBefore": page.dropped_before,
    }))
}

pub fn cancel(params: Value) -> Result<Value, String> {
    let package_id = required_string(&params, "packageId")?;
    let jobs = package_jobs().lock().map_err(|_| "安装包任务锁已中毒")?;
    let job = jobs
        .get(&package_id)
        .cloned()
        .ok_or_else(|| format!("未知安装包任务：{package_id}"))?;
    drop(jobs);
    if !job.running() {
        return Ok(json!({"cancelled": false}));
    }
    job.cancelled.store(true, Ordering::SeqCst);
    job.log("stderr", "收到停止请求，正在结束安装包进程");
    Ok(json!({"cancelled": true}))
}

impl PackageRuntime {
    fn clone_fields(&self) -> Self {
        Self {
            state: self.state.clone(),
            result: self.result.clone(),
            error: self.error.clone(),
            command: self.command.clone(),
            exit_code: self.exit_code,
        }
    }
}

pub fn find_release_dir(project: &Path) -> Option<PathBuf> {
    [
        project.join("build/windows/x64/runner/Release"),
        project.join("build/windows/runner/Release"),
    ]
    .into_iter()
    .find(|path| path.is_dir())
}

pub fn find_exe(release: &Path, project_name: &str) -> Option<PathBuf> {
    let expected = release.join(format!("{project_name}.exe"));
    if expected.is_file() {
        return Some(expected);
    }
    let mut candidates: Vec<PathBuf> = fs::read_dir(release)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.extension().and_then(|value| value.to_str()) == Some("exe")
                && !path
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .contains("uninstall")
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

pub fn find_installer_script(project: &Path) -> Option<(PathBuf, &'static str)> {
    let candidates = [
        (project.join("installer/windows/build_nsis.ps1"), "nsis"),
        (
            project.join("installer/windows/build_installer.ps1"),
            "inno",
        ),
        (project.join("installer/build_exe.ps1"), "custom"),
        (project.join("installer/build_oneclick.ps1"), "custom"),
    ];
    candidates.into_iter().find(|(path, _)| path.is_file())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ProjectInstallerScriptContract {
    Positional,
    DirectBuild,
}

fn project_installer_script_contract(script: &Path) -> ProjectInstallerScriptContract {
    let Ok(text) = fs::read_to_string(script) else {
        return ProjectInstallerScriptContract::Positional;
    };
    let lower = text.to_ascii_lowercase();
    let Some(param_start) = lower.find("param") else {
        return ProjectInstallerScriptContract::Positional;
    };
    let source = &lower[param_start..];
    let Some(open) = source.find('(') else {
        return ProjectInstallerScriptContract::Positional;
    };
    let mut depth = 0usize;
    let mut close = None;
    for (index, character) in source[open..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(open + index);
                    break;
                }
            }
            _ => {}
        }
    }
    let param_block = close
        .map(|close| &source[open + 1..close])
        .unwrap_or(source);
    if param_block.contains("$buildnumber") && !param_block.contains("$outputdir") {
        ProjectInstallerScriptContract::DirectBuild
    } else {
        ProjectInstallerScriptContract::Positional
    }
}

fn installer_dir(project: &Path) -> PathBuf {
    project.join("installer/out")
}

fn artifact_kind(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("apk") => Some("apk"),
        Some("aab") => Some("aab"),
        Some("ipa") => Some("ipa"),
        Some("exe") => Some("nsis"),
        _ => None,
    }
}

fn artifact_file(path: &Path) -> Option<Value> {
    let kind = artifact_kind(path)?;
    let metadata = fs::metadata(path).ok()?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    Some(json!({
        "path": path.to_string_lossy(),
        "name": path.file_name().and_then(|value| value.to_str()).unwrap_or_default(),
        "size": metadata.len(),
        "modifiedMs": modified_ms,
        "kind": kind,
    }))
}

pub fn list_installer_files(project: &Path) -> Vec<Value> {
    list_installer_files_from(&installer_dir(project))
}

fn list_installer_files_from(dir: &Path) -> Vec<Value> {
    let mut files: Vec<Value> = fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(|value| value.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
        })
        .filter_map(|path| artifact_file(&path))
        .collect();
    files.sort_by_key(|item| std::cmp::Reverse(item.get("modifiedMs").and_then(Value::as_u64)));
    files
}

pub fn list_packaging_artifacts(project: &Path) -> Vec<Value> {
    let roots = [
        (project.join("build/app/outputs/flutter-apk"), 1),
        (project.join("build/app/outputs/apk"), 4),
        (project.join("build/app/outputs/bundle"), 5),
        (project.join("build/ios/ipa"), 1),
        (project.join("installer"), 5),
    ];
    let mut artifacts = Vec::new();
    for (root, depth) in roots {
        if !root.is_dir() {
            continue;
        }
        artifacts.extend(
            walkdir::WalkDir::new(root)
                .max_depth(depth)
                .follow_links(false)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_file())
                .filter_map(|entry| artifact_file(entry.path())),
        );
    }
    artifacts.sort_by_key(|item| std::cmp::Reverse(item.get("modifiedMs").and_then(Value::as_u64)));
    let mut seen = std::collections::HashSet::new();
    artifacts.retain(|item| {
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
        let size = item.get("size").and_then(Value::as_u64).unwrap_or(0);
        seen.insert((name.to_string(), size))
    });
    artifacts
}

fn validate_packaging_artifact(project: &Path, path: &str) -> Result<PathBuf, String> {
    let project = project
        .canonicalize()
        .map_err(|error| format!("无法解析工程目录：{error}"))?;
    let artifact = PathBuf::from(path)
        .canonicalize()
        .map_err(|error| format!("无法解析打包产物：{error}"))?;
    if !artifact.is_file() {
        return Err(format!("打包产物不是文件：{}", artifact.display()));
    }
    let extension = artifact
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "apk" | "aab" | "ipa" | "exe") {
        return Err("只允许管理 APK、AAB、IPA 和 EXE 打包产物".into());
    }
    let allowed = [
        project.join("build/app/outputs"),
        project.join("build/ios/ipa"),
        project.join("installer"),
    ]
    .into_iter()
    .filter_map(|root| root.canonicalize().ok())
    .any(|root| artifact.starts_with(root));
    if !allowed {
        return Err(format!(
            "打包产物不在允许的构建输出目录中：{}",
            artifact.display()
        ));
    }
    Ok(artifact)
}

fn next_archive_dir(project: &Path) -> Result<PathBuf, String> {
    let root = project.join("artifacts-archive");
    fs::create_dir_all(&root).map_err(|error| format!("创建归档根目录失败：{error}"))?;
    let base = format!("archive-{}", now_ms());
    for index in 0..1000 {
        let candidate = if index == 0 {
            root.join(&base)
        } else {
            root.join(format!("{base}-{index}"))
        };
        if !candidate.exists() {
            fs::create_dir(&candidate).map_err(|error| format!("创建归档目录失败：{error}"))?;
            return Ok(candidate);
        }
    }
    Err("无法创建唯一的归档目录".into())
}

fn unique_archive_path(directory: &Path, source: &Path) -> Result<PathBuf, String> {
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| format!("无法读取产物文件名：{}", source.display()))?;
    let candidate = directory.join(name);
    if !candidate.exists() {
        return Ok(candidate);
    }
    let stem = source
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("artifact");
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    for index in 1..10_000 {
        let name = if extension.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{extension}")
        };
        let candidate = directory.join(name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err("无法为归档产物生成唯一文件名".into())
}

pub fn archive(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    if !project.is_dir() {
        return Err(format!("工程目录不存在：{}", project.display()));
    }
    let paths = params
        .get("paths")
        .and_then(Value::as_array)
        .ok_or("缺少 paths")?;
    let mut seen = HashSet::new();
    let mut artifacts = Vec::new();
    for path in paths {
        let path = path.as_str().ok_or("paths 必须包含字符串")?;
        let artifact = validate_packaging_artifact(&project, path)?;
        let key = artifact.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            artifacts.push(artifact);
        }
    }
    if artifacts.is_empty() {
        return Err("没有可归档的打包产物".into());
    }

    let archive_dir = next_archive_dir(&project)?;
    let mut moved = Vec::<(PathBuf, PathBuf)>::new();
    for source in artifacts {
        let destination = unique_archive_path(&archive_dir, &source)?;
        if let Err(error) = fs::rename(&source, &destination) {
            for (moved_source, moved_destination) in moved.iter().rev() {
                let _ = fs::rename(moved_destination, moved_source);
            }
            let _ = fs::remove_dir(&archive_dir);
            return Err(format!(
                "归档 {} 失败：{error}",
                source
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("产物")
            ));
        }
        moved.push((source, destination));
    }
    Ok(json!({
        "action": "archive",
        "archivedDir": archive_dir.to_string_lossy(),
        "moved": moved
            .iter()
            .map(|(_, destination)| destination.to_string_lossy())
            .collect::<Vec<_>>(),
        "deleted": []
    }))
}

pub fn delete(params: Value) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    if !project.is_dir() {
        return Err(format!("工程目录不存在：{}", project.display()));
    }
    let path = required_string(&params, "path")?;
    let artifact = validate_packaging_artifact(&project, &path)?;
    fs::remove_file(&artifact).map_err(|error| format!("删除打包产物失败：{error}"))?;
    Ok(json!({
        "action": "delete",
        "archivedDir": null,
        "moved": [],
        "deleted": [artifact.to_string_lossy()]
    }))
}

fn stable_app_id(path: &Path) -> String {
    let text = path.to_string_lossy().to_ascii_lowercase();
    let mut a = 0xcbf29ce484222325u64;
    let mut b = 0x84222325cbf29ce4u64;
    for byte in text.bytes() {
        a ^= byte as u64;
        a = a.wrapping_mul(0x100000001b3);
        b ^= (byte as u64).wrapping_add(97);
        b = b.wrapping_mul(0x100000001b3).rotate_left(7);
    }
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        (a >> 32) as u32,
        (a >> 16) as u16,
        a as u16,
        (b >> 48) as u16,
        b & 0x0000_ffff_ffff_ffff
    )
}

fn escape_nsis(value: &str) -> String {
    value
        .replace('$', "$$")
        .replace('"', "$\\\"")
        .replace(['\r', '\n'], " ")
}

pub(crate) fn safe_file_stem(value: &str) -> String {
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
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "Flutter-App".into()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn package_version_file_name(version: &str) -> String {
    let trimmed = version.trim();
    let Some((build_name, build_number)) = trimmed.split_once('+') else {
        return if trimmed.is_empty() {
            "0.0.0".to_string()
        } else {
            trimmed.to_string()
        };
    };
    let build_name = build_name.trim();
    let build_name = if build_name.is_empty() {
        "0.0.0"
    } else {
        build_name
    };
    if build_number.trim().is_empty() {
        build_name.to_string()
    } else {
        format!("{build_name}.{}", build_number.trim())
    }
}

/// Apply a non-persistent build number override while keeping `pubspec.yaml`'s
/// version name intact. The disk file is never modified.
pub(crate) fn apply_build_number_override(
    pubspec_version: &str,
    build_number_override: Option<&str>,
) -> Result<String, String> {
    let trimmed_pubspec = pubspec_version.trim();
    let Some(raw_override) = build_number_override
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return Ok(trimmed_pubspec.to_string());
    };
    if !raw_override.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("构建号（buildNumber）只能包含纯数字".into());
    }
    let build_name = trimmed_pubspec
        .split_once('+')
        .map(|(name, _)| name.trim())
        .unwrap_or(trimmed_pubspec);
    if build_name.is_empty() {
        return Err("pubspec.yaml 未声明 version，无法叠加构建号".into());
    }
    Ok(format!("{build_name}+{raw_override}"))
}

fn nsis_compressor_directive(mode: Option<&str>) -> &'static str {
    match mode.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("fast") => "SetCompressor /FINAL zlib",
        Some("solid") => "SetCompressor /SOLID lzma",
        _ => "SetCompressor lzma",
    }
}

fn default_package_artifact_stem(app_name: &str, env: &str, version: &str) -> String {
    safe_file_stem(&format!(
        "{}-{}-{}",
        app_name,
        env,
        package_version_file_name(version)
    ))
}

fn makensis_candidates(local_app_data: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(local) = local_app_data {
        candidates.push(local.join(r"tauri\NSIS\Bin\makensis.exe"));
        candidates.push(local.join(r"tauri\NSIS\makensis.exe"));
        candidates.push(local.join(r"Programs\NSIS\makensis.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Program Files (x86)\NSIS\makensis.exe"));
    candidates.push(PathBuf::from(r"C:\Program Files\NSIS\makensis.exe"));
    candidates
}

fn find_makensis() -> Option<PathBuf> {
    static MAKENSIS_CACHE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    let cache = MAKENSIS_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.is_file() {
                return Some(cached.clone());
            }
        }
    }

    let mut command = Command::new("where.exe");
    command.arg("makensis.exe");
    crate::process::no_window(&mut command);
    if let Ok(output) = command.output() {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            if !path.is_empty() {
                let resolved = PathBuf::from(path);
                if let Ok(mut guard) = cache.lock() {
                    *guard = Some(resolved.clone());
                }
                return Some(resolved);
            }
        }
    }
    let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
    let found = makensis_candidates(local.as_deref())
        .into_iter()
        .find(|path| path.is_file());
    if let Some(ref resolved) = found {
        if let Ok(mut guard) = cache.lock() {
            *guard = Some(resolved.clone());
        }
    }
    found
}

#[allow(clippy::too_many_arguments)]
fn generate_nsis_script(
    project: &Path,
    release: &Path,
    exe: &Path,
    version: &str,
    env: &str,
    app_name: &str,
    publisher: &str,
    output_dir: &Path,
    compression: Option<&str>,
) -> Result<PathBuf, String> {
    let script_dir = std::env::temp_dir().join("kitova-flutter-packager");
    fs::create_dir_all(&script_dir).map_err(|error| format!("创建临时目录失败：{error}"))?;
    let script_path = script_dir.join(format!(
        "installer-{}.nsi",
        stable_app_id(project)
            .chars()
            .filter(|value| value.is_ascii_hexdigit())
            .collect::<String>()
    ));
    let icon = project.join("windows/runner/resources/app_icon.ico");
    let icon_define = if icon.is_file() {
        format!(
            "!define MUI_ICON \"{}\"\n",
            escape_nsis(&icon.to_string_lossy())
        )
    } else {
        String::new()
    };
    let output_base = default_package_artifact_stem(app_name, env, version);
    let exe_name = exe
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("app.exe");
    let script = format!(
        r#"Unicode true
!include "MUI2.nsh"

!define APP_ID "{app_id}"
!define APP_NAME "{app_name}"
!define APP_VERSION "{version}"
!define APP_PUBLISHER "{publisher}"
!define APP_EXE "{exe_name}"
!define RELEASE_DIR "{release}"

Name "${{APP_NAME}}"
OutFile "{output_dir}\{output_base}.exe"
InstallDir "$PROGRAMFILES64\${{APP_NAME}}"
InstallDirRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "InstallLocation"
RequestExecutionLevel admin
{compressor_directive}
{icon_define}

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${{APP_EXE}}"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Section "Install"
  SetOutPath "$INSTDIR"
  File /r "${{RELEASE_DIR}}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "DisplayName" "${{APP_NAME}}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "DisplayVersion" "${{APP_VERSION}}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "Publisher" "${{APP_PUBLISHER}}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}" "NoRepair" 1

  CreateShortcut "$DESKTOP\${{APP_NAME}}.lnk" "$INSTDIR\${{APP_EXE}}"
  CreateDirectory "$SMPROGRAMS\${{APP_NAME}}"
  CreateShortcut "$SMPROGRAMS\${{APP_NAME}}\${{APP_NAME}}.lnk" "$INSTDIR\${{APP_EXE}}"
  CreateShortcut "$SMPROGRAMS\${{APP_NAME}}\卸载 ${{APP_NAME}}.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\${{APP_NAME}}.lnk"
  RMDir /r "$SMPROGRAMS\${{APP_NAME}}"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${{APP_ID}}"
  RMDir /r "$INSTDIR"
SectionEnd
"#,
        app_id = stable_app_id(project),
        app_name = escape_nsis(app_name),
        version = escape_nsis(version),
        publisher = escape_nsis(publisher),
        icon_define = icon_define,
        output_dir = escape_nsis(&output_dir.to_string_lossy()),
        output_base = escape_nsis(&output_base),
        exe_name = escape_nsis(exe_name),
        release = escape_nsis(&release.to_string_lossy()),
        compressor_directive = nsis_compressor_directive(compression),
    );
    fs::write(&script_path, script).map_err(|error| format!("写入安装脚本失败：{error}"))?;
    Ok(script_path)
}

fn run_logged_command(
    command: Command,
    job: &PackageJob,
    display: &str,
) -> Result<ExitStatus, String> {
    job.set_command(display);
    job.log("stdout", format!("> {display}"));
    let mut process = OwnedProcess::spawn_command(command)?;
    drop(process.take_stdin());
    let stdout = process.take_stdout().ok_or("无法读取安装脚本 stdout")?;
    let stderr = process.take_stderr().ok_or("无法读取安装脚本 stderr")?;
    let stdout_logs = Arc::clone(&job.logs);
    let stdout_reader = spawn_text_reader(stdout, "stdout", move |_, text| {
        if let Ok(mut logs) = stdout_logs.lock() {
            logs.push("stdout", text);
        }
    });
    let stderr_logs = Arc::clone(&job.logs);
    let stderr_reader = spawn_text_reader(stderr, "stderr", move |_, text| {
        if let Ok(mut logs) = stderr_logs.lock() {
            logs.push("stderr", text);
        }
    });

    let status = loop {
        if job.cancelled.load(Ordering::SeqCst) {
            let _ = process.terminate(Duration::from_secs(2));
            drop(process);
            finish_log_reader(stdout_reader);
            finish_log_reader(stderr_reader);
            return Err("安装包任务已停止".into());
        }
        match process.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(error) => return Err(format!("等待安装包进程失败：{error}")),
        }
    };
    drop(process);
    finish_log_reader(stdout_reader);
    finish_log_reader(stderr_reader);
    job.set_exit_code(status.code().unwrap_or(-1));
    Ok(status)
}

fn finish_log_reader(reader: thread::JoinHandle<()>) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !reader.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    if reader.is_finished() {
        let _ = reader.join();
    }
}

fn resolve_installer_output_dir(project: &Path, configured: &str) -> Result<PathBuf, String> {
    let configured = configured.trim();
    if configured.is_empty() {
        return Ok(installer_dir(project));
    }
    let path = PathBuf::from(configured);
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err("安装包输出目录必须是工程内的相对路径".into());
    }
    let first_component = path
        .components()
        .next()
        .and_then(|component| match component {
            std::path::Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .unwrap_or_default();
    if !first_component.eq_ignore_ascii_case("installer") {
        return Err("安装包输出目录必须位于工程的 installer 目录下".into());
    }
    Ok(project.join(path))
}

fn installer_snapshot(output_dir: &Path) -> HashMap<String, (u64, u64)> {
    list_installer_files_from(output_dir)
        .into_iter()
        .filter_map(|item| {
            let path = item.get("path").and_then(Value::as_str)?;
            let modified = item.get("modifiedMs").and_then(Value::as_u64)?;
            let size = item.get("size").and_then(Value::as_u64).unwrap_or(0);
            Some((path.to_ascii_lowercase(), (modified, size)))
        })
        .collect()
}

fn is_new_installer(before: &HashMap<String, (u64, u64)>, item: &Value) -> bool {
    let Some(path) = item.get("path").and_then(Value::as_str) else {
        return false;
    };
    let modified = item.get("modifiedMs").and_then(Value::as_u64).unwrap_or(0);
    let size = item.get("size").and_then(Value::as_u64).unwrap_or(0);
    before
        .get(&path.to_ascii_lowercase())
        .map(|(previous_modified, previous_size)| {
            modified > *previous_modified
                || (modified == *previous_modified && size != *previous_size)
        })
        .unwrap_or(true)
}

fn split_version_and_build(version: &str) -> (String, String) {
    let trimmed = version.trim();
    match trimmed.split_once('+') {
        Some((name, build)) => {
            let name = name.trim();
            let build = build.trim();
            (
                if name.is_empty() {
                    "0.0.0".into()
                } else {
                    name.to_string()
                },
                if build.is_empty() {
                    "0".into()
                } else {
                    build.to_string()
                },
            )
        }
        None => (
            if trimmed.is_empty() {
                "0.0.0".into()
            } else {
                trimmed.to_string()
            },
            "0".into(),
        ),
    }
}

fn newest_generated_installer(
    before: &HashMap<String, (u64, u64)>,
    directory: &Path,
) -> Option<PathBuf> {
    list_installer_files_from(directory)
        .into_iter()
        .find(|item| is_new_installer(before, item))
        .and_then(|item| item.get("path").and_then(Value::as_str).map(PathBuf::from))
}

fn package_windows(params: Value, job: &PackageJob) -> Result<Value, String> {
    let project = PathBuf::from(required_string(&params, "projectPath")?);
    let env_name = params
        .get("envName")
        .and_then(Value::as_str)
        .unwrap_or("prod");
    let app_name = params
        .get("appName")
        .and_then(Value::as_str)
        .unwrap_or("Flutter App");
    let publisher = params
        .get("publisher")
        .and_then(Value::as_str)
        .unwrap_or("Kitova");
    let configured_output = params
        .get("outputDirectory")
        .and_then(Value::as_str)
        .unwrap_or("installer/out");
    let nsis_compression = params.get("nsisCompression").and_then(Value::as_str);
    let build_number_override = params.get("buildNumber").and_then(Value::as_str);
    let (project_name, pubspec_version, _) = parse_pubspec(&project.join("pubspec.yaml"));
    if pubspec_version.trim().is_empty() {
        return Err("pubspec.yaml 未声明 version，无法生成安装包".into());
    }
    let version = apply_build_number_override(&pubspec_version, build_number_override)?;
    if version != pubspec_version.trim() {
        job.log(
            "stdout",
            format!("使用临时构建版本：{version}（不修改 pubspec.yaml，原值 {pubspec_version}）"),
        );
    }
    let artifact_stem = default_package_artifact_stem(app_name, env_name, &version);
    let release = find_release_dir(&project).ok_or_else(|| {
        "未找到 Windows Release 产物，请先执行 flutter build windows --release".to_string()
    })?;
    job.log("stdout", format!("使用 Release：{}", release.display()));
    let exe = find_exe(&release, &project_name)
        .ok_or_else(|| format!("Release 目录中没有找到 exe：{}", release.display()))?;
    job.log("stdout", format!("使用可执行文件：{}", exe.display()));
    let output_dir = resolve_installer_output_dir(&project, configured_output)?;
    fs::create_dir_all(&output_dir).map_err(|error| format!("创建安装包目录失败：{error}"))?;
    let before = installer_snapshot(&output_dir);

    let makensis = find_makensis();
    let mut used_project_script = false;
    let mut direct_build_output = None;
    if let Some((script, kind)) = find_installer_script(&project) {
        if kind == "nsis" {
            job.log(
                "stdout",
                format!("复用项目 NSIS 脚本：{}", script.display()),
            );
            let contract = project_installer_script_contract(&script);
            let mut command = Command::new("powershell.exe");
            command
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script)
                .current_dir(&project);
            let display = match contract {
                ProjectInstallerScriptContract::Positional => {
                    command
                        .arg(&release)
                        .arg(&version)
                        .arg(env_name)
                        .arg(&output_dir);
                    format!(
                        "powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\" \"{}\" \"{}\" \"{}\" \"{}\"",
                        script.display(),
                        release.display(),
                        version,
                        env_name,
                        output_dir.display()
                    )
                }
                ProjectInstallerScriptContract::DirectBuild => {
                    let (base_version, build_number) = split_version_and_build(&version);
                    let build_dir = project.join("build/bin");
                    let build_before = installer_snapshot(&build_dir);
                    direct_build_output = Some((build_dir, build_before));
                    job.log(
                        "stdout",
                        format!(
                            "适配项目脚本参数：ReleaseDir / Version={base_version} / BuildNumber={build_number} / EnvName={env_name}"
                        ),
                    );
                    command
                        .arg("-ReleaseDir")
                        .arg(&release)
                        .arg("-Version")
                        .arg(&base_version)
                        .arg("-BuildNumber")
                        .arg(&build_number)
                        .arg("-EnvName")
                        .arg(env_name);
                    format!(
                        "powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\" -ReleaseDir \"{}\" -Version \"{}\" -BuildNumber \"{}\" -EnvName \"{}\"",
                        script.display(),
                        release.display(),
                        base_version,
                        build_number,
                        env_name
                    )
                }
            };
            if let Some(makensis) = makensis.as_ref() {
                command.env("MAKENSIS", makensis);
                job.log("stdout", format!("使用 NSIS：{}", makensis.display()));
            }
            let status = run_logged_command(command, job, &display)?;
            if !status.success() {
                return Err(format!(
                    "安装脚本失败，退出码 {}",
                    status.code().unwrap_or(-1)
                ));
            }
            used_project_script = true;
        }
    }
    if job.cancelled.load(Ordering::SeqCst) {
        return Err("安装包任务已停止".into());
    }
    if !used_project_script {
        let makensis = makensis
            .ok_or_else(|| "未找到 makensis.exe，请安装 NSIS 3.x 并加入 PATH。".to_string())?;
        job.log(
            "stdout",
            format!("使用内置 NSIS 模板：{}", makensis.display()),
        );
        let script = generate_nsis_script(
            &project,
            &release,
            &exe,
            &version,
            env_name,
            app_name,
            publisher,
            &output_dir,
            nsis_compression,
        )?;
        let mut command = Command::new(makensis);
        command.arg(&script).current_dir(&project);
        let display = format!("makensis.exe \"{}\"", script.display());
        let status = run_logged_command(command, job, &display)?;
        if !status.success() {
            return Err(format!(
                "NSIS 编译失败，退出码 {}",
                status.code().unwrap_or(-1)
            ));
        }
    }

    if job.cancelled.load(Ordering::SeqCst) {
        return Err("安装包任务已停止".into());
    }
    let mut generated = newest_generated_installer(&before, &output_dir);
    if generated.is_none() {
        if let Some((build_dir, build_before)) = direct_build_output.as_ref() {
            generated = newest_generated_installer(build_before, build_dir);
            if let Some(source) = generated.as_ref() {
                job.log(
                    "stdout",
                    format!(
                        "项目脚本输出到 {}，正在回收到配置输出目录",
                        source.display()
                    ),
                );
            }
        }
    }
    let source = generated.ok_or_else(|| match direct_build_output.as_ref() {
        Some((build_dir, _)) => format!(
            "安装脚本返回成功，但未在 {} 或 {} 中发现本次产生的新 EXE",
            output_dir.display(),
            build_dir.display()
        ),
        None => format!(
            "安装脚本返回成功，但未在 {} 中发现本次产生的新 EXE",
            output_dir.display()
        ),
    })?;
    job.log("stdout", format!("检测到新安装包：{}", source.display()));
    let destination = output_dir.join(format!("{artifact_stem}.exe"));
    if source != destination {
        if destination.exists() {
            if destination.is_dir() {
                return Err(format!("安装包目标路径是目录：{}", destination.display()));
            }
            fs::remove_file(&destination).map_err(|error| format!("清理旧安装包失败：{error}"))?;
        }
        fs::rename(&source, &destination).map_err(|error| format!("重命名安装包失败：{error}"))?;
    }

    let installers = list_installer_files_from(&output_dir);
    let newest = artifact_file(&destination)
        .ok_or_else(|| format!("无法读取新安装包信息：{}", destination.display()))?;
    job.log("stdout", format!("安装包输出：{}", destination.display()));
    Ok(json!({
        "releaseDir": release.to_string_lossy(),
        "exePath": exe.to_string_lossy(),
        "installerKind": "nsis",
        "version": version,
        "installers": installers,
        "newest": newest,
    }))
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

    fn test_job() -> PackageJob {
        PackageJob {
            started_ms: now_ms(),
            cancelled: Arc::new(AtomicBool::new(false)),
            runtime: Arc::new(Mutex::new(PackageRuntime {
                state: "running".into(),
                result: None,
                error: None,
                command: None,
                exit_code: None,
            })),
            logs: Arc::new(Mutex::new(LogBuffer::new(100, 128 * 1024))),
        }
    }

    fn packaging_fixture(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("kitova-flutter-{name}-{}", std::process::id()));
        let release = root.join("build/windows/x64/runner/Release");
        fs::create_dir_all(&release).unwrap();
        fs::write(root.join("pubspec.yaml"), "name: demo\nversion: 1.0.0+1\n").unwrap();
        fs::write(release.join("demo.exe"), "fixture").unwrap();
        root
    }

    #[cfg(target_os = "windows")]
    fn write_nsis_script(root: &Path, body: &str) {
        let script_dir = root.join("installer/windows");
        fs::create_dir_all(&script_dir).unwrap();
        fs::write(
            script_dir.join("build_nsis.ps1"),
            format!(
                "param([string]$ReleaseDir,[string]$Version,[string]$EnvName,[string]$OutputDir)\n{body}\n"
            ),
        )
        .unwrap();
    }

    #[cfg(target_os = "windows")]
    fn write_direct_build_nsis_script(root: &Path, body: &str) {
        let script_dir = root.join("installer/windows");
        fs::create_dir_all(&script_dir).unwrap();
        fs::write(
            script_dir.join("build_nsis.ps1"),
            format!(
                "param([string]$ReleaseDir,[string]$Version,[string]$BuildNumber,[string]$EnvName='prod')\n{body}\n"
            ),
        )
        .unwrap();
    }

    #[test]
    fn app_id_is_stable_and_guid_shaped() {
        let path = Path::new(r"D:\demo\project");
        let id = stable_app_id(path);
        assert_eq!(id, stable_app_id(path));
        assert!(id.starts_with('{') && id.ends_with('}') && id.len() == 38);
    }

    #[test]
    fn makensis_candidates_prefer_the_tauri_bundle() {
        let local = Path::new(r"C:\Users\demo\AppData\Local");
        let candidates = makensis_candidates(Some(local));
        assert_eq!(candidates[0], local.join(r"tauri\NSIS\Bin\makensis.exe"));
        assert_eq!(candidates[1], local.join(r"tauri\NSIS\makensis.exe"));
        assert!(candidates.contains(&PathBuf::from(r"C:\Program Files (x86)\NSIS\makensis.exe")));
    }

    #[test]
    fn generates_nsis_script_and_safe_output_name() {
        let root =
            std::env::temp_dir().join(format!("kitova-flutter-nsis-test-{}", std::process::id()));
        let release = root.join("build/windows/x64/runner/Release");
        let output = root.join("installer/out");
        fs::create_dir_all(&release).unwrap();
        fs::create_dir_all(&output).unwrap();
        let exe = release.join("Demo App.exe");
        fs::write(&exe, "fixture").unwrap();
        let script = generate_nsis_script(
            &root,
            &release,
            &exe,
            "1.2.3",
            "prod",
            "Demo: App",
            "Demo Publisher",
            &output,
            Some("fast"),
        )
        .unwrap();
        let text = fs::read_to_string(&script).unwrap();
        assert!(text.contains("!include \"MUI2.nsh\""));
        assert!(text.contains("SetCompressor /FINAL zlib"));
        assert!(text.contains("File /r \""));
        assert!(text.contains("Demo_ App-prod-1.2.3.exe"));
        assert_eq!(
            apply_build_number_override("0.9.9+12", Some("26121920")).unwrap(),
            "0.9.9+26121920"
        );
        assert_eq!(
            apply_build_number_override("0.9.9", Some("26121920")).unwrap(),
            "0.9.9+26121920"
        );
        assert_eq!(
            apply_build_number_override("0.9.9+12", Some("")).unwrap(),
            "0.9.9+12"
        );
        assert!(apply_build_number_override("0.9.9+12", Some("26a1")).is_err());
        assert_eq!(
            default_package_artifact_stem("魔方管家", "preview", "0.9.9+26111010"),
            "魔方管家-preview-0.9.9.26111010"
        );
        assert_eq!(safe_file_stem("Demo: App?"), "Demo_ App_");
        let _ = fs::remove_file(script);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn restricts_installer_output_to_installer_tree() {
        let project = Path::new(r"D:\demo\project");
        assert_eq!(
            resolve_installer_output_dir(project, "installer/custom").unwrap(),
            project.join("installer/custom")
        );
        assert!(resolve_installer_output_dir(project, "../outside").is_err());
        assert!(resolve_installer_output_dir(project, "dist").is_err());
    }

    #[test]
    fn detects_new_or_overwritten_installer_files() {
        let mut before = HashMap::new();
        before.insert(r"d:\demo\installer\out\old.exe".into(), (10_u64, 100_u64));
        let unchanged = json!({
            "path": r"D:\demo\installer\out\old.exe",
            "modifiedMs": 10,
            "size": 100
        });
        let changed = json!({
            "path": r"D:\demo\installer\out\old.exe",
            "modifiedMs": 11,
            "size": 100
        });
        let created = json!({
            "path": r"D:\demo\installer\out\new.exe",
            "modifiedMs": 10,
            "size": 100
        });
        assert!(!is_new_installer(&before, &unchanged));
        assert!(is_new_installer(&before, &changed));
        assert!(is_new_installer(&before, &created));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn rejects_successful_script_without_a_new_installer() {
        let root = packaging_fixture("installer-no-output");
        let output = root.join("installer/out");
        fs::create_dir_all(&output).unwrap();
        fs::write(output.join("old.exe"), "old").unwrap();
        write_nsis_script(&root, "exit 0");
        let error = package_windows(
            json!({
                "projectPath": root,
                "envName": "prod",
                "appName": "Demo",
                "publisher": "Kitova",
                "outputDirectory": "installer/out"
            }),
            &test_job(),
        )
        .unwrap_err();
        assert!(error.contains("未在"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn adapts_direct_build_script_contract_and_reclaims_build_bin_output() {
        let root = packaging_fixture("installer-direct-build-contract");
        write_direct_build_nsis_script(
            &root,
            r#"$ErrorActionPreference = 'Stop'
if ($Version -ne '1.0.0') { throw "unexpected version: $Version" }
if ($BuildNumber -ne '26121920') { throw "unexpected build: $BuildNumber" }
if ($EnvName -ne 'prod') { throw "unexpected environment: $EnvName" }
$outDir = Join-Path $PSScriptRoot '..\..\build\bin'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Set-Content -LiteralPath (Join-Path $outDir 'legacy-script-output.exe') -Value 'fixture'"#,
        );
        let result = package_windows(
            json!({
                "projectPath": root,
                "envName": "prod",
                "appName": "Demo",
                "publisher": "Kitova",
                "outputDirectory": "installer/out",
                "buildNumber": "26121920"
            }),
            &test_job(),
        )
        .unwrap();
        let newest = result.get("newest").and_then(Value::as_object).unwrap();
        let path = PathBuf::from(newest.get("path").and_then(Value::as_str).unwrap());
        assert_eq!(
            path,
            root.join("installer/out/Demo-prod-1.0.0.26121920.exe")
        );
        assert!(path.is_file());
        assert!(!root.join("build/bin/legacy-script-output.exe").exists());
        assert_eq!(
            fs::read_to_string(root.join("pubspec.yaml")).unwrap(),
            "name: demo\nversion: 1.0.0+1\n"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn accepts_a_new_script_output_and_honors_custom_directory() {
        let root = packaging_fixture("installer-custom-output");
        write_nsis_script(
            &root,
            "New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null\nSet-Content -LiteralPath (Join-Path $OutputDir 'script-output.exe') -Value 'fixture'",
        );
        let result = package_windows(
            json!({
                "projectPath": root,
                "envName": "prod",
                "appName": "Demo",
                "publisher": "Kitova",
                "outputDirectory": "installer/custom"
            }),
            &test_job(),
        )
        .unwrap();
        let newest = result.get("newest").and_then(Value::as_object).unwrap();
        let path = PathBuf::from(newest.get("path").and_then(Value::as_str).unwrap());
        assert_eq!(path, root.join("installer/custom/Demo-prod-1.0.0.1.exe"));
        assert!(path.is_file());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn archives_packaging_artifacts_into_a_timestamped_directory() {
        let root = packaging_fixture("artifact-archive");
        let apk_dir = root.join("build/app/outputs/flutter-apk");
        let installer_output = root.join("installer/out");
        fs::create_dir_all(&apk_dir).unwrap();
        fs::create_dir_all(&installer_output).unwrap();
        let apk = apk_dir.join("demo.apk");
        let installer = installer_output.join("demo-setup.exe");
        fs::write(&apk, "apk").unwrap();
        fs::write(&installer, "exe").unwrap();

        let response = archive(json!({
            "projectPath": root,
            "paths": [apk, installer]
        }))
        .unwrap();
        let archive_dir =
            PathBuf::from(response.get("archivedDir").and_then(Value::as_str).unwrap());
        assert!(archive_dir.starts_with(root.join("artifacts-archive")));
        assert!(!apk.exists());
        assert!(!installer.exists());
        assert!(archive_dir.join("demo.apk").is_file());
        assert!(archive_dir.join("demo-setup.exe").is_file());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn deletes_only_known_packaging_artifacts() {
        let root = packaging_fixture("artifact-delete");
        let output = root.join("installer/out");
        fs::create_dir_all(&output).unwrap();
        let installer = output.join("demo-setup.exe");
        let outside = root.join("outside.apk");
        fs::write(&installer, "exe").unwrap();
        fs::write(&outside, "apk").unwrap();

        assert!(delete(json!({
            "projectPath": root,
            "path": outside
        }))
        .is_err());
        assert!(outside.is_file());

        delete(json!({
            "projectPath": root,
            "path": installer
        }))
        .unwrap();
        assert!(!installer.exists());
        let _ = fs::remove_dir_all(root);
    }
}
