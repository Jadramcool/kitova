//! 系统启动器索引：从开始菜单和 Windows Shell `AppsFolder` 发现可启动应用，
//! 并保存最近使用 / 固定状态。`AppsFolder` 覆盖 MSIX/UWP 应用，开始菜单
//! `.lnk` 保留安装器自带的启动参数；两者按名称去重，避免重复展示。
//!
//! 两者都不覆盖的程序可通过手动添加 `.exe` / `.lnk` 进入启动器。应用索引与
//! 用户状态分文件保存：重新扫描不应覆盖固定项、使用频率或手动添加项。

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, Runtime};

const CACHE_VERSION: u32 = 4;
const PREFS_VERSION: u32 = 2;
const CACHE_MAX_AGE_MS: u64 = 60 * 60 * 1000;
const MAX_SCAN_DEPTH: usize = 8;

/// 索引中的一条开始菜单应用。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct IndexedApp {
    id: String,
    name: String,
    path: String,
    /// `user` / `common` = 开始菜单 `.lnk`，`apps-folder` = Windows Shell，
    /// `manual` = 用户手动添加
    source: String,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppCache {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    scanned_at: u64,
    #[serde(default)]
    apps: Vec<IndexedApp>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AppUsage {
    #[serde(default)]
    last_used_at: u64,
    #[serde(default)]
    use_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ManualApp {
    id: String,
    name: String,
    path: String,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherPrefs {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    pinned: Vec<String>,
    #[serde(default)]
    usage: HashMap<String, AppUsage>,
    #[serde(default)]
    manual_apps: Vec<ManualApp>,
}

impl Default for LauncherPrefs {
    fn default() -> Self {
        Self {
            version: PREFS_VERSION,
            pinned: Vec::new(),
            usage: HashMap::new(),
            manual_apps: Vec::new(),
        }
    }
}

/// 返回给启动器的应用条目，附带使用状态。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherApp {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: String,
    pub keywords: Vec<String>,
    pub icon: Option<String>,
    pub pinned: bool,
    pub last_used_at: Option<u64>,
    pub use_count: u64,
}

/// 应用索引快照。`fromCache=false` 表示本次刚完成重新扫描。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherAppsResponse {
    pub revision: u64,
    pub apps: Vec<LauncherApp>,
    pub pinned: Vec<String>,
    pub scanned_at: u64,
    pub from_cache: bool,
    pub warning: Option<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn cache_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("launcher-apps.json"))
}

fn prefs_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("launcher.json"))
}

fn load_cache_from(path: &Path) -> Option<AppCache> {
    let raw = fs::read_to_string(path).ok()?;
    let cache = serde_json::from_str::<AppCache>(&raw).ok()?;
    (cache.version == CACHE_VERSION).then_some(cache)
}

fn save_cache_to(path: &Path, cache: &AppCache) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cache).map_err(|e| e.to_string())?;
    crate::store::atomic::write(path, text)
        .map_err(|e| format!("写入应用索引失败 {}: {e}", path.display()))
}

fn load_prefs_from(path: &Path) -> LauncherPrefs {
    let Ok(raw) = fs::read_to_string(path) else {
        return LauncherPrefs::default();
    };
    match serde_json::from_str::<LauncherPrefs>(&raw) {
        Ok(mut prefs) => {
            prefs.version = PREFS_VERSION;
            prefs
        }
        Err(e) => {
            eprintln!(
                "[Kitova] 启动器状态解析失败（按空状态处理）{}: {e}",
                path.display()
            );
            LauncherPrefs::default()
        }
    }
}

fn save_prefs_to(path: &Path, prefs: &LauncherPrefs) -> Result<(), String> {
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    crate::store::atomic::write(path, text)
        .map_err(|e| format!("写入启动器状态失败 {}: {e}", path.display()))
}

fn set_pinned_id(prefs: &mut LauncherPrefs, id: &str, pinned: bool) {
    if pinned {
        if !prefs.pinned.iter().any(|entry| entry == id) {
            prefs.pinned.push(id.to_string());
        }
    } else {
        prefs.pinned.retain(|entry| entry != id);
    }
}

fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn update_prefs<R: Runtime, T>(
    app: &AppHandle<R>,
    f: impl FnOnce(&mut LauncherPrefs) -> T,
) -> Result<T, String> {
    let path = prefs_file(app)?;
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut prefs = load_prefs_from(&path);
    let result = f(&mut prefs);
    save_prefs_to(&path, &prefs)?;
    Ok(result)
}

fn start_menu_roots() -> Vec<(PathBuf, &'static str)> {
    #[cfg(windows)]
    {
        let mut roots = Vec::new();
        let mut seen = HashSet::new();
        for (env_key, suffix, source) in [
            (
                "APPDATA",
                "Microsoft\\Windows\\Start Menu\\Programs",
                "user",
            ),
            (
                "PROGRAMDATA",
                "Microsoft\\Windows\\Start Menu\\Programs",
                "common",
            ),
        ] {
            let Some(base) = std::env::var_os(env_key) else {
                continue;
            };
            let root = PathBuf::from(base).join(suffix);
            let identity = root.to_string_lossy().to_lowercase();
            if root.is_dir() && seen.insert(identity) {
                roots.push((root, source));
            }
        }
        roots
    }

    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn should_skip_shortcut(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        "uninstall",
        "unins",
        "卸载",
        "readme",
        "帮助",
        "help",
        "update",
        "更新",
        "website",
        "官网",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn is_shortcut(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
}

#[cfg(windows)]
struct ComApartment {
    should_uninitialize: bool,
}

#[cfg(windows)]
impl ComApartment {
    fn initialize() -> Option<Self> {
        use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            Some(Self {
                should_uninitialize: true,
            })
        } else if result == RPC_E_CHANGED_MODE {
            // COM is already initialized on this thread in another apartment. Shell APIs
            // remain usable, but this call must not be balanced with CoUninitialize.
            Some(Self {
                should_uninitialize: false,
            })
        } else {
            None
        }
    }
}

#[cfg(windows)]
impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.should_uninitialize {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

fn keywords_for(root: &Path, path: &Path) -> Vec<String> {
    let mut words = Vec::new();
    if let Ok(relative) = path.strip_prefix(root) {
        for component in relative.parent().into_iter().flat_map(Path::components) {
            let text = component.as_os_str().to_string_lossy();
            for part in text.split(['\\', '/', '-', '_']) {
                let part = part.trim();
                if part.len() >= 2 && !words.iter().any(|word: &String| word == part) {
                    words.push(part.to_string());
                }
            }
        }
    }
    words.truncate(16);
    words
}

fn shortcut_id(path: &Path) -> String {
    let normalized = path.to_string_lossy().to_lowercase();
    let digest = Sha256::digest(normalized.as_bytes());
    let hex = format!("{digest:x}");
    format!("app:{}", &hex[..16])
}

fn source_rank(source: &str) -> u8 {
    match source {
        "user" => 0,
        "common" => 1,
        "apps-folder" => 2,
        "manual" => 3,
        _ => 4,
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| extensions.iter().any(|item| ext.eq_ignore_ascii_case(item)))
}

fn is_manual_launch_file(path: &Path) -> bool {
    has_extension(path, &["exe", "lnk"])
}

fn displayable_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.into_owned()
    }
}

