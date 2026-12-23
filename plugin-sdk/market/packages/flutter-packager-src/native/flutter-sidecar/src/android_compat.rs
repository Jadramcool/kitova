use crate::sdk::SdkInfo;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
struct Version(Vec<u64>);

impl Version {
    fn parse(value: &str) -> Option<Self> {
        let start = value.find(|character: char| character.is_ascii_digit())?;
        let rest = &value[start..];
        let end = rest
            .find(|character: char| !(character.is_ascii_digit() || character == '.'))
            .unwrap_or(rest.len());
        let token = rest[..end].trim_matches('.');
        if token.is_empty() {
            return None;
        }
        let parts: Option<Vec<u64>> = token
            .split('.')
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<u64>().ok())
            .collect();
        let parts = parts?;
        if parts.is_empty() {
            None
        } else {
            Some(Self(parts))
        }
    }

    fn older_than(&self, required: &Self) -> bool {
        let length = self.0.len().max(required.0.len());
        for index in 0..length {
            let actual = self.0.get(index).copied().unwrap_or(0);
            let required = required.0.get(index).copied().unwrap_or(0);
            if actual != required {
                return actual < required;
            }
        }
        false
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            &self
                .0
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("."),
        )
    }
}

#[derive(Default)]
struct Thresholds {
    gradle: Option<Version>,
    agp: Option<Version>,
    kotlin: Option<Version>,
}

pub fn append_android_compat_args(
    args: &mut Vec<String>,
    sdk: &SdkInfo,
    project: &Path,
) -> Vec<String> {
    if !project.join("android").is_dir() {
        return Vec::new();
    }
    let mut added = Vec::new();
    if !args
        .iter()
        .any(|arg| arg == "--android-skip-build-dependency-validation")
        && dependency_validation_bypass_reason(sdk, project).is_some()
    {
        let flag = "--android-skip-build-dependency-validation".to_string();
        args.push(flag.clone());
        added.push(flag);
    }
    if !has_kotlin_incremental_arg(args) && should_disable_kotlin_incremental(project) {
        let flag = "--android-project-arg=kotlin.incremental=false".to_string();
        args.push(flag.clone());
        added.push(flag);
    }
    added
}

fn has_kotlin_incremental_arg(args: &[String]) -> bool {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if let Some(value) = arg.strip_prefix("--android-project-arg=") {
            if value.starts_with("kotlin.incremental=") {
                return true;
            }
        } else if let Some(value) = arg.strip_prefix("-P") {
            if value.starts_with("kotlin.incremental=") {
                return true;
            }
            if value.is_empty() {
                if let Some(next) = args.get(index + 1) {
                    if next.starts_with("kotlin.incremental=") {
                        return true;
                    }
                    index += 1;
                }
            }
        } else if arg == "--android-project-arg" {
            if let Some(next) = args.get(index + 1) {
                if next.starts_with("kotlin.incremental=") {
                    return true;
                }
                index += 1;
            }
        }
        index += 1;
    }
    false
}

pub fn should_disable_kotlin_incremental(project: &Path) -> bool {
    let Some(cache) = pub_cache_path() else {
        return false;
    };
    different_filesystem_roots(project, &cache)
}

fn pub_cache_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PUB_CACHE").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(path));
    }
    #[cfg(target_os = "windows")]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(local).join("Pub/Cache"));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .map(|home| home.join(".pub-cache"))
}

fn different_filesystem_roots(left: &Path, right: &Path) -> bool {
    let marker = |path: &Path| {
        crate::sdk::clean_windows_path(path.to_path_buf())
            .components()
            .next()
            .map(|component| component.as_os_str().to_string_lossy().to_ascii_lowercase())
    };
    matches!((marker(left), marker(right)), (Some(left), Some(right)) if left != right)
}

