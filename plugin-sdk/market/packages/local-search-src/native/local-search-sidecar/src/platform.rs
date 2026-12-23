//! Windows 平台边界：定位/启动 Everything，以及打开和定位搜索结果。

use std::ffi::OsStr;
#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const CLIENT_PATH_CACHE_TTL: Duration = Duration::from_secs(30);

type ClientPathCacheEntry = (Instant, Option<PathBuf>);

pub fn find_client_path_cached() -> Option<PathBuf> {
    static CACHE: OnceLock<Mutex<Option<ClientPathCacheEntry>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((checked_at, path)) = guard.as_ref() {
            if checked_at.elapsed() < CLIENT_PATH_CACHE_TTL {
                return path.clone();
            }
        }
    }
    let resolved = find_client_path();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), resolved.clone()));
    }
    resolved
}

pub fn find_client_path() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(variable) {
            candidates.push(
                PathBuf::from(root)
                    .join("Everything")
                    .join("Everything.exe"),
            );
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Programs")
                .join("Everything")
                .join("Everything.exe"),
        );
    }

    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    registry_client_path().filter(|path| path.is_file())
}

pub fn launch_client() -> Result<String, String> {
    let path = find_client_path().ok_or("未找到完整版 Everything.exe")?;
    let mut command = Command::new(&path);
    command
        .arg("-startup")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .map_err(|error| format!("启动 Everything 失败（{}）：{error}", path.display()))?;
    Ok(path.to_string_lossy().to_string())
}

pub fn open_client() -> Result<(), String> {
    let path = find_client_path().ok_or("未找到完整版 Everything.exe")?;
    Command::new(&path)
        .spawn()
        .map_err(|error| format!("打开 Everything 失败（{}）：{error}", path.display()))?;
    Ok(())
}

pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("路径已不存在：{}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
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

        let operation = wide("open");
        let file = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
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
            Err(format!("Windows Shell 无法打开路径：返回值 {result}"))
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("V1 仅支持 Windows".into())
    }
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("路径已不存在：{}", path.display()));
    }
    if path.is_dir() {
        return open_path(path);
    }

    let mut command = Command::new("explorer.exe");
    command
        .arg(format!("/select,{}", path.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .map_err(|error| format!("打开资源管理器失败：{error}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn registry_client_path() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    for key in [
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\Everything.exe",
        "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\Everything.exe",
        "HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\App Paths\\Everything.exe",
    ] {
        let Ok(output) = Command::new("reg.exe")
            .args(["query", key, "/ve"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(rest) = text.split("REG_SZ").nth(1) {
            let value = rest.trim().trim_matches('"');
            if !value.is_empty() {
                return Some(PathBuf::from(value));
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn registry_client_path() -> Option<PathBuf> {
    None
}

#[cfg(target_os = "windows")]
fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_paths_are_rejected_before_shell_execute() {
        let path = std::env::temp_dir().join("kitova-local-search-definitely-missing");
        assert!(open_path(&path).is_err());
        assert!(reveal_path(&path).is_err());
    }
}
