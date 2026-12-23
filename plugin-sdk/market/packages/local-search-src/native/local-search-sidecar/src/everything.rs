//! Everything SDK 的窄 FFI 封装。
//!
//! SDK 的搜索状态是进程级全局状态，因此所有调用都通过同一个互斥锁串行化。
//! 本模块只负责加载 DLL、配置查询和读取结果；查询语义与排序放在 `search.rs`。

use libloading::{Library, Symbol};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const REQUEST_FILE_NAME: u32 = 0x0000_0001;
const REQUEST_PATH: u32 = 0x0000_0002;
const REQUEST_EXTENSION: u32 = 0x0000_0008;
const SORT_NAME_ASCENDING: u32 = 1;
const SDK_API_VERSION: u32 = 2;

type SetSearch = unsafe extern "system" fn(*const u16);
type SetBool = unsafe extern "system" fn(i32);
type SetU32 = unsafe extern "system" fn(u32);
type Query = unsafe extern "system" fn(i32) -> i32;
type GetU32 = unsafe extern "system" fn() -> u32;
type GetResultString = unsafe extern "system" fn(u32) -> *const u16;
type GetBool = unsafe extern "system" fn() -> i32;

pub struct EverythingApi {
    _library: Library,
    reset: unsafe extern "system" fn(),
    set_search: SetSearch,
    set_match_path: SetBool,
    set_match_case: SetBool,
    set_match_whole_word: SetBool,
    set_regex: SetBool,
    set_max: SetU32,
    set_sort: SetU32,
    set_request_flags: SetU32,
    query: Query,
    get_last_error: GetU32,
    get_tot_results: GetU32,
    get_num_results: GetU32,
    get_result_file_name: GetResultString,
    get_result_path: GetResultString,
    is_db_loaded: GetBool,
    is_admin: GetBool,
    get_major_version: GetU32,
    get_minor_version: GetU32,
    get_revision: GetU32,
    get_build_number: GetU32,
}