fn manual_app_to_indexed(app: &ManualApp) -> IndexedApp {
    IndexedApp {
        id: app.id.clone(),
        name: app.name.clone(),
        path: app.path.clone(),
        source: "manual".into(),
        keywords: app.keywords.clone(),
        icon: app.icon.clone(),
    }
}

fn manual_keywords(path: &Path) -> Vec<String> {
    let mut words = vec!["手动添加".to_string()];
    if let Some(stem) = path.file_stem().and_then(|name| name.to_str()) {
        words.push(stem.to_string());
    }
    if let Some(parent) = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
    {
        let parent = parent.trim();
        if !parent.is_empty() && !words.iter().any(|word| word == parent) {
            words.push(parent.to_string());
        }
    }
    words.truncate(16);
    words
}

fn manual_app_from_input(name: Option<&str>, raw_path: &str) -> Result<ManualApp, String> {
    let raw_path = raw_path.trim();
    if raw_path.is_empty() {
        return Err("请选择要添加的应用".into());
    }
    if raw_path.contains('\0') {
        return Err("应用路径包含无效字符".into());
    }

    let candidate = PathBuf::from(raw_path);
    if !candidate.is_absolute() {
        return Err("请输入应用的完整路径".into());
    }
    let path = fs::canonicalize(&candidate)
        .map_err(|error| format!("找不到应用文件 {}：{error}", candidate.display()))?;
    if !path.is_file() {
        return Err("请选择应用的可执行文件或快捷方式".into());
    }
    if !is_manual_launch_file(&path) {
        return Err("手动添加目前只支持 .exe 和 .lnk 文件".into());
    }

    let fallback_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .ok_or_else(|| "无法从文件名读取应用名称".to_string())?;
    let name = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback_name);
    if name.chars().count() > 80 {
        return Err("应用名称不能超过 80 个字符".into());
    }

    let path_text = displayable_path(&path);
    let icon = if is_shortcut(&path) {
        shortcut_icon(&path)
    } else {
        file_icon(&path)
    };
    Ok(ManualApp {
        id: shortcut_id(Path::new(&path_text)),
        name: name.to_string(),
        path: path_text,
        keywords: manual_keywords(&path),
        icon,
    })
}

fn with_manual_apps(mut indexed: Vec<IndexedApp>, prefs: &LauncherPrefs) -> Vec<IndexedApp> {
    let mut ids: HashSet<String> = indexed.iter().map(|app| app.id.clone()).collect();
    let mut paths: HashSet<String> = indexed.iter().map(|app| app.path.to_lowercase()).collect();
    for manual in &prefs.manual_apps {
        let normalized_path = manual.path.to_lowercase();
        if !ids.insert(manual.id.clone()) || !paths.insert(normalized_path) {
            continue;
        }
        indexed.push(manual_app_to_indexed(manual));
    }
    indexed.sort_by_key(|app| app.name.to_lowercase());
    indexed
}

fn merge_scanned_apps(apps: Vec<IndexedApp>) -> Vec<IndexedApp> {
    let mut by_name: HashMap<String, IndexedApp> = HashMap::new();
    for candidate in apps {
        let key = candidate.name.to_lowercase();
        let replace = by_name
            .get(&key)
            .is_none_or(|current| source_rank(&candidate.source) < source_rank(&current.source));
        if replace {
            by_name.insert(key, candidate);
        }
    }
    let mut merged: Vec<IndexedApp> = by_name.into_values().collect();
    merged.sort_by_key(|app| app.name.to_lowercase());
    merged
}

#[cfg(windows)]
fn shortcut_resource(path: &Path) -> Option<PathBuf> {
    let _com = ComApartment::initialize()?;
    shortcut_resource_initialized(path)
}

#[cfg(windows)]
fn shortcut_resource_initialized(path: &Path) -> Option<PathBuf> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::{
        CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    unsafe {
        let shell_link =
            CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist_file: IPersistFile = shell_link.cast().ok()?;
        persist_file
            .Load(
                &HSTRING::from(path.as_os_str().to_string_lossy().as_ref()),
                STGM_READ,
            )
            .ok()?;

        let mut target = [0u16; 32_768];
        let mut find_data = WIN32_FIND_DATAW::default();
        if shell_link.GetPath(&mut target, &mut find_data, 0).is_ok() {
            let end = target
                .iter()
                .position(|code| *code == 0)
                .unwrap_or(target.len());
            if end > 0 {
                let resolved = PathBuf::from(String::from_utf16_lossy(&target[..end]));
                if resolved.exists() {
                    return Some(resolved);
                }
            }
        }

        let mut icon_location = [0u16; 32_768];
        let mut icon_index = 0;
        if shell_link
            .GetIconLocation(&mut icon_location, &mut icon_index)
            .is_ok()
        {
            let end = icon_location
                .iter()
                .position(|code| *code == 0)
                .unwrap_or(icon_location.len());
            if end > 0 {
                let raw = String::from_utf16_lossy(&icon_location[..end]);
                let icon_path = raw.rsplit_once(',').map_or(raw.as_str(), |(path, _)| path);
                let resolved = PathBuf::from(icon_path.trim());
                if resolved.exists() {
                    return Some(resolved);
                }
            }
        }
        None
    }
}

