//! 二维码历史：`qrcode-history.json` 的读写与增删（纯路径参数，不依赖 tauri）。
//!
//! 落盘位置由命令层决定（`app_data_dir/qrcode-history.json`），本模块只认
//! `&Path`，因此可以直接用临时目录单测 —— 与 `store::clipboard` 同一套约定。
//!
//! ```jsonc
//! {
//!   "version": 1,
//!   "nextId": 42,
//!   "entries": [
//!     {
//!       "id": 41, "kind": "generated", "payloadType": "wifi",
//!       "text": "WIFI:T:WPA;S:Office;P:****;;", "createdAt": 1761620000000,
//!       "source": null,
//!       "options": { "ecc": "H", "version": 6, "size": 1024, "fg": "#000000",
//!                    "bg": "#FFFFFF", "dot": "rounded", "eye": "square",
//!                    "margin": 4, "logo": true }
//!     }
//!   ]
//! }
//! ```
//!
//! 六条硬约束（见 `docs/modules/qrcode.md` 设计文档），共同的动机是「历史可以坏，但模块必须能开」：
//!
//! - **上限 [`MAX_ENTRIES`]**：超限丢最旧；
//! - **单条截断 [`MAX_TEXT_BYTES`]**：按 UTF-8 字符边界回退，宁可少存一个字符也不产出
//!   非法 UTF-8（否则整份 JSON 从此读不回来）；
//! - **白名单**：未知 `kind` 归 `generated`，未知 `payloadType` 归 `text`，不原样落盘；
//! - **60 秒去重**：同 `kind + payloadType + text` 只更新时间并上移，不新增条目；
//! - **nextId 单调**：删除、清空都不回退，避免前端把「复用旧 id」当成同一条；
//! - **损坏自愈**：解析失败先备份成 `.corrupt-<epoch>` 再返回空历史，绝不阻塞模块打开。

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// 历史文件版本（升级时用于迁移）
pub const HISTORY_VERSION: u32 = 1;

/// 最多保留多少条
pub const MAX_ENTRIES: usize = 200;

/// 单条文本的字节上限（UTF-8）
pub const MAX_TEXT_BYTES: usize = 8 * 1024;

/// 去重时间窗（毫秒）：同内容在该窗口内重复写入只更新时间
pub const DEDUP_WINDOW_MS: i64 = 60_000;

/// `kind` 白名单
pub const KINDS: [&str; 2] = ["generated", "decoded"];

/// `payloadType` 白名单（8 类内容 + unknown）
pub const PAYLOAD_TYPES: [&str; 9] = [
    "text", "url", "wifi", "vcard", "email", "sms", "tel", "geo", "unknown",
];

/// 生成时的样式快照：复用历史时用它还原「长什么样」。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrStyleSnapshot {
    /// 容错等级的字母（L/M/Q/H）
    pub ecc: String,
    /// 二维码版本（1..=40）
    pub version: u8,
    /// 导出尺寸（px）
    pub size: u32,
    /// 前景色 `#RRGGBB`
    pub fg: String,
    /// 背景色 `#RRGGBB`
    pub bg: String,
    /// 码点样式（square / rounded / dot）
    pub dot: String,
    /// 码眼样式（square / rounded）
    pub eye: String,
    /// 边距（模块数）
    pub margin: u8,
    /// 是否带 Logo
    pub logo: bool,
}

/// 一条历史记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrHistoryEntry {
    /// 条目 ID，同一份历史内单调递增
    pub id: u64,
    /// generated | decoded
    pub kind: String,
    /// text/url/wifi/vcard/email/sms/tel/geo/unknown
    pub payload_type: String,
    /// 内容（已被 [`MAX_TEXT_BYTES`] 截断）
    pub text: String,
    /// 创建时刻（Unix 毫秒）
    pub created_at: i64,
    /// 识别来源文件名（生成记录为 `None`）
    #[serde(default)]
    pub source: Option<String>,
    /// 生成时的样式快照
    #[serde(default)]
    pub options: Option<QrStyleSnapshot>,
}

/// 整份二维码历史（新 → 旧）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QrHistory {
    /// 文件版本，当前固定 `1`
    pub version: u32,
    /// 下一个可用 ID（只增不减）
    pub next_id: u64,
    /// 条目，最新在前，条数 ≤ [`MAX_ENTRIES`]
    pub entries: Vec<QrHistoryEntry>,
}

