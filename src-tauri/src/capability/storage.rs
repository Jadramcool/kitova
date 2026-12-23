//! 插件私有 KV 存储。
//!
//! 按插件身份自动隔离，落盘位置：
//! `%APPDATA%\<app_data_dir>\plugin-storage\<插件ID>\store.json`
//!
//! Windows 上落盘内容使用当前用户的 DPAPI 加密；文件名保留 `store.json`
//! 以兼容旧版本，但新文件的正文是二进制密文而不是 JSON 明文。

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime};

use super::PluginContext;
use crate::core::permission::Permission;
use crate::core::plugin::valid_plugin_id;

/// 单个插件的 KV 体积上限。
///
/// 存储是**整体覆盖写**、无配额时插件可以把任意大的 JSON（比如 base64 图片）
/// 堆进 appdata，用户既看不到也删不掉。1 MiB 足够放常规配置与少量文本。
const MAX_STORE_BYTES: usize = 1024 * 1024;
const STORE_MAGIC: &[u8] = b"WFD1\0";

fn storage_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[cfg(windows)]
fn with_blob<T>(
    bytes: &[u8],
    f: impl FnOnce(*const windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> T,
) -> T {
    let blob = windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    f(&blob)
}

#[cfg(windows)]
fn dpapi_entropy(plugin_id: &str) -> Vec<u8> {
    format!("kitova:plugin-storage:v1:{plugin_id}").into_bytes()
}

#[cfg(windows)]
fn protect_store_bytes(plugin_id: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let entropy = dpapi_entropy(plugin_id);
    let mut encrypted = CRYPT_INTEGER_BLOB::default();
    with_blob(plaintext, |input| {
        with_blob(&entropy, |entropy_blob| unsafe {
            CryptProtectData(
                input,
                windows::core::PCWSTR::null(),
                Some(entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut encrypted,
            )
        })
    })
    .map_err(|error| format!("DPAPI 加密插件存储失败: {error}"))?;

    let result =
        unsafe { std::slice::from_raw_parts(encrypted.pbData, encrypted.cbData as usize).to_vec() };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(encrypted.pbData as _)));
    }
    Ok(result)
}

#[cfg(windows)]
fn unprotect_store_bytes(plugin_id: &str, encrypted: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let entropy = dpapi_entropy(plugin_id);
    let mut plaintext = CRYPT_INTEGER_BLOB::default();
    with_blob(encrypted, |input| {
        with_blob(&entropy, |entropy_blob| unsafe {
            CryptUnprotectData(
                input,
                None,
                Some(entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut plaintext,
            )
        })
    })
    .map_err(|error| format!("DPAPI 解密插件存储失败: {error}"))?;

    let result =
        unsafe { std::slice::from_raw_parts(plaintext.pbData, plaintext.cbData as usize).to_vec() };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(plaintext.pbData as _)));
    }
    Ok(result)
}

#[cfg(not(windows))]
fn protect_store_bytes(_plugin_id: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    Ok(plaintext.to_vec())
}

#[cfg(not(windows))]
fn unprotect_store_bytes(_plugin_id: &str, encrypted: &[u8]) -> Result<Vec<u8>, String> {
    Ok(encrypted.to_vec())
}

fn encode_store_bytes(plugin_id: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(not(windows))]
    {
        return protect_store_bytes(plugin_id, plaintext);
    }

    #[cfg(windows)]
    {
        let encrypted = protect_store_bytes(plugin_id, plaintext)?;
        let mut encoded = Vec::with_capacity(STORE_MAGIC.len() + encrypted.len());
        encoded.extend_from_slice(STORE_MAGIC);
        encoded.extend_from_slice(&encrypted);
        Ok(encoded)
    }
}

