use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use crate::process::no_window;

#[derive(Clone, Debug, Serialize)]
pub struct SdkInfo {
    #[serde(rename = "path")]
    pub root: PathBuf,
    pub source: String,
    pub version: String,
}

impl SdkInfo {
    pub fn project_path(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    pub fn command(&self) -> Result<Command, String> {
        let dart = self
            .root
            .join("bin/cache/dart-sdk/bin")
            .join(if cfg!(windows) { "dart.exe" } else { "dart" });
        let package_config = self
            .root
            .join("packages/flutter_tools/.dart_tool/package_config.json");
        let snapshot = self.root.join("bin/cache/flutter_tools.snapshot");
        if !dart.is_file() {
            return Err(format!("Flutter SDK 缺少 Dart：{}", dart.display()));
        }
        if !package_config.is_file() {
            return Err(format!(
                "Flutter SDK 缺少 flutter_tools package_config：{}",
                package_config.display()
            ));
        }
        if !snapshot.is_file() {
            return Err(format!(
                "Flutter SDK 缺少 flutter_tools.snapshot：{}",
                snapshot.display()
            ));
        }

        let mut command = Command::new(dart);
        command
            .arg(format!("--packages={}", package_config.display()))
            .arg(snapshot)
            .env("FLUTTER_ROOT", &self.root);
        Ok(command)
    }
}

pub fn resolve_sdk(project_path: &Path, explicit: Option<&str>) -> Result<SdkInfo, String> {
    if let Some(explicit) = explicit.filter(|value| !value.trim().is_empty()) {
        return validate_sdk(Path::new(explicit.trim()), "项目配置");
    }

    let fvm_sdk = project_path.join(".fvm/flutter_sdk");
    if let Ok(sdk) = validate_sdk(&fvm_sdk, "项目 FVM") {
        return Ok(sdk);
    }

    if let Some(local_sdk) = local_properties_flutter_sdk(project_path) {
        if let Ok(sdk) = validate_sdk(&local_sdk, "local.properties") {
            return Ok(sdk);
        }
    }

    if let Some(root) = std::env::var_os("FLUTTER_ROOT") {
        if let Ok(sdk) = validate_sdk(Path::new(&root), "FLUTTER_ROOT") {
            return Ok(sdk);
        }
    }

    if let Some(sdk) = find_flutter_on_path() {
        return Ok(sdk);
    }

    Err("未找到可用的 Flutter SDK。请配置项目 SDK，或在 PATH 中提供 flutter。".into())
}

fn validate_sdk(path: &Path, source: &str) -> Result<SdkInfo, String> {
    let root = canonical_sdk_root(path)?;
    let dart =
        root.join("bin/cache/dart-sdk/bin")
            .join(if cfg!(windows) { "dart.exe" } else { "dart" });
    let package_config = root.join("packages/flutter_tools/.dart_tool/package_config.json");
    let snapshot = root.join("bin/cache/flutter_tools.snapshot");
    if !dart.is_file() || !package_config.is_file() || !snapshot.is_file() {
        return Err(format!("目录不是完整的 Flutter SDK：{}", root.display()));
    }
    let version = read_version(&root);
    Ok(SdkInfo {
        root,
        source: source.to_owned(),
        version,
    })
}

fn local_properties_flutter_sdk(project: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(project.join("android/local.properties")).ok()?;
    let value = text
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("flutter.sdk="))?
        .trim()
        .trim_matches(['"', '\''])
        .replace("\\\\", "\\");
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

fn canonical_sdk_root(path: &Path) -> Result<PathBuf, String> {
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("SDK 路径无效（{}）：{error}", path.display()))?;
    let canonical = clean_windows_path(canonical);
    if canonical.file_name().and_then(|name| name.to_str()) == Some("bin") {
        return canonical
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "SDK bin 目录没有父目录".to_string());
    }
    if canonical.file_name().and_then(|name| name.to_str()) == Some("flutter_sdk") {
        if let Some(bin) = canonical.parent() {
            if bin.file_name().and_then(|name| name.to_str()) == Some(".fvm") {
                return Ok(canonical);
            }
        }
    }
    Ok(canonical)
}