#[cfg(windows)]
fn file_icon(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    };
    use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    struct Cleanup {
        icon: HICON,
        mask: HBITMAP,
        color: HBITMAP,
        dc: HDC,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            unsafe {
                if !self.dc.is_null() {
                    DeleteDC(self.dc);
                }
                if !self.color.is_null() {
                    DeleteObject(self.color as HGDIOBJ);
                }
                if !self.mask.is_null() {
                    DeleteObject(self.mask as HGDIOBJ);
                }
                if !self.icon.is_null() {
                    DestroyIcon(self.icon);
                }
            }
        }
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut file_info = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut file_info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if found == 0 || file_info.hIcon.is_null() {
        return None;
    }

    let mut icon_info = ICONINFO::default();
    if unsafe { GetIconInfo(file_info.hIcon, &mut icon_info) } == 0 {
        unsafe {
            DestroyIcon(file_info.hIcon);
        }
        return None;
    }

    let mut cleanup = Cleanup {
        icon: file_info.hIcon,
        mask: icon_info.hbmMask,
        color: icon_info.hbmColor,
        dc: std::ptr::null_mut(),
    };
    let color = if icon_info.hbmColor.is_null() {
        icon_info.hbmMask
    } else {
        icon_info.hbmColor
    };
    if color.is_null() {
        return None;
    }

    let mut bitmap = BITMAP::default();
    let object_size = unsafe {
        GetObjectW(
            color as HGDIOBJ,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bitmap as *mut BITMAP as *mut _,
        )
    };
    if object_size == 0 || bitmap.bmWidth <= 0 || bitmap.bmHeight <= 0 {
        return None;
    }
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    if dc.is_null() {
        return None;
    }
    cleanup.dc = dc;

    let width = bitmap.bmWidth as u32;
    let height = bitmap.bmHeight as u32;
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    let lines = unsafe {
        GetDIBits(
            dc,
            color,
            0,
            height,
            bgra.as_mut_ptr() as *mut _,
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return None;
    }

    let has_alpha = bgra.chunks_exact(4).any(|pixel| pixel[3] != 0);
    let mask_rgba = if !has_alpha {
        let mut mask_bmi = bmi;
        let mut mask_bgra = vec![0u8; bgra.len()];
        let lines = unsafe {
            GetDIBits(
                dc,
                icon_info.hbmMask,
                0,
                height,
                mask_bgra.as_mut_ptr() as *mut _,
                &mut mask_bmi,
                DIB_RGB_COLORS,
            )
        };
        (lines > 0).then_some(mask_bgra)
    } else {
        None
    };

    let mut rgba = Vec::with_capacity(bgra.len());
    for (index, pixel) in bgra.chunks_exact(4).enumerate() {
        let mut alpha = pixel[3];
        if !has_alpha {
            alpha = if mask_rgba
                .as_ref()
                .and_then(|mask| mask.get(index * 4))
                .is_some_and(|value| *value > 0)
            {
                0
            } else {
                255
            };
        }
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], alpha]);
    }
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png_bytes)
    ))
}

#[cfg(not(windows))]
fn file_icon(_path: &Path) -> Option<String> {
    None
}

#[cfg(windows)]
fn shortcut_icon(path: &Path) -> Option<String> {
    file_icon(&shortcut_resource(path)?)
}

#[cfg(windows)]
fn shortcut_icon_initialized(path: &Path) -> Option<String> {
    file_icon(&shortcut_resource_initialized(path)?)
}

#[cfg(not(windows))]
fn shortcut_icon(_path: &Path) -> Option<String> {
    None
}

#[cfg(not(windows))]
fn shortcut_icon_initialized(_path: &Path) -> Option<String> {
    None
}

fn collect_shortcuts(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_shortcuts(&path, depth + 1, out);
        } else if file_type.is_file() && is_shortcut(&path) {
            out.push(path);
        }
    }
}

#[cfg(windows)]
fn apps_folder_target(parsed: &str) -> Option<String> {
    let parsed = parsed.trim();
    if parsed.is_empty() || parsed.starts_with("::{") {
        return None;
    }
    if parsed.to_ascii_lowercase().starts_with("shell:") {
        return Some(parsed.to_string());
    }

    let looks_like_path = parsed.starts_with(r"\\")
        || parsed.starts_with('/')
        || parsed.as_bytes().get(1) == Some(&b':');
    if looks_like_path {
        let path = PathBuf::from(parsed);
        if !path.is_file() || !has_extension(&path, &["exe", "lnk", "com", "bat", "cmd"]) {
            return None;
        }
        let file_name = path.file_name().and_then(|name| name.to_str())?;
        if should_skip_shortcut(file_name) {
            return None;
        }
        return Some(displayable_path(&path));
    }

    Some(format!(r"shell:AppsFolder\{parsed}"))
}

#[cfg(windows)]
unsafe fn shell_display_name(
    item: &windows::Win32::UI::Shell::IShellItem,
    kind: windows::Win32::UI::Shell::SIGDN,
) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;

    let value = unsafe { item.GetDisplayName(kind) }.ok()?;
    if value.is_null() {
        return None;
    }
    let text = unsafe { value.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(value.as_ptr() as *const _)) };
    text
}