fn decode_store_bytes(plugin_id: &str, raw: &[u8]) -> Result<(serde_json::Value, bool), String> {
    if let Some(encrypted) = raw.strip_prefix(STORE_MAGIC) {
        let plaintext = unprotect_store_bytes(plugin_id, encrypted)?;
        let value = serde_json::from_slice(&plaintext)
            .map_err(|error| format!("插件存储解密后不是有效 JSON: {error}"))?;
        return Ok((value, true));
    }

    let value = serde_json::from_slice(raw).map_err(|error| error.to_string())?;
    Ok((value, false))
}

#[cfg(test)]
fn migrate_plaintext_store(path: &std::path::Path, plugin_id: &str, value: &serde_json::Value) {
    let _guard = storage_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    migrate_plaintext_store_locked(path, plugin_id, value);
}

fn migrate_plaintext_store_locked(
    path: &std::path::Path,
    plugin_id: &str,
    value: &serde_json::Value,
) {
    let plaintext = match serde_json::to_vec(value) {
        Ok(plaintext) => plaintext,
        Err(error) => {
            eprintln!(
                "序列化旧插件存储失败，本次仍返回已读取数据 {}: {error}",
                path.display()
            );
            return;
        }
    };
    match encode_store_bytes(plugin_id, &plaintext) {
        Ok(protected) => {
            if let Err(error) = crate::store::atomic::write(path, protected) {
                eprintln!(
                    "迁移插件存储到 DPAPI 加密格式失败 {}: {error}",
                    path.display()
                );
            }
        }
        Err(error) => {
            eprintln!(
                "加密旧插件存储失败，本次仍返回已读取数据 {}: {error}",
                path.display()
            );
        }
    }
}

fn storage_file<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) -> Result<PathBuf, String> {
    Ok(storage_dir(app, plugin_id)?.join("store.json"))
}

fn storage_dir<R: Runtime>(app: &AppHandle<R>, plugin_id: &str) -> Result<PathBuf, String> {
    if !valid_plugin_id(plugin_id) {
        return Err(format!("非法插件 ID '{plugin_id}'"));
    }
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("plugin-storage")
        .join(plugin_id))
}

/// 删除插件的私有 KV 数据目录。卸载时仅在用户明确选择不保留数据时调用。
pub fn remove_plugin_data(app: &AppHandle, plugin_id: &str) -> Result<(), String> {
    let _guard = storage_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = storage_dir(app, plugin_id)?;
    remove_data_dir(&dir)
}

fn remove_data_dir(dir: &std::path::Path) -> Result<(), String> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("删除插件数据失败 {}: {e}", dir.display()))?;
    }
    Ok(())
}

fn load_from_path(
    path: &std::path::Path,
    plugin_id: &str,
) -> Result<Option<serde_json::Value>, String> {
    let _guard = storage_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read(path).map_err(|e| e.to_string())?;
    let (value, encrypted) = decode_store_bytes(plugin_id, &raw)?;

    // 旧版本以明文 JSON 落盘。读到后立即用 DPAPI 重写，避免继续保留认证信息。
    if !encrypted && cfg!(windows) {
        migrate_plaintext_store_locked(path, plugin_id, &value);
    }

    Ok(Some(value))
}

/// 后台原生 sidecar 自启时读取插件私有 KV 存储（调用方需先校验权限与授权状态）。
pub(crate) fn load_for_background<R: Runtime>(
    app: &AppHandle<R>,
    plugin_id: &str,
) -> Result<Option<serde_json::Value>, String> {
    let path = storage_file(app, plugin_id)?;
    load_from_path(&path, plugin_id)
}

/// 读取当前插件的 KV 存储（首次返回空对象）。需要 `storage` 权限。
pub fn load(ctx: &PluginContext) -> Result<serde_json::Value, String> {
    ctx.require(Permission::Storage)?;
    let path = storage_file(&ctx.app, &ctx.id)?;
    Ok(load_from_path(&path, &ctx.id)?.unwrap_or_else(|| serde_json::json!({})))
}