impl Default for QrHistory {
    fn default() -> Self {
        Self {
            version: HISTORY_VERSION,
            next_id: 1,
            entries: Vec::new(),
        }
    }
}

/// 读取历史。
///
/// - 文件缺失 / 不可读 → 空历史（这是全新用户，不该报错）；
/// - 内容损坏 / 版本不认识 → 先改名成 `qrcode-history.json.corrupt-<epoch>` 再返回空历史，
///   原文件保留下来供排查，模块照常打开；
/// - 读取成功 → 顺手做一次自愈（截断超限条数、修正 `nextId`、清掉白名单外的值）。
pub fn load(path: &Path) -> QrHistory {
    let Ok(text) = fs::read_to_string(path) else {
        return QrHistory::default();
    };
    match serde_json::from_str::<QrHistory>(&text) {
        Ok(mut history) if history.version == HISTORY_VERSION => {
            sanitize(&mut history);
            history
        }
        Ok(history) => {
            quarantine(
                path,
                &format!("版本不认识（{}，期望 {HISTORY_VERSION}）", history.version),
            );
            QrHistory::default()
        }
        Err(error) => {
            quarantine(path, &format!("JSON 解析失败：{error}"));
            QrHistory::default()
        }
    }
}

/// 写入历史（原子写：同目录临时文件 + rename）。
pub fn save(path: &Path, history: &QrHistory) -> Result<(), String> {
    let text = serde_json::to_string_pretty(history)
        .map_err(|error| format!("序列化二维码历史失败: {error}"))?;
    super::atomic::write(path, text)
        .map_err(|error| format!("写入二维码历史失败 {}: {error}", path.display()))
}

/// 追加一条记录，返回 `(id, createdAt)`。
///
/// 白名单外的 `kind` / `payloadType` 会被归为 `generated` / `text`；超长文本截断；
/// 60 秒内同内容只更新时间并上移（id 不变）；超过 [`MAX_ENTRIES`] 丢最旧。
pub fn add(
    history: &mut QrHistory,
    kind: &str,
    payload_type: &str,
    text: &str,
    source: Option<String>,
    options: Option<QrStyleSnapshot>,
) -> (u64, i64) {
    let kind = normalize_kind(kind);
    let payload_type = normalize_payload_type(payload_type);
    let text = clamp_text(text);
    let created_at = now_ms();

    // 60 秒内同内容：更新时间、移到最前，不新增条目
    let duplicate = history.entries.iter().position(|entry| {
        entry.kind == kind
            && entry.payload_type == payload_type
            && entry.text == text
            && created_at.saturating_sub(entry.created_at) <= DEDUP_WINDOW_MS
    });
    if let Some(index) = duplicate {
        let mut entry = history.entries.remove(index);
        entry.created_at = created_at;
        // 新一次操作带来的来源/样式比旧的更贴近现状；没给就保留旧值
        if source.is_some() {
            entry.source = source;
        }
        if options.is_some() {
            entry.options = options;
        }
        let id = entry.id;
        history.entries.insert(0, entry);
        return (id, created_at);
    }

    // nextId 单调且不与现有条目冲突（文件被手改坏过也不会撞 id）
    let max_id = history
        .entries
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0);
    let id = history.next_id.max(max_id.saturating_add(1)).max(1);
    history.next_id = id.saturating_add(1);

    history.entries.insert(
        0,
        QrHistoryEntry {
            id,
            kind,
            payload_type,
            text,
            created_at,
            source,
            options,
        },
    );
    history.entries.truncate(MAX_ENTRIES);
    (id, created_at)
}

/// 按 id 删除一条，返回是否命中。
pub fn remove(history: &mut QrHistory, id: u64) -> bool {
    let before = history.entries.len();
    history.entries.retain(|entry| entry.id != id);
    history.entries.len() != before
}

/// 清空条目。
///
/// **不重置 `nextId`**：id 单调是前端「按 id 复用/删除」的前提，清空后复用旧 id 会让
/// 已经打开的窗口把新记录当成旧记录。
pub fn clear(history: &mut QrHistory) {
    history.entries.clear();
    if history.next_id == 0 {
        history.next_id = 1;
    }
}