#[cfg(windows)]
fn scan_apps_folder() -> Vec<IndexedApp> {
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
        KF_FLAG_DEFAULT, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
        SIGDN_PARENTRELATIVEPARSING,
    };

    let Some(_com) = ComApartment::initialize() else {
        return Vec::new();
    };

    let result = (|| -> windows::core::Result<Vec<IndexedApp>> {
        let root: IShellItem =
            unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }?;
        let enumerator: IEnumShellItems = unsafe {
            root.BindToHandler(
                None::<&windows::Win32::System::Com::IBindCtx>,
                &BHID_EnumItems,
            )
        }?;
        let mut apps = Vec::new();
        let mut seen = HashSet::new();

        loop {
            let mut next = [None];
            let mut fetched = 0;
            if unsafe { enumerator.Next(&mut next, Some(&mut fetched)) }.is_err() || fetched == 0 {
                break;
            }
            let Some(item) = next[0].take() else {
                continue;
            };
            let Some(name) = (unsafe { shell_display_name(&item, SIGDN_NORMALDISPLAY) }) else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() || should_skip_shortcut(name) {
                continue;
            }
            let parsed = unsafe { shell_display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING) }
                .or_else(|| unsafe { shell_display_name(&item, SIGDN_PARENTRELATIVEPARSING) });
            let Some(path) = parsed.as_deref().and_then(apps_folder_target) else {
                continue;
            };
            if !seen.insert(path.to_lowercase()) {
                continue;
            }
            apps.push(IndexedApp {
                id: shortcut_id(Path::new(&path)),
                name: name.to_string(),
                path,
                source: "apps-folder".into(),
                keywords: Vec::new(),
                icon: None,
            });
        }
        Ok(apps)
    })();

    result.unwrap_or_default()
}

#[cfg(not(windows))]
fn scan_apps_folder() -> Vec<IndexedApp> {
    Vec::new()
}