pub(crate) fn clean_windows_path(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

fn read_version(root: &Path) -> String {
    let path = root.join("bin/cache/flutter.version.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return "unknown".into();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return "unknown".into();
    };
    value
        .get("frameworkVersion")
        .or_else(|| value.get("version"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown")
        .to_owned()
}

fn find_flutter_on_path() -> Option<SdkInfo> {
    static PATH_CACHE: OnceLock<Mutex<Option<SdkInfo>>> = OnceLock::new();
    let cache = PATH_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.as_ref() {
            if cached
                .root
                .join("bin/cache/flutter_tools.snapshot")
                .is_file()
            {
                return Some(cached.clone());
            }
        }
    }

    let mut command = Command::new(if cfg!(windows) { "where.exe" } else { "which" });
    command.arg("flutter");
    no_window(&mut command);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let path = Path::new(line.trim());
        let root = path.parent()?.parent()?;
        if let Ok(sdk) = validate_sdk(root, "PATH") {
            if let Ok(mut guard) = cache.lock() {
                *guard = Some(sdk.clone());
            }
            return Some(sdk);
        }
    }
    None
}

pub fn discover_sdks(saved: &[String]) -> Vec<SdkInfo> {
    let mut caches = Vec::new();
    if let Some(cache) = std::env::var_os("FVM_CACHE_PATH").filter(|path| !path.is_empty()) {
        let cache = PathBuf::from(cache);
        caches.push(cache.join("versions"));
        caches.push(cache);
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        caches.push(PathBuf::from(home).join("fvm/versions"));
    }
    collect_sdks(saved, &caches)
}

fn collect_sdks(saved: &[String], caches: &[PathBuf]) -> Vec<SdkInfo> {
    let mut found = Vec::new();
    let mut add = |path: &Path, source| {
        if let Ok(sdk) = validate_sdk(path, source) {
            if !found.iter().any(|item: &SdkInfo| item.root == sdk.root) {
                found.push(sdk);
            }
        }
    };
    for path in saved {
        add(Path::new(path), "本地 SDK");
    }
    for cache in caches {
        if let Ok(entries) = cache.read_dir() {
            for entry in entries.flatten() {
                add(&entry.path(), "FVM");
            }
        }
    }
    found.sort_by(|left, right| left.root.cmp(&right.root));
    found
}

pub fn environment_for_sdk(sdk: &SdkInfo) -> Result<[(OsString, OsString); 2], String> {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let paths = std::iter::once(sdk.root.join("bin")).chain(std::env::split_paths(&inherited));
    let path = std::env::join_paths(paths).map_err(|error| format!("SDK PATH 无效：{error}"))?;
    Ok([
        ("FLUTTER_ROOT".into(), sdk.root.clone().into_os_string()),
        ("PATH".into(), path),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_flutter_sdk_from_android_local_properties() {
        let temp = std::env::temp_dir().join(format!(
            "kitova-sdk-local-properties-test-{}",
            std::process::id()
        ));
        let project = temp.join("app");
        let sdk_root = temp.join("sdk");
        let dart = if cfg!(windows) { "dart.exe" } else { "dart" };
        for file in [
            sdk_root.join("bin/cache/dart-sdk/bin").join(dart),
            sdk_root.join("bin/cache/flutter_tools.snapshot"),
            sdk_root.join("packages/flutter_tools/.dart_tool/package_config.json"),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        std::fs::write(
            sdk_root.join("bin/cache/flutter.version.json"),
            serde_json::json!({"frameworkVersion": "3.47.7"}).to_string(),
        )
        .unwrap();
        std::fs::create_dir_all(project.join("android")).unwrap();
        let escaped = sdk_root.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            project.join("android/local.properties"),
            format!("flutter.sdk={escaped}\n"),
        )
        .unwrap();
        let sdk = resolve_sdk(&project, None).unwrap();
        let expected_root = canonical_sdk_root(&sdk_root).unwrap();
        assert_eq!(sdk.version, "3.47.7");
        assert_eq!(sdk.root, expected_root);
        assert_eq!(sdk.source, "local.properties");
        let _ = std::fs::remove_dir_all(temp);
    }

    #[test]
    fn discovers_complete_sdks_and_honors_selection_over_project_fvm() {
        let temp = std::env::temp_dir().join(format!("kitova-sdk-test-{}", std::process::id()));
        let project = temp.join("app");
        let cache = temp.join("versions");
        let fvm = project.join(".fvm/flutter_sdk");
        let chosen = cache.join("other");
        for (root, version) in [(&fvm, "3.29.0"), (&chosen, "3.38.3")] {
            let dart = if cfg!(windows) { "dart.exe" } else { "dart" };
            for file in [
                root.join("bin/cache/dart-sdk/bin").join(dart),
                root.join("bin/cache/flutter_tools.snapshot"),
                root.join("packages/flutter_tools/.dart_tool/package_config.json"),
            ] {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "").unwrap();
            }
            std::fs::write(
                root.join("bin/cache/flutter.version.json"),
                serde_json::json!({"frameworkVersion": version}).to_string(),
            )
            .unwrap();
        }
        let incomplete = cache.join("incomplete");
        std::fs::create_dir_all(&incomplete).unwrap();
        let saved = vec![
            chosen.to_string_lossy().into_owned(),
            fvm.to_string_lossy().into_owned(),
        ];
        assert_eq!(collect_sdks(&saved, &[cache]).len(), 2);
        assert_eq!(resolve_sdk(&project, None).unwrap().version, "3.29.0");
        let sdk = resolve_sdk(&project, chosen.to_str()).unwrap();
        assert_eq!(sdk.version, "3.38.3");
        let env = environment_for_sdk(&sdk).unwrap();
        assert_eq!(
            std::env::split_paths(&env[1].1).next().unwrap(),
            sdk.root.join("bin")
        );
        assert!(resolve_sdk(&project, incomplete.to_str()).is_err());
        std::fs::remove_dir_all(temp).unwrap();
    }
}