impl EverythingApi {
    fn load() -> Result<Self, String> {
        let dll = sdk_path()?;
        let library = unsafe { Library::new(&dll) }
            .map_err(|error| format!("加载 Everything SDK 失败（{}）：{error}", dll.display()))?;

        unsafe fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
            let symbol: Symbol<'_, T> = library.get(name).map_err(|error| {
                format!(
                    "Everything SDK 缺少接口 {}：{error}",
                    String::from_utf8_lossy(name)
                )
            })?;
            Ok(*symbol)
        }

        Ok(Self {
            reset: unsafe { symbol(&library, b"Everything_Reset\0")? },
            set_search: unsafe { symbol(&library, b"Everything_SetSearchW\0")? },
            set_match_path: unsafe { symbol(&library, b"Everything_SetMatchPath\0")? },
            set_match_case: unsafe { symbol(&library, b"Everything_SetMatchCase\0")? },
            set_match_whole_word: unsafe { symbol(&library, b"Everything_SetMatchWholeWord\0")? },
            set_regex: unsafe { symbol(&library, b"Everything_SetRegex\0")? },
            set_max: unsafe { symbol(&library, b"Everything_SetMax\0")? },
            set_sort: unsafe { symbol(&library, b"Everything_SetSort\0")? },
            set_request_flags: unsafe { symbol(&library, b"Everything_SetRequestFlags\0")? },
            query: unsafe { symbol(&library, b"Everything_QueryW\0")? },
            get_last_error: unsafe { symbol(&library, b"Everything_GetLastError\0")? },
            get_tot_results: unsafe { symbol(&library, b"Everything_GetTotResults\0")? },
            get_num_results: unsafe { symbol(&library, b"Everything_GetNumResults\0")? },
            get_result_file_name: unsafe { symbol(&library, b"Everything_GetResultFileNameW\0")? },
            get_result_path: unsafe { symbol(&library, b"Everything_GetResultPathW\0")? },
            is_db_loaded: unsafe { symbol(&library, b"Everything_IsDBLoaded\0")? },
            is_admin: unsafe { symbol(&library, b"Everything_IsAdmin\0")? },
            get_major_version: unsafe { symbol(&library, b"Everything_GetMajorVersion\0")? },
            get_minor_version: unsafe { symbol(&library, b"Everything_GetMinorVersion\0")? },
            get_revision: unsafe { symbol(&library, b"Everything_GetRevision\0")? },
            get_build_number: unsafe { symbol(&library, b"Everything_GetBuildNumber\0")? },
            _library: library,
        })
    }

    pub fn reset(&self) {
        unsafe { (self.reset)() };
    }

    pub fn configure(&self, search: &str, match_path: bool, max_results: u32) {
        let wide = to_wide(search);
        unsafe {
            (self.set_search)(wide.as_ptr());
            (self.set_match_path)(i32::from(match_path));
            (self.set_match_case)(0);
            (self.set_match_whole_word)(0);
            (self.set_regex)(0);
            (self.set_max)(max_results);
            (self.set_sort)(SORT_NAME_ASCENDING);
            (self.set_request_flags)(REQUEST_FILE_NAME | REQUEST_PATH | REQUEST_EXTENSION);
        }
    }

    pub fn query(&self) -> bool {
        unsafe { (self.query)(1) != 0 }
    }

    pub fn last_error(&self) -> u32 {
        unsafe { (self.get_last_error)() }
    }

    pub fn total_results(&self) -> u32 {
        unsafe { (self.get_tot_results)() }
    }

    pub fn result_count(&self) -> u32 {
        unsafe { (self.get_num_results)() }
    }

    pub fn result_file_name(&self, index: u32) -> Option<String> {
        result_string(unsafe { (self.get_result_file_name)(index) })
    }

    pub fn result_path(&self, index: u32) -> Option<String> {
        result_string(unsafe { (self.get_result_path)(index) })
    }

    pub fn db_loaded(&self) -> bool {
        unsafe { (self.is_db_loaded)() != 0 }
    }

    pub fn is_admin(&self) -> bool {
        unsafe { (self.is_admin)() != 0 }
    }

    pub fn version(&self) -> (u32, u32, u32, u32) {
        unsafe {
            (
                (self.get_major_version)(),
                (self.get_minor_version)(),
                (self.get_revision)(),
                (self.get_build_number)(),
            )
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EverythingError {
    SdkMissing(String),
    LockPoisoned(String),
    ClientUnavailable(String),
    DatabaseLoading(String),
    Sdk(String),
}

impl EverythingError {
    pub fn into_message(self) -> String {
        match self {
            Self::SdkMissing(message)
            | Self::LockPoisoned(message)
            | Self::ClientUnavailable(message)
            | Self::DatabaseLoading(message)
            | Self::Sdk(message) => message,
        }
    }
}

pub fn classify_query_error(
    code: u32,
    version: (u32, u32, u32, u32),
    db_loaded: bool,
) -> EverythingError {
    if code == 2 {
        if version.0 != 0 && !db_loaded {
            return EverythingError::DatabaseLoading(
                "Everything 客户端已连接，正在加载索引。".into(),
            );
        }
        return EverythingError::ClientUnavailable(sdk_error_message(code));
    }
    EverythingError::Sdk(sdk_error_message(code))
}

static API: OnceLock<Result<Mutex<EverythingApi>, String>> = OnceLock::new();

pub fn with_api<T>(
    operation: impl FnOnce(&EverythingApi) -> Result<T, EverythingError>,
) -> Result<T, EverythingError> {
    let api = API.get_or_init(|| EverythingApi::load().map(Mutex::new));
    match api {
        Ok(api) => {
            let guard = api
                .lock()
                .map_err(|_| EverythingError::LockPoisoned("Everything SDK 锁已中毒".into()))?;
            operation(&guard)
        }
        Err(error) => Err(EverythingError::SdkMissing(error.clone())),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EverythingHealth {
    pub state: String,
    pub installed: bool,
    pub client_path: Option<String>,
    pub sdk_loaded: bool,
    pub sdk_api_version: u32,
    pub client_version: Option<String>,
    pub db_loaded: bool,
    pub ipc_ready: bool,
    pub is_admin: Option<bool>,
    pub error_code: u32,
    pub message: String,
}

pub fn health() -> EverythingHealth {
    let client_path = crate::platform::find_client_path();
    let installed = client_path.is_some();
    let measured = with_api(|api| {
        let db_loaded = api.db_loaded();
        let error_code = api.last_error();
        let version = api.version();
        let is_admin = api.is_admin();
        Ok((db_loaded, error_code, version, is_admin))
    });

    match measured {
        Err(error) => EverythingHealth {
            state: "sdkMissing".into(),
            installed,
            client_path: client_path.map(|path| path.to_string_lossy().to_string()),
            sdk_loaded: false,
            sdk_api_version: SDK_API_VERSION,
            client_version: None,
            db_loaded: false,
            ipc_ready: false,
            is_admin: None,
            error_code: 0,
            message: error.into_message(),
        },
        Ok((db_loaded, error_code, version, is_admin)) => {
            let client_version = format_version(version);
            let (state, message) = if !installed {
                (
                    "notInstalled".into(),
                    "未检测到完整版 Everything。Lite 版不支持 SDK/IPC。".into(),
                )
            } else if db_loaded {
                ("ready".into(), "Everything 索引已就绪".into())
            } else if error_code == 2 || client_version.is_none() {
                (
                    "clientUnavailable".into(),
                    "Everything 客户端未运行、IPC 被禁用，或当前版本为 Lite 版。".into(),
                )
            } else {
                (
                    "databaseLoading".into(),
                    "Everything 客户端已连接，正在加载索引。".into(),
                )
            };

            EverythingHealth {
                state,
                installed,
                client_path: client_path.map(|path| path.to_string_lossy().to_string()),
                sdk_loaded: true,
                sdk_api_version: SDK_API_VERSION,
                client_version,
                db_loaded,
                ipc_ready: db_loaded,
                is_admin: Some(is_admin),
                error_code,
                message,
            }
        }
    }
}

pub fn sdk_error_message(code: u32) -> String {
    match code {
        0 => "Everything 查询成功".into(),
        1 => "Everything SDK 内存不足".into(),
        2 => "Everything 客户端未运行，或 IPC 不可用".into(),
        3 => "Everything SDK 无法注册 IPC 窗口".into(),
        4 => "Everything SDK 无法创建监听窗口".into(),
        5 => "Everything SDK 无法创建监听线程".into(),
        6 => "Everything SDK 返回了非法结果索引".into(),
        7 => "Everything SDK 调用顺序错误".into(),
        8 => "Everything SDK 请求数据无效".into(),
        9 => "Everything SDK 参数无效".into(),
        _ => format!("Everything SDK 未知错误：{code}"),
    }
}

fn sdk_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| format!("无法定位 sidecar：{error}"))?;
    let directory = exe.parent().ok_or("无法定位 sidecar 目录")?;
    let dll = directory.join("Everything64.dll");
    if !dll.is_file() {
        return Err(format!("缺少 Everything SDK：{}", dll.display()));
    }
    Ok(dll)
}

fn format_version(version: (u32, u32, u32, u32)) -> Option<String> {
    if version.0 == 0 {
        None
    } else {
        Some(format!(
            "{}.{}.{}.{}",
            version.0, version.1, version.2, version.3
        ))
    }
}

fn result_string(pointer: *const u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0usize;
    unsafe {
        while *pointer.add(length) != 0 {
            length += 1;
        }
        let slice = std::slice::from_raw_parts(pointer, length);
        Some(String::from_utf16_lossy(slice))
    }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_connected_version_only() {
        assert_eq!(format_version((0, 0, 0, 0)), None);
        assert_eq!(format_version((1, 5, 0, 1418)), Some("1.5.0.1418".into()));
    }

    #[test]
    fn maps_ipc_error() {
        assert!(sdk_error_message(2).contains("IPC"));
    }

    #[test]
    fn classifies_ipc_and_loading_errors() {
        assert!(matches!(
            classify_query_error(2, (0, 0, 0, 0), false),
            EverythingError::ClientUnavailable(_)
        ));
        assert!(matches!(
            classify_query_error(2, (1, 5, 0, 1418), false),
            EverythingError::DatabaseLoading(_)
        ));
        assert!(matches!(
            classify_query_error(1, (0, 0, 0, 0), false),
            EverythingError::Sdk(_)
        ));
    }
}