fn scan_roots(roots: &[(PathBuf, &'static str)]) -> Vec<IndexedApp> {
    let mut by_name: HashMap<String, IndexedApp> = HashMap::new();
    for (root, source) in roots {
        let mut shortcuts = Vec::new();
        collect_shortcuts(root, 0, &mut shortcuts);
        for path in shortcuts {
            let Some(stem) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            let name = stem.trim();
            if name.is_empty() || should_skip_shortcut(name) {
                continue;
            }
            let dedupe_key = name.to_lowercase();
            let candidate = IndexedApp {
                id: shortcut_id(&path),
                name: name.to_string(),
                path: path.to_string_lossy().to_string(),
                source: (*source).to_string(),
                keywords: keywords_for(root, &path),
                icon: None,
            };
            let replace = by_name.get(&dedupe_key).is_none_or(|existing| {
                source_rank(&candidate.source) < source_rank(&existing.source)
            });
            if replace {
                by_name.insert(dedupe_key, candidate);
            }
        }
    }
    let mut apps: Vec<IndexedApp> = by_name.into_values().collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

fn to_launcher_app(app: IndexedApp, prefs: &LauncherPrefs) -> LauncherApp {
    let usage = prefs.usage.get(&app.id).cloned().unwrap_or_default();
    LauncherApp {
        pinned: prefs.pinned.contains(&app.id),
        last_used_at: (usage.last_used_at > 0).then_some(usage.last_used_at),
        use_count: usage.use_count,
        id: app.id,
        name: app.name,
        path: app.path,
        source: app.source,
        keywords: app.keywords,
        icon: app.icon,
    }
}

fn merge_apps(indexed: Vec<IndexedApp>, prefs: &LauncherPrefs) -> Vec<LauncherApp> {
    with_manual_apps(indexed, prefs)
        .into_iter()
        .map(|app| to_launcher_app(app, prefs))
        .collect()
}

/// 索引和偏好分别变更。固定、启动或手动添加应用时复用已解码的系统索引。
pub struct CatalogState(Mutex<CachedCatalog>);

impl Default for CatalogState {
    fn default() -> Self {
        Self(Mutex::new(CachedCatalog {
            revision: now_ms().max(1),
            ..CachedCatalog::default()
        }))
    }
}

#[derive(Default)]
struct CachedCatalog {
    index: Option<AppCache>,
    index_stamp: Option<(SystemTime, u64)>,
    prefs_stamp: Option<(SystemTime, u64)>,
    revision: u64,
    warning: Option<String>,
}

fn file_stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn fresh(scanned_at: u64) -> bool {
    now_ms().saturating_sub(scanned_at) < CACHE_MAX_AGE_MS
}

fn catalog_scan_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn populate_scanned_icons(apps: &mut [IndexedApp]) {
    #[cfg(windows)]
    {
        let com = ComApartment::initialize();
        for app in apps {
            if app.icon.is_some() {
                continue;
            }
            let path = Path::new(&app.path);
            if app.source == "apps-folder" {
                let lower = app.path.to_ascii_lowercase();
                if !lower.starts_with("shell:") && path.is_file() {
                    app.icon = file_icon(path);
                }
            } else if com.is_some() {
                app.icon = shortcut_icon_initialized(path);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = apps;
}

fn read_index(path: &Path, force: bool) -> (AppCache, bool, Option<String>, bool) {
    if !force {
        if let Some(cache) = load_cache_from(path) {
            let stale = !fresh(cache.scanned_at);
            return (cache, true, None, stale);
        }
    }
    let roots = start_menu_roots();
    let mut apps = scan_roots(&roots);
    apps.extend(scan_apps_folder());
    let mut merged = merge_scanned_apps(apps);
    populate_scanned_icons(&mut merged);
    let cache = AppCache {
        version: CACHE_VERSION,
        scanned_at: now_ms(),
        apps: merged,
    };
    let warning = if let Err(e) = save_cache_to(path, &cache) {
        eprintln!("[Kitova] {e}");
        Some("应用索引写入失败，本次结果仍可使用".into())
    } else if roots.is_empty() && cache.apps.is_empty() {
        Some("没有找到 Windows 应用目录".into())
    } else {
        None
    };
    (cache, false, warning, false)
}

// 读取图标不需要等待 Shell 扫描。只保留当前索引和手动应用引用的图标。
#[derive(Default)]
pub struct LauncherIcons {
    map: std::sync::RwLock<HashMap<String, Vec<u8>>>,
    hydrated: std::sync::atomic::AtomicBool,
    hydrate_lock: Mutex<()>,
}

const ICON_URL_PREFIX: &str = "http://launcher-icon.localhost/";

impl LauncherIcons {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.map
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn is_hydrated(&self) -> bool {
        self.hydrated.load(std::sync::atomic::Ordering::Acquire)
    }

    fn replace_live(&self, new_icons: HashMap<String, Vec<u8>>, live: &HashSet<&str>) {
        let mut icons = self.map.write().unwrap_or_else(|e| e.into_inner());
        icons.extend(new_icons);
        icons.retain(|key, _| live.contains(key.as_str()));
        self.hydrated
            .store(true, std::sync::atomic::Ordering::Release);
    }

    fn hydrate_from_paths(&self, index_path: &Path, prefs_path: &Path) {
        if self.is_hydrated() {
            return;
        }
        let _guard = self.hydrate_lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_hydrated() {
            return;
        }

        let mut loaded = HashMap::new();
        if let Some(cache) = load_cache_from(index_path) {
            for entry in &cache.apps {
                if let Some(data) = entry.icon.as_deref() {
                    let _ = icon_url(data, &mut loaded);
                }
            }
        }
        let prefs = load_prefs_from(prefs_path);
        for entry in &prefs.manual_apps {
            if let Some(data) = entry.icon.as_deref() {
                let _ = icon_url(data, &mut loaded);
            }
        }

        let mut icons = self.map.write().unwrap_or_else(|e| e.into_inner());
        icons.extend(loaded);
        self.hydrated
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

fn icon_url(data: &str, icons: &mut HashMap<String, Vec<u8>>) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.strip_prefix("data:image/png;base64,")?)
        .ok()?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let key = format!("{:x}", Sha256::digest(&bytes));
    let url = format!("{ICON_URL_PREFIX}{key}");
    icons.entry(key).or_insert(bytes);
    Some(url)
}

fn icon_request_allowed(label: &str, host: Option<&str>) -> bool {
    matches!(label, "main" | "quick") && host == Some("localhost")
}

pub fn serve_icon<R: Runtime>(
    ctx: tauri::UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::Response;
    let response = Response::builder();
    if !icon_request_allowed(ctx.webview_label(), request.uri().host()) {
        return response.status(403).body(Vec::new()).unwrap();
    }
    let key = request.uri().path().trim_start_matches('/');
    let icons = ctx.app_handle().state::<LauncherIcons>();
    let bytes = icons.get(key).or_else(|| {
        if icons.is_hydrated() {
            return None;
        }
        let Ok(index_path) = cache_file(ctx.app_handle()) else {
            return None;
        };
        let Ok(prefs_path) = prefs_file(ctx.app_handle()) else {
            return None;
        };
        icons.hydrate_from_paths(&index_path, &prefs_path);
        icons.get(key)
    });
    match bytes {
        Some(png) => response
            .header("Content-Type", "image/png")
            .header("Cache-Control", "private, max-age=31536000, immutable")
            .body(png)
            .unwrap(),
        None => response.status(404).body(Vec::new()).unwrap(),
    }
}

fn catalog_snapshot<R: Runtime>(
    app: &AppHandle<R>,
    force: bool,
    known: Option<u64>,
) -> Result<Option<LauncherAppsResponse>, String> {
    let _scan_guard = catalog_scan_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let state = app.state::<CatalogState>();
    let index_path = cache_file(app)?;
    let prefs_path = prefs_file(app)?;
    let prefs_stamp = file_stamp(&prefs_path);
    let index_stamp = file_stamp(&index_path);
    let (reuse_index, cached_index, cached_warning, changed) = {
        let current = state.0.lock().unwrap_or_else(|e| e.into_inner());
        let reuse_index = !force
            && current.index_stamp == index_stamp
            && current
                .index
                .as_ref()
                .is_some_and(|cache| fresh(cache.scanned_at));
        let changed = !reuse_index || current.prefs_stamp != prefs_stamp;
        if !changed && known == Some(current.revision) {
            return Ok(None);
        }
        (
            reuse_index,
            current.index.clone(),
            current.warning.clone(),
            changed,
        )
    };

    let mut new_icons = HashMap::new();
    let mut stale_cache = false;
    let (index, from_cache, warning, loaded_index_stamp) = if reuse_index {
        (
            cached_index.expect("fresh reusable index checked above"),
            true,
            cached_warning,
            index_stamp,
        )
    } else {
        let (mut index, cached, warning, stale) = read_index(&index_path, force);
        stale_cache = stale;
        for entry in &mut index.apps {
            entry.icon = entry
                .icon
                .take()
                .and_then(|data| icon_url(&data, &mut new_icons));
        }
        let loaded_index_stamp = if cached {
            index_stamp
        } else {
            file_stamp(&index_path)
        };
        (index, cached, warning, loaded_index_stamp)
    };
    let mut prefs = load_prefs_from(&prefs_path);
    for entry in &mut prefs.manual_apps {
        entry.icon = entry
            .icon
            .take()
            .and_then(|data| icon_url(&data, &mut new_icons));
    }
    let apps = merge_apps(index.apps.clone(), &prefs);
    if changed {
        let live: HashSet<&str> = apps
            .iter()
            .filter_map(|app| app.icon.as_deref()?.strip_prefix(ICON_URL_PREFIX))
            .collect();
        app.state::<LauncherIcons>().replace_live(new_icons, &live);
    }
    let scanned_at = index.scanned_at;
    let (revision, warning) = {
        let mut current = state.0.lock().unwrap_or_else(|e| e.into_inner());
        current.index = Some(index);
        current.index_stamp = loaded_index_stamp;
        current.prefs_stamp = prefs_stamp;
        current.warning = warning;
        if changed {
            current.revision = current.revision.wrapping_add(1);
        }
        (current.revision, current.warning.clone())
    };
    if stale_cache && !force {
        static BG_REFRESH: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if BG_REFRESH
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
        {
            let bg_app = app.clone();
            std::thread::spawn(move || {
                let _ = catalog_snapshot(&bg_app, true, None);
                BG_REFRESH.store(false, std::sync::atomic::Ordering::Release);
            });
        }
    }
    Ok(Some(LauncherAppsResponse {
        revision,
        apps,
        pinned: prefs.pinned,
        scanned_at,
        from_cache,
        warning,
    }))
}

/// 启动后后台预热索引；失败只记日志，不影响宿主启动。
pub fn warm_cache<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        if let Err(e) = catalog_snapshot(&app, false, None) {
            eprintln!("[Kitova] 启动器应用索引预热失败: {e}");
        }
    });
}

/// `--minimized` 静默启动时仅从已有磁盘缓存水合图标，不触发开始菜单 / AppsFolder 扫描。
pub fn warm_icons_from_disk<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        let (Ok(index_path), Ok(prefs_path)) = (cache_file(&app), prefs_file(&app)) else {
            return;
        };
        app.state::<LauncherIcons>()
            .hydrate_from_paths(&index_path, &prefs_path);
    });
}