// ---------------------------------------------------------------------------
// 内部
// ---------------------------------------------------------------------------

fn normalize_kind(kind: &str) -> String {
    let kind = kind.trim().to_ascii_lowercase();
    if KINDS.contains(&kind.as_str()) {
        kind
    } else {
        "generated".to_string()
    }
}

fn normalize_payload_type(payload_type: &str) -> String {
    let payload_type = payload_type.trim().to_ascii_lowercase();
    if PAYLOAD_TYPES.contains(&payload_type.as_str()) {
        payload_type
    } else {
        "text".to_string()
    }
}

/// 截断到 [`MAX_TEXT_BYTES`]，切点落在字符中间时向前回退到最近的字符边界。
fn clamp_text(text: &str) -> String {
    if text.len() <= MAX_TEXT_BYTES {
        return text.to_string();
    }
    let mut end = MAX_TEXT_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// 读取后的自愈：保证条数、白名单、id 单调三项不变量。
fn sanitize(history: &mut QrHistory) {
    history.version = HISTORY_VERSION;
    history.entries.truncate(MAX_ENTRIES);
    let mut max_id = 0;
    for entry in &mut history.entries {
        entry.kind = normalize_kind(&entry.kind);
        entry.payload_type = normalize_payload_type(&entry.payload_type);
        entry.text = clamp_text(&entry.text);
        max_id = max_id.max(entry.id);
    }
    history.next_id = history.next_id.max(max_id.saturating_add(1)).max(1);
}

/// 损坏文件改名备份：`<name>.corrupt-<epoch 秒>`。
///
/// 改名失败（文件被占用等）只打日志 —— 这次仍然返回空历史，下次写入时会被覆盖，
/// 不能因为备份失败把模块卡住。
fn quarantine(path: &Path, reason: &str) {
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "qrcode-history.json".to_string());
    let backup = path.with_file_name(format!("{name}.corrupt-{epoch}"));
    eprintln!(
        "[Kitova] 二维码历史损坏（{reason}），已备份为 {}",
        backup.display()
    );
    let _ = fs::rename(path, &backup);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmpdir(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("qr-history-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn history_file(tag: &str) -> PathBuf {
        tmpdir(tag).join("qrcode-history.json")
    }

    fn snapshot(ecc: &str) -> QrStyleSnapshot {
        QrStyleSnapshot {
            ecc: ecc.to_string(),
            version: 6,
            size: 1024,
            fg: "#000000".to_string(),
            bg: "#FFFFFF".to_string(),
            dot: "rounded".to_string(),
            eye: "square".to_string(),
            margin: 4,
            logo: true,
        }
    }

    // ---------- 容量与顺序 ----------

    #[test]
    fn capacity_keeps_the_newest_200() {
        let mut history = QrHistory::default();
        for index in 0..250 {
            add(
                &mut history,
                "generated",
                "text",
                &format!("item-{index}"),
                None,
                None,
            );
        }
        assert_eq!(history.entries.len(), MAX_ENTRIES);
        assert_eq!(history.entries[0].text, "item-249", "最新在前");
        assert_eq!(
            history.entries[MAX_ENTRIES - 1].text,
            "item-50",
            "最旧的 50 条被丢弃"
        );
        assert!(
            !history.entries.iter().any(|entry| entry.text == "item-0"),
            "最旧的一条不应还在"
        );
        assert_eq!(history.next_id, 251, "nextId 单调");
    }

    #[test]
    fn ids_are_monotonic_and_unique() {
        let mut history = QrHistory::default();
        let (first, _) = add(&mut history, "generated", "text", "a", None, None);
        let (second, _) = add(&mut history, "generated", "text", "b", None, None);
        assert!(second > first);

        // 手改坏过 next_id 的历史也不会撞 id
        let mut drifted = QrHistory {
            version: 1,
            next_id: 2,
            entries: vec![QrHistoryEntry {
                id: 5,
                kind: "generated".to_string(),
                payload_type: "text".to_string(),
                text: "old".to_string(),
                created_at: 0,
                source: None,
                options: None,
            }],
        };
        let (id, _) = add(&mut drifted, "generated", "text", "new", None, None);
        assert_eq!(id, 6, "应跳过已存在的 id");
        assert_eq!(drifted.next_id, 7);
    }

    // ---------- 去重 ----------

    #[test]
    fn duplicate_within_window_updates_time_and_moves_to_front() {
        let mut history = QrHistory::default();
        add(&mut history, "generated", "text", "first", None, None);
        let (id, created) = add(
            &mut history,
            "decoded",
            "wifi",
            "secret",
            Some("a.png".into()),
            None,
        );
        add(&mut history, "generated", "text", "last", None, None);

        let (again_id, again_created) = add(
            &mut history,
            "decoded",
            "wifi",
            "secret",
            Some("b.png".into()),
            None,
        );
        assert_eq!(again_id, id, "窗口内重复不新增条目，id 不变");
        assert_eq!(history.entries.len(), 3);
        assert_eq!(history.entries[0].text, "secret", "重复项应移到最前");
        assert!(again_created >= created, "时间应被刷新");
        assert_eq!(
            history.entries[0].source.as_deref(),
            Some("b.png"),
            "新的来源覆盖旧的"
        );
    }

    #[test]
    fn duplicate_of_different_kind_or_type_is_not_merged() {
        let mut history = QrHistory::default();
        add(&mut history, "generated", "text", "same", None, None);
        add(&mut history, "decoded", "text", "same", None, None);
        add(&mut history, "generated", "url", "same", None, None);
        assert_eq!(history.entries.len(), 3);
    }

    #[test]
    fn duplicate_outside_window_creates_a_new_entry() {
        let mut history = QrHistory::default();
        add(&mut history, "generated", "text", "same", None, None);
        // 手动把时间推到窗口外（模拟一分钟后再生成同一个码）
        history.entries[0].created_at -= DEDUP_WINDOW_MS + 1;
        let (new_id, _) = add(&mut history, "generated", "text", "same", None, None);
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[0].id, new_id);
        assert_ne!(history.entries[0].id, history.entries[1].id);
    }

    // ---------- 白名单与截断 ----------

    #[test]
    fn unknown_kind_and_payload_type_fall_back_to_whitelist() {
        let mut history = QrHistory::default();
        add(&mut history, "bogus", "bogus", "x", None, None);
        let entry = &history.entries[0];
        assert_eq!(entry.kind, "generated");
        assert_eq!(entry.payload_type, "text");

        add(&mut history, " Decoded ", "WIFI", "y", None, None);
        assert_eq!(history.entries[0].kind, "decoded", "大小写/空白应被规范化");
        assert_eq!(history.entries[0].payload_type, "wifi");
    }

    #[test]
    fn overlong_text_truncates_on_char_boundary() {
        let mut history = QrHistory::default();
        let long = "汉".repeat(MAX_TEXT_BYTES / 3 + 10);
        assert!(long.len() > MAX_TEXT_BYTES);
        assert!(!long.is_char_boundary(MAX_TEXT_BYTES), "切点应落在字符中间");

        add(&mut history, "generated", "text", &long, None, None);
        let text = &history.entries[0].text;
        assert!(text.len() <= MAX_TEXT_BYTES);
        assert_eq!(text.len() % 3, 0, "3 字节汉字必须整字保留");
        assert!(text.chars().all(|ch| ch == '汉'));
    }

    #[test]
    fn exactly_max_bytes_is_not_truncated() {
        let mut history = QrHistory::default();
        let exact = "a".repeat(MAX_TEXT_BYTES);
        add(&mut history, "generated", "text", &exact, None, None);
        assert_eq!(history.entries[0].text, exact);
    }

    // ---------- 删除 / 清空 ----------

    #[test]
    fn remove_hits_and_misses() {
        let mut history = QrHistory::default();
        add(&mut history, "generated", "text", "a", None, None);
        add(&mut history, "generated", "text", "b", None, None);
        let id = history.entries[0].id;

        assert!(remove(&mut history, id));
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].text, "a");
        assert!(!remove(&mut history, id), "重复删除应返回 false");
        assert!(!remove(&mut history, 9999));
    }

    #[test]
    fn clear_keeps_next_id_monotonic() {
        let mut history = QrHistory::default();
        let (first, _) = add(&mut history, "generated", "text", "a", None, None);
        clear(&mut history);
        assert!(history.entries.is_empty());
        assert_eq!(history.version, HISTORY_VERSION);

        let (second, _) = add(&mut history, "generated", "text", "b", None, None);
        assert!(second > first, "清空后 id 不能回退");
    }

    // ---------- 落盘 ----------

    #[test]
    fn load_missing_file_returns_empty_history() {
        let path = history_file("missing");
        let history = load(&path);
        assert!(history.entries.is_empty());
        assert_eq!(history.version, HISTORY_VERSION);
        assert_eq!(history.next_id, 1);
        assert!(!path.exists(), "load 不应凭空创建文件");
    }

    #[test]
    fn save_then_load_roundtrips() {
        let path = history_file("roundtrip");
        let mut history = QrHistory::default();
        add(
            &mut history,
            "generated",
            "wifi",
            "WIFI:T:WPA;S:Office;P:p@ss;;",
            None,
            Some(snapshot("H")),
        );
        add(
            &mut history,
            "decoded",
            "url",
            "https://example.com",
            Some("shot.png".into()),
            None,
        );
        save(&path, &history).expect("写入应成功");

        let back = load(&path);
        assert_eq!(back.version, HISTORY_VERSION);
        assert_eq!(back.next_id, history.next_id);
        assert_eq!(back.entries, history.entries, "逐字段还原");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn saves_camel_case_json() {
        let mut history = QrHistory::default();
        add(
            &mut history,
            "generated",
            "wifi",
            "x",
            None,
            Some(snapshot("Q")),
        );
        let json = serde_json::to_string(&history).unwrap();
        assert!(json.contains("\"version\":1"), "{json}");
        assert!(json.contains("\"nextId\":"), "{json}");
        assert!(json.contains("\"payloadType\":\"wifi\""), "{json}");
        assert!(json.contains("\"createdAt\":"), "{json}");
        assert!(json.contains("\"dot\":\"rounded\""), "{json}");
    }

    #[test]
    fn save_leaves_no_temp_files() {
        let path = history_file("temp");
        let mut history = QrHistory::default();
        add(&mut history, "generated", "text", "x", None, None);
        save(&path, &history).expect("写入应成功");

        let dir = path.parent().unwrap();
        let leftovers: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "不应残留临时文件: {leftovers:?}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_json_is_quarantined_and_returns_empty() {
        let path = history_file("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();

        let history = load(&path);
        assert!(history.entries.is_empty());
        assert!(history.next_id >= 1);
        assert!(!path.exists(), "损坏文件应被改名移走");

        let dir = path.parent().unwrap();
        let backups: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".corrupt-"))
            .collect();
        assert_eq!(
            backups.len(),
            1,
            "应留下一个 .corrupt-<epoch> 备份: {backups:?}"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_version_is_quarantined() {
        let path = history_file("version");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"version":99,"nextId":3,"entries":[]}"#).unwrap();

        let history = load(&path);
        assert!(history.entries.is_empty());
        assert_eq!(history.version, HISTORY_VERSION);
        assert!(!path.exists(), "版本不认识也应移走原文件");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn load_self_heals_entry_count_and_next_id() {
        let path = history_file("heal");
        let entries: Vec<QrHistoryEntry> = (0..205)
            .map(|index| QrHistoryEntry {
                id: index + 1,
                kind: "bogus".to_string(),
                payload_type: "bogus".to_string(),
                text: "x".to_string(),
                created_at: 1,
                source: None,
                options: None,
            })
            .collect();
        let raw = QrHistory {
            version: HISTORY_VERSION,
            next_id: 1,
            entries,
        };
        save(&path, &raw).unwrap();

        let history = load(&path);
        assert_eq!(history.entries.len(), MAX_ENTRIES);
        assert_eq!(history.entries[0].id, 1);
        // 截断保留前 200 条（按「新→旧」约定即最新的 200 条），最大 id 变成 200
        assert_eq!(history.next_id, 201, "nextId 应修正到保留条目的最大 id + 1");
        assert_eq!(history.entries[0].kind, "generated", "白名单外的值应被纠正");
        assert_eq!(history.entries[0].payload_type, "text");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