/// 保存当前插件的 KV 存储（整体覆盖写）。需要 `storage` 权限。
pub fn save(ctx: &PluginContext, data: serde_json::Value) -> Result<(), String> {
    ctx.require(Permission::Storage)?;
    let _guard = storage_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = storage_file(&ctx.app, &ctx.id)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let pretty = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    if pretty.len() > MAX_STORE_BYTES {
        return Err(format!(
            "存储体积 {} 字节，超过上限 {MAX_STORE_BYTES} 字节（请清理过期数据）",
            pretty.len()
        ));
    }
    let protected = encode_store_bytes(&ctx.id, pretty.as_bytes())?;
    // 原子写：KV 是整体覆盖，截断一次就等于插件数据全丢
    crate::store::atomic::write(&path, protected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_plugin_data_is_scoped_to_its_directory() {
        let root = std::env::temp_dir().join("kitova-test-plugin-storage-remove");
        let plugin_dir = root.join("hello");
        let sibling = root.join("keep-me");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&plugin_dir).unwrap();
        fs::create_dir_all(&sibling).unwrap();
        fs::write(plugin_dir.join("store.json"), b"{}").unwrap();
        fs::write(sibling.join("store.json"), b"{}").unwrap();

        remove_data_dir(&plugin_dir).unwrap();

        assert!(!plugin_dir.exists());
        assert!(sibling.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn encrypted_store_round_trips_and_hides_plaintext() {
        let plugin_id = "api-workbench-test";
        let value = serde_json::json!({
            "headers": [{
                "name": "Authorization",
                "value": "Bearer super-secret-token"
            }]
        });
        let plaintext = serde_json::to_vec(&value).unwrap();
        let encoded = encode_store_bytes(plugin_id, &plaintext).unwrap();

        assert!(encoded.starts_with(STORE_MAGIC));
        assert!(
            !encoded
                .windows(b"super-secret-token".len())
                .any(|window| window == b"super-secret-token"),
            "加密存储中不应出现 token 明文"
        );

        let (decoded, encrypted) = decode_store_bytes(plugin_id, &encoded).unwrap();
        assert!(encrypted);
        assert_eq!(decoded, value);
    }

    #[test]
    fn legacy_plaintext_store_remains_readable() {
        let value = serde_json::json!({"savedRequests": []});
        let raw = serde_json::to_vec(&value).unwrap();
        let (decoded, encrypted) = decode_store_bytes("legacy-test", &raw).unwrap();
        assert!(!encrypted);
        assert_eq!(decoded, value);
    }

    #[test]
    fn legacy_plaintext_file_is_migrated_to_encrypted_bytes() {
        let dir = std::env::temp_dir().join("kitova-test-plugin-storage-migrate");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.json");
        let value = serde_json::json!({"Authorization": "Bearer legacy-secret"});
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();

        migrate_plaintext_store(&path, "migration-test", &value);

        let migrated = fs::read(&path).unwrap();
        assert!(migrated.starts_with(STORE_MAGIC));
        assert!(!migrated
            .windows(b"legacy-secret".len())
            .any(|window| window == b"legacy-secret"));
        let (decoded, encrypted) = decode_store_bytes("migration-test", &migrated).unwrap();
        assert!(encrypted);
        assert_eq!(decoded, value);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn encrypted_store_is_scoped_to_the_plugin_id() {
        let plaintext = br#"{"token":"secret"}"#;
        let encoded = encode_store_bytes("plugin-a", plaintext).unwrap();
        assert!(decode_store_bytes("plugin-b", &encoded).is_err());
    }

    #[test]
    fn load_from_path_handles_missing_and_encrypted_files() {
        let dir = std::env::temp_dir().join("kitova-test-plugin-storage-bg-load");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.json");

        assert_eq!(load_from_path(&path, "bg-test").unwrap(), None);

        let value = serde_json::json!({"lan": {"autoStart": true}});
        let encoded = encode_store_bytes("bg-test", &serde_json::to_vec(&value).unwrap()).unwrap();
        fs::write(&path, encoded).unwrap();

        assert_eq!(load_from_path(&path, "bg-test").unwrap(), Some(value));
        let _ = fs::remove_dir_all(&dir);
    }
}