#[cfg(windows)]
fn shell_open(path: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let operation: Vec<u16> = "open\0".encode_utf16().collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err(format!(
            "Windows 无法打开「{}」（ShellExecute 错误码 {}）",
            path, result as isize
        ))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn shell_open(_path: &str) -> Result<(), String> {
    Err("应用启动目前仅支持 Windows".into())
}

fn find_cached_app<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<IndexedApp, String> {
    let prefs = load_prefs_from(&prefs_file(app)?);
    if let Some(manual) = prefs.manual_apps.into_iter().find(|entry| entry.id == id) {
        return Ok(manual_app_to_indexed(&manual));
    }

    let path = cache_file(app)?;
    let state = app.state::<CatalogState>();
    let find = |index: &AppCache| {
        index
            .apps
            .iter()
            .find(|entry| entry.id == id)
            .cloned()
            .ok_or_else(|| "应用已从系统列表中移除，请重新扫描".to_string())
    };
    {
        let current = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = current
            .index
            .as_ref()
            .filter(|_| current.index_stamp == file_stamp(&path))
        {
            return find(index);
        }
    }
    // 冷启动时也允许直接启动已有的磁盘索引项。
    if let Some(cache) = load_cache_from(&path) {
        return find(&cache);
    }
    catalog_snapshot(app, false, None)?;
    let current = state.0.lock().unwrap_or_else(|e| e.into_inner());
    find(
        current
            .index
            .as_ref()
            .expect("catalog_snapshot loaded index"),
    )
}

#[tauri::command]
pub async fn launcher_apps(
    app: AppHandle,
    force_refresh: bool,
    known_revision: Option<u64>,
) -> Result<Option<LauncherAppsResponse>, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        catalog_snapshot(&handle, force_refresh, known_revision)
    })
    .await
    .map_err(|e| format!("读取应用列表失败: {e}"))?
}

#[tauri::command]
pub async fn launcher_launch_app(app: AppHandle, id: String) -> Result<String, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target = find_cached_app(&handle, &id)?;
        if target.source != "apps-folder" {
            let path = PathBuf::from(&target.path);
            if !path.is_file() {
                return Err(format!("应用文件已失效：{}", target.name));
            }
        }
        shell_open(&target.path)?;

        if let Err(e) = update_prefs(&handle, |prefs| {
            let usage = prefs.usage.entry(id.clone()).or_default();
            usage.last_used_at = now_ms();
            usage.use_count = usage.use_count.saturating_add(1);
        }) {
            // 应用已经启动，记录最近使用失败不该反过来报告启动失败。
            eprintln!("[Kitova] 记录应用最近使用失败: {e}");
        }
        Ok(format!("已打开：{}", target.name))
    })
    .await
    .map_err(|e| format!("启动应用失败: {e}"))?
}

#[cfg(windows)]
#[tauri::command]
pub async fn launcher_pick_app() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        Ok(rfd::FileDialog::new()
            .set_title("选择要添加到快捷面板的应用")
            .add_filter("Windows 应用", &["exe", "lnk"])
            .pick_file()
            .map(|path| displayable_path(&path)))
    })
    .await
    .map_err(|e| format!("打开文件选择器失败: {e}"))?
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn launcher_pick_app() -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub async fn launcher_add_app(
    app: AppHandle,
    name: Option<String>,
    path: String,
) -> Result<LauncherApp, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let manual = manual_app_from_input(name.as_deref(), &path)?;
        if let Some(cache) = load_cache_from(&cache_file(&handle)?) {
            if cache
                .apps
                .iter()
                .any(|entry| entry.path.eq_ignore_ascii_case(&manual.path))
            {
                return Err("该应用已经在快捷面板中".into());
            }
        }
        let added =
            update_prefs(&handle, |prefs| {
                if prefs.manual_apps.iter().any(|entry| {
                    entry.id == manual.id || entry.path.eq_ignore_ascii_case(&manual.path)
                }) {
                    return false;
                }
                prefs.manual_apps.push(manual.clone());
                true
            })?;
        if !added {
            return Err("该应用已经手动添加过".to_string());
        }
        let prefs = load_prefs_from(&prefs_file(&handle)?);
        Ok(to_launcher_app(manual_app_to_indexed(&manual), &prefs))
    })
    .await
    .map_err(|e| format!("添加应用失败: {e}"))?
}

#[tauri::command]
pub async fn launcher_remove_manual_app(app: AppHandle, id: String) -> Result<bool, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let removed = update_prefs(&handle, |prefs| {
            let before = prefs.manual_apps.len();
            prefs.manual_apps.retain(|entry| entry.id != id);
            if prefs.manual_apps.len() == before {
                return false;
            }
            prefs.pinned.retain(|entry| entry != &id);
            prefs.usage.remove(&id);
            true
        })?;
        if removed {
            Ok(true)
        } else {
            Err("只能移除手动添加的应用".to_string())
        }
    })
    .await
    .map_err(|e| format!("移除应用失败: {e}"))?
}