pub fn dependency_validation_bypass_reason(sdk: &SdkInfo, project: &Path) -> Option<String> {
    let checker_path = sdk
        .root
        .join("packages/flutter_tools/gradle/src/main/kotlin/DependencyVersionChecker.kt");
    let checker = fs::read_to_string(checker_path).ok()?;
    if !checker.contains("--android-skip-build-dependency-validation") {
        return None;
    }
    let thresholds = parse_thresholds(&checker);
    let build_text = android_build_text(project);
    let gradle = project_gradle_version(project);
    let agp = find_plugin_version(&build_text, "com.android.application")
        .or_else(|| find_classpath_version(&build_text, "com.android.tools.build:gradle:"));
    let kotlin = find_plugin_version(&build_text, "org.jetbrains.kotlin.android").or_else(|| {
        find_classpath_version(&build_text, "org.jetbrains.kotlin:kotlin-gradle-plugin:")
    });

    let mut mismatches = Vec::new();
    if let (Some(actual), Some(required)) = (gradle.as_ref(), thresholds.gradle.as_ref()) {
        if actual.older_than(required) {
            mismatches.push(format!("Gradle {actual} < {required}"));
        }
    }
    if let (Some(actual), Some(required)) = (agp.as_ref(), thresholds.agp.as_ref()) {
        if actual.older_than(required) {
            mismatches.push(format!("AGP {actual} < {required}"));
        }
    }
    if let (Some(actual), Some(required)) = (kotlin.as_ref(), thresholds.kotlin.as_ref()) {
        if actual.older_than(required) {
            mismatches.push(format!("Kotlin {actual} < {required}"));
        }
    }

    (!mismatches.is_empty()).then(|| mismatches.join("; "))
}

fn parse_thresholds(text: &str) -> Thresholds {
    Thresholds {
        gradle: parse_threshold(text, "errorGradleVersion"),
        agp: parse_threshold(text, "errorAGPVersion"),
        kotlin: parse_threshold(text, "errorKGPVersion"),
    }
}

fn parse_threshold(text: &str, name: &str) -> Option<Version> {
    let line = text.lines().find(|line| line.contains(name))?;
    let open = line.find('(')?;
    let close = line[open + 1..].find(')')? + open + 1;
    let components: Vec<u64> = line[open + 1..close]
        .split(|character: char| !character.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect();
    if components.len() < 2 {
        None
    } else {
        Some(Version(components))
    }
}

fn project_gradle_version(project: &Path) -> Option<Version> {
    let path = project.join("android/gradle/wrapper/gradle-wrapper.properties");
    let text = fs::read_to_string(path).ok()?;
    let distribution = text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("distributionUrl="))?;
    let start = distribution.find("gradle-")? + "gradle-".len();
    Version::parse(&distribution[start..])
}

fn android_build_text(project: &Path) -> String {
    let paths = [
        "android/settings.gradle.kts",
        "android/settings.gradle",
        "android/build.gradle.kts",
        "android/build.gradle",
    ];
    paths
        .into_iter()
        .filter_map(|relative| fs::read_to_string(project.join(relative)).ok())
        .collect::<Vec<_>>()
        .join("\n")
}

fn find_plugin_version(text: &str, marker: &str) -> Option<Version> {
    let start = text.find(marker)? + marker.len();
    let tail = &text[start..];
    let version = tail.find("version")? + "version".len();
    let after_version = &tail[version..];
    let quote = after_version.find(['"', '\''])?;
    let quote_character = after_version.as_bytes().get(quote).copied()?;
    let value_start = quote + 1;
    let value_end = after_version[value_start..]
        .bytes()
        .position(|character| character == quote_character)?
        + value_start;
    Version::parse(&after_version[value_start..value_end])
}

