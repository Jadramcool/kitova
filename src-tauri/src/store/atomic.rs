//! 原子落盘：把「写到一半」变成不可能。
//!
//! fs::write 是 truncate + write：进程在两者之间被结束（或断电），
//! 文件就停在被截断的状态。对本项目的几个落盘点，这等于**静默丢数据**：
//!
//! - plugin-auth.json 坏了 → load_auth 返回 Err → 注册表刷新整体失败，
//!   授权 / 撤销授权全线不可用，且不会自愈
//! - toolbox.json 坏了 → 工具箱里关掉的功能全丢，又回到默认全开
//! - config.json 坏了 → 热键与市场源回默认值
//! - 插件 KV store.json 坏了 → 插件数据全丢
//!
//! 做法是「同目录临时文件 + rename」：rename 在 NTFS 与 POSIX 上都是原子的，
//! 读者要么看到旧内容、要么看到新内容，不存在中间态。
//! 临时文件必须与目标**同目录** —— 跨卷 rename 会退化成拷贝，就不原子了。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// 同一进程内每次临时写使用不同序号，避免并发写同一目标时互相覆盖临时文件。
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// 把 contents 原子地写入 path（覆盖已有内容；父目录不存在时自动创建）。
pub fn write(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("路径没有父目录: {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}: {e}", parent.display()))?;

    let tmp = temp_path(path);
    // 上一次崩溃 / 被杀可能留下同名临时文件，先清掉（失败也无害）
    let _ = fs::remove_file(&tmp);

    if let Err(e) = fs::write(&tmp, contents) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("写入临时文件失败 {}: {e}", tmp.display()));
    }

    // Windows 上 std::fs::rename 走 MoveFileEx + REPLACE_EXISTING，可以覆盖已存在的目标
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("替换文件失败 {}: {e}", path.display()));
    }
    Ok(())
}

/// 同目录临时文件名：pid 区分进程，单调序号区分同进程内的并发写入。
fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.tmp.{}.{sequence}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kitova-test-atomic-{tag}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// 新建 + 覆盖：两次写入后只应留下后者，且不残留临时文件
    #[test]
    fn write_creates_overwrites_and_leaves_no_temp_file() {
        let dir = tmpdir("overwrite");
        let file = dir.join("config.json");

        write(&file, "{}").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{}");

        write(&file, r#"{"a":1}"#).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"a":1}"#);

        let leftovers: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "不应残留临时文件: {leftovers:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    /// 父目录不存在时自动创建 —— 首次启动落盘不该因此失败
    #[test]
    fn write_creates_missing_parent_dirs() {
        let dir = tmpdir("mkdir");
        let file = dir.join("a").join("b").join("toolbox.json");
        write(&file, "x").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "x");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 覆盖写不能留下旧尾巴：短内容覆盖长内容后长度必须跟着变
    #[test]
    fn overwrite_never_leaves_old_tail() {
        let dir = tmpdir("intact");
        let file = dir.join("box.json");
        write(&file, "y".repeat(64 * 1024)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap().len(), 64 * 1024);
        write(&file, "short").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "short");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 同进程内的并发写必须各自使用独立临时文件，不能因名字碰撞失败或残留。
    #[test]
    fn concurrent_writes_to_same_target_succeed_without_temp_leftovers() {
        let dir = tmpdir("concurrent");
        fs::create_dir_all(&dir).unwrap();
        let file = Arc::new(dir.join("config.json"));
        let barrier = Arc::new(Barrier::new(16));
        let mut handles = Vec::new();

        for writer in 0..16 {
            let file = Arc::clone(&file);
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                barrier.wait();
                for round in 0..8 {
                    write(&file, format!("writer-{writer}-round-{round}")).unwrap();
                }
            }));
        }

        for handle in handles {
            handle.join().unwrap();
        }

        assert!(fs::read_to_string(&*file).unwrap().starts_with("writer-"));
        let leftovers: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "不应残留临时文件: {leftovers:?}");

        let _ = fs::remove_dir_all(&dir);
    }
}