#[tauri::command]
pub async fn launcher_set_app_pinned(
    app: AppHandle,
    id: String,
    pinned: bool,
) -> Result<bool, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _target = find_cached_app(&handle, &id)?;
        update_prefs(&handle, |prefs| {
            set_pinned_id(prefs, &id, pinned);
        })?;
        Ok(pinned)
    })
    .await
    .map_err(|e| format!("更新固定状态失败: {e}"))?
}

/// 固定或取消固定任意启动项；应用 ID 会校验索引，Kitova 功能保存插件键。
#[tauri::command]
pub async fn launcher_set_pinned(app: AppHandle, id: String, pinned: bool) -> Result<bool, String> {
    if id.trim().is_empty() {
        return Err("固定项 ID 不能为空".into());
    }
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if id.starts_with("app:") {
            let _target = find_cached_app(&handle, &id)?;
        } else if !id.starts_with("plugin:") {
            return Err("不支持的启动项 ID".into());
        }
        update_prefs(&handle, |prefs| {
            set_pinned_id(prefs, &id, pinned);
        })?;
        Ok(pinned)
    })
    .await
    .map_err(|e| format!("更新固定状态失败: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kitova-launcher-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn icon_urls_are_content_addressed_and_host_only() {
        let mut icons = HashMap::new();
        let data = "data:image/png;base64,iVBORw0KGgo=";
        let url = icon_url(data, &mut icons).unwrap();
        assert_eq!(icon_url(data, &mut icons).as_ref(), Some(&url));
        assert_eq!(icons.len(), 1);
        assert!(icons.contains_key(url.strip_prefix(ICON_URL_PREFIX).unwrap()));
        assert!(icon_url("data:text/html;base64,QQ==", &mut icons).is_none());
        assert!(icon_request_allowed("quick", Some("localhost")));
        assert!(icon_request_allowed("main", Some("localhost")));
        assert!(!icon_request_allowed("plugin-demo", Some("localhost")));
        assert!(!icon_request_allowed("main", Some("example.com")));
    }

    #[test]
    fn scans_nested_shortcuts_and_filters_noise() {
        let root = temp_dir("scan");
        let nested = root.join("Developer").join("Editors");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("微信.lnk"), b"stub").unwrap();
        fs::write(nested.join("Visual Studio Code.lnk"), b"stub").unwrap();
        fs::write(root.join("Uninstall Tool.lnk"), b"stub").unwrap();
        fs::write(root.join("README.lnk"), b"stub").unwrap();
        fs::write(root.join("not-a-shortcut.exe"), b"stub").unwrap();

        let apps = scan_roots(&[(root.clone(), "user")]);
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, vec!["Visual Studio Code", "微信"]);
        assert!(apps[0].keywords.iter().any(|word| word == "Developer"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn user_shortcut_wins_when_name_is_duplicated() {
        let user = temp_dir("dedupe-user");
        let common = temp_dir("dedupe-common");
        fs::write(user.join("Same App.lnk"), b"user").unwrap();
        fs::write(common.join("Same App.lnk"), b"common").unwrap();

        let apps = scan_roots(&[(common.clone(), "common"), (user.clone(), "user")]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].source, "user");

        let _ = fs::remove_dir_all(user);
        let _ = fs::remove_dir_all(common);
    }

    #[test]
    fn shortcut_id_is_stable_and_case_insensitive() {
        let a = shortcut_id(Path::new(r"C:\Menu\Example.lnk"));
        let b = shortcut_id(Path::new(r"c:\menu\example.LNK"));
        assert_eq!(a, b);
        assert!(a.starts_with("app:"));
    }

    #[test]
    fn apps_folder_wins_only_after_start_menu_shortcuts() {
        let app = |name: &str, source: &str| IndexedApp {
            id: shortcut_id(Path::new(&format!("{source}:{name}"))),
            name: name.into(),
            path: format!("{source}:{name}"),
            source: source.into(),
            keywords: Vec::new(),
            icon: None,
        };
        let merged = merge_scanned_apps(vec![
            app("ChatGPT", "apps-folder"),
            app("Visual Studio Code", "apps-folder"),
            app("Visual Studio Code", "common"),
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!(
            merged
                .iter()
                .find(|entry| entry.name == "Visual Studio Code")
                .unwrap()
                .source,
            "common"
        );
        assert_eq!(
            merged
                .iter()
                .find(|entry| entry.name == "ChatGPT")
                .unwrap()
                .source,
            "apps-folder"
        );
    }

    #[test]
    fn manual_app_input_validates_and_derives_name() {
        let root = temp_dir("manual-app");
        let exe = root.join("Trae CN.exe");
        fs::write(&exe, b"stub").unwrap();

        let app = manual_app_from_input(None, exe.to_str().unwrap()).unwrap();
        assert_eq!(app.name, "Trae CN");
        assert!(Path::new(&app.path).is_absolute());
        assert!(app.id.starts_with("app:"));
        assert!(app.keywords.iter().any(|word| word == "手动添加"));

        let named = manual_app_from_input(Some("Trae 国内版"), exe.to_str().unwrap()).unwrap();
        assert_eq!(named.name, "Trae 国内版");

        let text = root.join("notes.txt");
        fs::write(&text, b"no").unwrap();
        assert!(manual_app_from_input(None, text.to_str().unwrap()).is_err());
        assert!(manual_app_from_input(None, "Trae CN.exe").is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn manual_apps_survive_catalog_merge() {
        let root = temp_dir("manual-roundtrip");
        let path = root.join("launcher.json");
        let manual = ManualApp {
            id: "app:manual".into(),
            name: "Trae CN".into(),
            path: r"C:\Programs\Trae CN.exe".into(),
            keywords: vec!["手动添加".into()],
            icon: None,
        };
        let mut prefs = LauncherPrefs::default();
        prefs.manual_apps.push(manual);
        save_prefs_to(&path, &prefs).unwrap();
        let loaded = load_prefs_from(&path);
        let merged = merge_apps(Vec::new(), &loaded);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].source, "manual");
        assert_eq!(merged[0].name, "Trae CN");

        let merged_again = merge_apps(Vec::new(), &loaded);
        assert_eq!(merged_again.len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn apps_folder_target_keeps_aumids_launchable() {
        let target = apps_folder_target("OpenAI.Codex_2p2nqsd0c76g0!App").unwrap();
        assert_eq!(target, r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "读取当前 Windows 用户的 Shell AppsFolder"]
    fn apps_folder_smoke_scan_returns_entries() {
        let apps = scan_apps_folder();
        assert!(!apps.is_empty(), "Windows AppsFolder 没有返回任何应用");
        assert!(apps.iter().all(|app| app.source == "apps-folder"));
    }

    #[test]
    fn cache_and_preferences_roundtrip() {
        let root = temp_dir("roundtrip");
        let cache_path = root.join("launcher-apps.json");
        let prefs_path = root.join("launcher.json");
        let app = IndexedApp {
            id: "app:123".into(),
            name: "Example".into(),
            path: r"C:\Menu\Example.lnk".into(),
            source: "user".into(),
            keywords: vec!["Menu".into()],
            icon: None,
        };
        let cache = AppCache {
            version: CACHE_VERSION,
            scanned_at: 42,
            apps: vec![app.clone()],
        };
        save_cache_to(&cache_path, &cache).unwrap();
        assert_eq!(
            load_cache_from(&cache_path).unwrap().apps[0].name,
            "Example"
        );

        let mut prefs = LauncherPrefs::default();
        prefs.pinned.push(app.id.clone());
        prefs.usage.insert(
            app.id.clone(),
            AppUsage {
                last_used_at: 100,
                use_count: 2,
            },
        );
        save_prefs_to(&prefs_path, &prefs).unwrap();
        let merged = merge_apps(vec![app], &load_prefs_from(&prefs_path));
        assert!(merged[0].pinned);
        assert_eq!(merged[0].last_used_at, Some(100));
        assert_eq!(merged[0].use_count, 2);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pin_state_can_hold_apps_and_features() {
        let mut prefs = LauncherPrefs::default();
        set_pinned_id(&mut prefs, "app:123", true);
        set_pinned_id(&mut prefs, "plugin:system:json", true);
        set_pinned_id(&mut prefs, "app:123", true);
        assert_eq!(prefs.pinned, vec!["app:123", "plugin:system:json"]);

        set_pinned_id(&mut prefs, "app:123", false);
        assert_eq!(prefs.pinned, vec!["plugin:system:json"]);
    }

    #[test]
    fn invalid_cache_version_is_ignored() {
        let root = temp_dir("cache-version");
        let path = root.join("launcher-apps.json");
        fs::write(
            &path,
            r#"{"version":999,"scannedAt":1,"apps":[{"id":"x","name":"x","path":"x","source":"user"}]}"#,
        )
        .unwrap();
        assert!(load_cache_from(&path).is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn cache_freshness_handles_future_timestamps() {
        let now = now_ms();
        assert_eq!(now.saturating_sub(now + 1000), 0);
        let duration = Duration::from_millis(CACHE_MAX_AGE_MS);
        assert!(duration.as_secs() >= 600);
    }

    #[test]
    fn catalog_state_starts_with_nonzero_revision() {
        let state = CatalogState::default();
        let current = state.0.lock().unwrap();
        assert!(current.revision >= 1);
    }

    #[test]
    fn launcher_icons_hydrate_from_disk_and_replace_live() {
        let root = temp_dir("icons-hydrate");
        let index_path = root.join("launcher-apps.json");
        let prefs_path = root.join("launcher.json");

        let index_png = "data:image/png;base64,iVBORw0KGgo=";
        let manual_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==";

        let mut expected = HashMap::new();
        let index_key = icon_url(index_png, &mut expected)
            .unwrap()
            .strip_prefix(ICON_URL_PREFIX)
            .unwrap()
            .to_string();
        let manual_key = icon_url(manual_png, &mut expected)
            .unwrap()
            .strip_prefix(ICON_URL_PREFIX)
            .unwrap()
            .to_string();

        let cache = AppCache {
            version: CACHE_VERSION,
            scanned_at: now_ms(),
            apps: vec![IndexedApp {
                id: "app:index".into(),
                name: "Indexed".into(),
                path: r"C:\Indexed.exe".into(),
                source: "user".into(),
                keywords: Vec::new(),
                icon: Some(index_png.into()),
            }],
        };
        save_cache_to(&index_path, &cache).unwrap();

        let mut prefs = LauncherPrefs::default();
        prefs.manual_apps.push(ManualApp {
            id: "app:manual".into(),
            name: "Manual".into(),
            path: r"C:\Manual.exe".into(),
            keywords: Vec::new(),
            icon: Some(manual_png.into()),
        });
        save_prefs_to(&prefs_path, &prefs).unwrap();

        let icons = LauncherIcons::default();
        assert!(!icons.is_hydrated());

        icons.hydrate_from_paths(&index_path, &prefs_path);
        assert!(icons.is_hydrated());
        assert_eq!(icons.get(&index_key), expected.get(&index_key).cloned());
        assert_eq!(icons.get(&manual_key), expected.get(&manual_key).cloned());

        // 二次调用保持幂等：即使删除磁盘文件也不会清空或重读
        let _ = fs::remove_file(&index_path);
        icons.hydrate_from_paths(&index_path, &prefs_path);
        assert!(icons.get(&index_key).is_some());

        // replace_live 只保留 live 集合中的图标
        let mut live = HashSet::new();
        live.insert(manual_key.as_str());
        icons.replace_live(HashMap::new(), &live);
        assert!(icons.get(&index_key).is_none());
        assert!(icons.get(&manual_key).is_some());

        let _ = fs::remove_dir_all(root);
    }
}