fn find_classpath_version(text: &str, marker: &str) -> Option<Version> {
    let start = text.find(marker)? + marker.len();
    Version::parse(&text[start..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str, version: &str, flag: bool) -> (PathBuf, PathBuf, SdkInfo) {
        let root = std::env::temp_dir().join(format!(
            "kitova-android-compat-{}-{name}",
            std::process::id()
        ));
        let sdk_root = root.join("flutter");
        let project = root.join("project");
        let checker = sdk_root
            .join("packages/flutter_tools/gradle/src/main/kotlin/DependencyVersionChecker.kt");
        fs::create_dir_all(checker.parent().unwrap()).unwrap();
        let flag_text = if flag {
            "Alternatively, use \"--android-skip-build-dependency-validation\""
        } else {
            ""
        };
        fs::write(
            checker,
            format!(
                r#"internal val errorGradleVersion: Version = Version(8, 14, 0)
internal val errorAGPVersion: AndroidPluginVersion = AndroidPluginVersion(8, 11, 1)
internal val errorKGPVersion: Version = Version(2, 2, 20)
{flag_text}
"#
            ),
        )
        .unwrap();
        let sdk = SdkInfo {
            root: sdk_root,
            source: "test".into(),
            version: version.into(),
        };
        (root, project, sdk)
    }

    fn write_project(project: &Path, gradle: &str, agp: &str, kotlin: &str) {
        let wrapper = project.join("android/gradle/wrapper/gradle-wrapper.properties");
        fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
        fs::write(
            wrapper,
            format!("distributionUrl=https\\://services.gradle.org/distributions/gradle-{gradle}-all.zip\n"),
        )
        .unwrap();
        fs::create_dir_all(project.join("android")).unwrap();
        fs::write(
            project.join("android/settings.gradle.kts"),
            format!(
                "plugins {{\n  id(\"com.android.application\") version \"{agp}\" apply false\n  id(\"org.jetbrains.kotlin.android\") version \"{kotlin}\" apply false\n}}\n"
            ),
        )
        .unwrap();
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn detects_cross_drive_pub_cache_for_kotlin_incremental_workaround() {
        assert!(different_filesystem_roots(
            Path::new(r"D:\work\app"),
            Path::new(r"C:\Users\demo\AppData\Local\Pub\Cache")
        ));
        assert!(different_filesystem_roots(
            Path::new(r"\\?\D:\work\app"),
            Path::new(r"C:\Users\demo\AppData\Local\Pub\Cache")
        ));
        assert!(!different_filesystem_roots(
            Path::new(r"\\?\D:\work\app"),
            Path::new(r"D:\pub-cache")
        ));
        assert!(!different_filesystem_roots(
            Path::new(r"D:\work\app"),
            Path::new(r"D:\pub-cache")
        ));
    }

    #[test]
    fn detects_explicit_kotlin_incremental_project_args() {
        assert!(has_kotlin_incremental_arg(&[
            "--android-project-arg=kotlin.incremental=true".into()
        ]));
        assert!(has_kotlin_incremental_arg(&[
            "--android-project-arg".into(),
            "kotlin.incremental=true".into(),
        ]));
        assert!(has_kotlin_incremental_arg(&[
            "-Pkotlin.incremental=true".into()
        ]));
        assert!(has_kotlin_incremental_arg(&[
            "-P".into(),
            "kotlin.incremental=false".into(),
        ]));
        assert!(!has_kotlin_incremental_arg(&[
            "--dart-define=ENV=dev".into(),
            "-Pother=1".into(),
        ]));
    }

    #[test]
    fn append_android_compat_args_skips_projects_without_android_dir() {
        let (root, project, sdk) = fixture("no-android-dir", "3.47.7", true);
        let mut args = vec!["--debug".into()];
        let added = append_android_compat_args(&mut args, &sdk, &project);
        assert!(added.is_empty());
        assert_eq!(args, vec!["--debug"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn append_android_compat_args_respects_explicit_kotlin_incremental_flag() {
        let (root, project, sdk) = fixture("explicit-kotlin", "3.47.7", true);
        write_project(&project, "8.14.0", "8.11.1", "2.2.20");
        let mut args = vec!["--debug".into(), "-Pkotlin.incremental=true".into()];
        let added = append_android_compat_args(&mut args, &sdk, &project);
        assert!(added.is_empty());
        assert!(!args.contains(&"--android-project-arg=kotlin.incremental=false".into()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn detects_all_supported_android_toolchain_mismatches() {
        let (root, project, sdk) = fixture("mismatch", "3.47.7", true);
        write_project(&project, "8.11.1", "8.9.1", "2.1.0");
        let reason = dependency_validation_bypass_reason(&sdk, &project).unwrap();
        assert!(reason.contains("Gradle 8.11.1 < 8.14.0"));
        assert!(reason.contains("AGP 8.9.1 < 8.11.1"));
        assert!(reason.contains("Kotlin 2.1.0 < 2.2.20"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn leaves_supported_android_toolchains_alone() {
        let (root, project, sdk) = fixture("supported", "3.47.7", true);
        write_project(&project, "8.14.0", "8.11.1", "2.2.20");
        assert!(dependency_validation_bypass_reason(&sdk, &project).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn does_not_bypass_when_the_sdk_lacks_the_flag() {
        let (root, project, sdk) = fixture("no-flag", "3.24.0", false);
        write_project(&project, "8.11.1", "8.9.1", "2.1.0");
        assert!(dependency_validation_bypass_reason(&sdk, &project).is_none());
        let _ = fs::remove_dir_all(root);
    }
}
