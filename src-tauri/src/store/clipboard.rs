//! 剪贴板历史：宿主级的「最近复制过什么」。
//!
//! 系统剪贴板只有一份 —— 用户复制完一段文字再去点别的，那段文字就没了。
//! 历史缓冲把它变成可逆的：每次复制往栈顶压一条，面板按时间倒序列出来。
//!
//! 落盘位置：`%APPDATA%\app.kitova.desktop\clipboard-history.json`
//! （与 `config.json` / `toolbox.json` 分开：这份文件由剪贴板监听高频回写，
//! 混进设置文件里会被一次「保存设置」整份覆盖掉）
//!
//! ```json
//! { "version": 2, "revision": 12, "entries": [
//!   { "id": 42, "text": "完整文本…", "truncated": false, "pinned": true,
//!     "source": "Code", "kind": "code", "hits": 3, "copiedAt": 1760000000000 }
//! ] }
//! ```
//!
//! # 落盘结构 vs IPC 视图
//!
//! 文件里每条记录只存**完整文本**；`preview`（列表用的前 240 字）与 `textBytes`
//! 是每次 [`ClipboardHistory::snapshot`] 现算的。理由：把 preview 写进文件等于
//! 同一份内容存两遍，而且一旦改折叠规则（比如以后改成 200 字），磁盘上的旧
//! preview 会和规则对不上 —— 派生值永远不该落盘。
//!
//! 内存结构同时就是落盘结构，所以 [`StoredClipEntry`] 与 IPC 的 [`ClipEntry`]
//! 是两个类型：前者有 `text`，后者有 `preview` / `textBytes`，字段名由
//! `serde(rename_all = "camelCase")` 与前端 `src/types/clipboard.ts` 对齐。
//!
//! # 四条硬约束
//!
//! 共同的动机是「剪贴板监听不允许失败、不允许把用户数据抹掉」：
//!
//! - **容量上限** [`MAX_ENTRIES`] / **总字节预算** [`MAX_TOTAL_BYTES`]：监听是
//!   长期运行的，不封顶的文件会一直长。超限时从**队尾淘汰未固定项**；只剩固定项
//!   时允许超限 —— 固定是用户的明确意愿，不静默丢弃
//! - **相同内容上移去重**：同一段文字被反复复制（连按两次复制键）不该堆出
//!   几百条一模一样的记录；重新复制还累加 `hits`，固定与来源一并沿用
//! - **超长截断** [`MAX_TEXT_BYTES`]：复制的内容可能很大（几 MB 的文本、
//!   被复制的 base64），整份历史不该被一条撑爆。截断按 UTF-8 **字符边界**回退：
//!   宁可少存一个字符，也不产出非法 UTF-8 —— 否则整份 JSON 从此反序列化失败
//! - **损坏降级**：文件缺失 / JSON 损坏 / `version` 不认识一律当成「空历史」，
//!   且**不回写磁盘**。读不出来是这一次的事，顺手覆盖掉就等于把用户的历史
//!   永久抹平；真正该覆盖的时机是下一次变更
//!
//! # 两个「版本号」
//!
//! - [`ClipboardHistory::version`]：**落盘格式版本**，只用于迁移判断（当前 2）；
//! - [`ClipboardHistory::revision`]：**内容修订号**，每次成功变更 +1，落盘续写。
//!   第一版把格式版本当内容版本用，导致「清空后跳变」永远不成立。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

/// 落盘格式版本（**不是**内容修订号，见模块文档）
pub const HISTORY_VERSION: u32 = 2;

/// 第一版落盘格式：只读迁移用，不再写出
const LEGACY_HISTORY_VERSION: u32 = 1;

/// 最多保留多少条（固定项不占淘汰名额之外的特殊待遇，见 [`MAX_TOTAL_BYTES`]）
pub const MAX_ENTRIES: usize = 500;

/// 单条文本的字节上限（UTF-8）
pub const MAX_TEXT_BYTES: usize = 100 * 1024;

/// 全部记录文本的字节预算（按入库文本求和）
pub const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;

/// 最多能固定多少条（固定项不参与淘汰，不封顶就等于没有容量上限）
pub const MAX_PINNED: usize = 100;

/// 列表预览保留的字符数（Unicode 标量值个数，不是字节）
pub const PREVIEW_CHARS: usize = 240;

/// 内容类型。判定规则见 [`classify`]，只影响图标 / 筛选 / 预览字体，不改变内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    Text,
    Link,
    Email,
    Json,
    Code,
    Color,
    Path,
}

/// 一条复制记录的**落盘形态**：文件里保留完整 `text`，预览由快照派生。
///
/// 字段顺序与契约文档 §3.6 的 JSON 示例一致，便于人眼对照落盘文件。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StoredClipEntry {
    /// 条目 ID，同一份历史内单调递增（去重上移时也会换新的）
    pub id: u64,
    /// 完整文本（已被 [`MAX_TEXT_BYTES`] 截断）
    pub text: String,
    /// 是否因为超长被截断过
    pub truncated: bool,
    /// 是否固定（固定项不参与容量淘汰，清空时默认保留）
    pub pinned: bool,
    /// 剪贴板 owner 进程名（去目录、去 `.exe`、保留原始大小写）
    pub source: Option<String>,
    /// 入库时判定一次并落盘，之后不再重算
    pub kind: ClipKind,
    /// 累计复制次数（首次入库 1，之后每次再复制 +1，饱和）
    pub hits: u32,
    /// 最近一次复制时刻（Unix 毫秒）
    pub copied_at: i64,
}

/// 整份剪贴板历史（内存 + 落盘形态）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistory {
    /// 落盘格式版本，见 [`HISTORY_VERSION`]
    pub version: u32,
    /// 内容修订号：每次成功变更 +1，重启后从文件续写
    pub revision: u64,
    /// 最新在前
    pub entries: Vec<StoredClipEntry>,
}

/// 一条记录的 **IPC 视图**：与前端 `ClipEntry` 一一对应。
///
/// `preview` / `text_bytes` 是从 `text` 派生出来的，**不落盘**。
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipEntry {
    pub id: u64,
    /// 列表预览：空白折叠 + 前 [`PREVIEW_CHARS`] 个字符
    pub preview: String,
    /// 入库文本的 UTF-8 字节数（截断后）
    pub text_bytes: usize,
    pub truncated: bool,
    pub pinned: bool,
    pub source: Option<String>,
    pub kind: ClipKind,
    pub hits: u32,
    pub copied_at: i64,
}

/// `clipboard_history_list` 的返回快照（version + revision + 派生视图）
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryView {
    pub version: u32,
    pub revision: u64,
    pub entries: Vec<ClipEntry>,
}

impl Default for ClipboardHistory {
    fn default() -> Self {
        Self {
            version: HISTORY_VERSION,
            revision: 0,
            entries: Vec::new(),
        }
    }
}

impl ClipboardHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// 压入一条复制记录，返回**是否真的入栈**。
    ///
    /// 空白文本（含纯空白）不入栈：那通常是选区清空或换行误触，不是用户想留的东西。
    ///
    /// 去重语义是「相同内容上移到栈顶」而不是「忽略」—— 用户重新复制一段老内容，
    /// 意思就是「我现在要它」，位置必须跟着更新。所以旧条目被移除、以**新的 id
    /// 与 copied_at** 重新插到最前，同时 `hits + 1`；旧条目的 `pinned` 与 `source`
    /// 一并沿用（固定项被再次复制仍保持固定，来源不被别的进程改写）。
    ///
    /// 只有与**栈顶**完全相同才直接丢弃（返回 `false`）：那说明同一次复制被
    /// 监听了两遍（迟延渲染重刷、重复通知撞车），时间戳与 hits 都不该被刷新。
    pub fn push(&mut self, text: &str, source: Option<&str>, now_ms: i64) -> bool {
        if text.trim().is_empty() {
            return false;
        }

        // 先截断再比较：两条内容不同、截断后却相同的超长文本，落盘后无法区分
        let (text, truncated) = clamp_text(text);
        if self.entries.first().map(|e| e.text.as_str()) == Some(text.as_str()) {
            return false;
        }

        // 去重上移：旧条目的固定状态、来源、命中次数都要继承
        let previous = self
            .entries
            .iter()
            .find(|e| e.text == text)
            .map(|e| (e.pinned, e.source.clone(), e.hits));

        // 新 id 取「当前最大 + 1」，必须在移除旧条目之前算：这样去重上移得到的
        // id 一定大于被替换掉的那条，前端的条目标识不会「变小」
        let next_id = self.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        let (pinned, source, hits) = match previous {
            Some((pinned, source, hits)) => (pinned, source, hits.saturating_add(1)),
            None => (false, normalize_source(source), 1),
        };
        let kind = classify(&text);

        self.entries.retain(|e| e.text != text);
        // 先腾地方再入栈：新复制的这条是用户此刻要的，淘汰只能冲着旧记录去。
        // 若剩下的全是固定项，宁愿让总量暂时超限，也不能把刚复制的内容丢掉
        self.make_room_for(text.len());
        self.entries.insert(
            0,
            StoredClipEntry {
                id: next_id,
                text,
                truncated,
                pinned,
                source,
                kind,
                hits,
                copied_at: now_ms,
            },
        );
        self.revision = self.revision.saturating_add(1);
        true
    }

    /// 切换固定状态。id 不存在时静默成功（前端列表可能过期）。
    ///
    /// 固定数上限 [`MAX_PINNED`]：固定项不参与淘汰，不封顶就等于没有容量上限。
    /// 把已经固定的项再固定一次不算变更，不占额度、也不推进 revision ——
    /// 否则前端刷新时看到的 `revision` 会凭空跳变。
    pub fn set_pinned(&mut self, id: u64, pinned: bool) -> Result<(), String> {
        let pinned_count = self.entries.iter().filter(|e| e.pinned).count();
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else {
            return Ok(());
        };
        if entry.pinned == pinned {
            return Ok(());
        }
        if pinned && pinned_count >= MAX_PINNED {
            return Err(format!(
                "最多只能固定 {MAX_PINNED} 条记录，请先取消一些固定项再试"
            ));
        }
        entry.pinned = pinned;
        self.revision = self.revision.saturating_add(1);
        // 取消固定后不会立刻补淘汰：用户只是松开了一条，不该连带丢掉别人；
        // 容量会在下一次 push 时重新收敛
        Ok(())
    }

    /// 清空历史，返回**删除的条数**。
    ///
    /// `include_pinned = false` 只清未固定项（「清空」按钮的默认语义：
    /// 用户固定下来的就是不想被一次误操作带走的内容）。
    pub fn clear(&mut self, include_pinned: bool) -> usize {
        let removed = if include_pinned {
            let count = self.entries.len();
            self.entries.clear();
            count
        } else {
            let before = self.entries.len();
            self.entries.retain(|e| e.pinned);
            before - self.entries.len()
        };
        if removed > 0 {
            self.revision = self.revision.saturating_add(1);
        }
        removed
    }

    /// 按 id 删除一条，返回是否命中（重复删除、id 已淘汰都是 `false`，不是错误）
    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        let removed = self.entries.len() != before;
        if removed {
            self.revision = self.revision.saturating_add(1);
        }
        removed
    }

    /// 全部记录文本的 UTF-8 字节数之和（容量判定依据）
    pub fn total_bytes(&self) -> usize {
        self.entries.iter().map(|e| e.text.len()).sum()
    }

    /// 派生出给前端用的快照：`preview` / `textBytes` 现算，不落盘
    pub fn snapshot(&self) -> ClipboardHistoryView {
        ClipboardHistoryView {
            version: HISTORY_VERSION,
            revision: self.revision,
            entries: self
                .entries
                .iter()
                .map(|e| ClipEntry {
                    id: e.id,
                    preview: preview_of(&e.text),
                    text_bytes: e.text.len(),
                    truncated: e.truncated,
                    pinned: e.pinned,
                    source: e.source.clone(),
                    kind: e.kind,
                    hits: e.hits,
                    copied_at: e.copied_at,
                })
                .collect(),
        }
    }

    /// 为即将入栈的一条记录腾出空间（**入栈前**调用：新记录不该成为淘汰对象）。
    ///
    /// 两条上限分开削：条数超了先按条数削，字节超了再按字节削。都从队尾开始
    /// 淘汰**未固定**项；固定项全留着时允许超限（用户的明确意愿优先于预算）。
    fn make_room_for(&mut self, incoming_bytes: usize) {
        while self.entries.len() + 1 > MAX_ENTRIES {
            if !self.evict_oldest_unpinned() {
                break;
            }
        }
        while self.total_bytes() + incoming_bytes > MAX_TOTAL_BYTES {
            if !self.evict_oldest_unpinned() {
                break;
            }
        }
    }

    /// 从队尾淘汰最旧的一条未固定记录；只剩固定项时返回 `false`
    fn evict_oldest_unpinned(&mut self) -> bool {
        match self.entries.iter().rposition(|e| !e.pinned) {
            Some(index) => {
                self.entries.remove(index);
                true
            }
            None => false,
        }
    }
}

/// 截断到 [`MAX_TEXT_BYTES`]，返回（结果文本，是否截断过）。
///
/// 切点落在字符中间时向前回退到最近的字符边界：`&str` 的切片索引必须是边界，
/// 硬切会 panic，而丢掉半个字符的历史条目还会让整份 JSON 读不回来。
fn clamp_text(text: &str) -> (String, bool) {
    if text.len() <= MAX_TEXT_BYTES {
        return (text.to_string(), false);
    }
    let mut end = MAX_TEXT_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

/// 来源进程名的清洗：空白视为「没有来源」，其余原样保留（大小写是显示信息）
fn normalize_source(source: Option<&str>) -> Option<String> {
    source
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// 列表预览：空白折叠成单个空格，再取前 [`PREVIEW_CHARS`] 个字符。
///
/// - 行首空白直接丢：预览从一段空行开始时，列表里就是一片空白，什么也看不出；
/// - 行尾空白不落进结果：折叠出来的空格只在后面还有正文时才吐出来；
/// - 计数按 Unicode 标量值，中文一个字算一个，不会把 240 「字」切成 80 个汉字。
pub fn preview_of(text: &str) -> String {
    let mut preview = String::new();
    let mut chars = 0usize;
    let mut pending_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !preview.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if chars >= PREVIEW_CHARS {
                break;
            }
            preview.push(' ');
            chars += 1;
            pending_space = false;
        }
        if chars >= PREVIEW_CHARS {
            break;
        }
        preview.push(ch);
        chars += 1;
    }
    preview
}

/// 判定内容类型（入库时一次算好）。
///
/// 按契约 §3.3 的顺序命中第一条即停；入参是 `trim()` 后的文本。判定只看形状，
/// 于是「误判的代价是外观，而不是数据」—— 宁可把一段怪文本标成 `text`。
pub fn classify(text: &str) -> ClipKind {
    let text = text.trim();
    if is_json(text) {
        return ClipKind::Json;
    }
    if is_link(text) {
        return ClipKind::Link;
    }
    if is_email(text) {
        return ClipKind::Email;
    }
    if is_color(text) {
        return ClipKind::Color;
    }
    if is_path(text) {
        return ClipKind::Path;
    }
    if is_code(text) {
        return ClipKind::Code;
    }
    ClipKind::Text
}

/// `{...}` / `[...]` 且能被 JSON 解析器整体接受（含尾随空白，不含尾随垃圾）
fn is_json(text: &str) -> bool {
    let looks_like_json = text.starts_with('{') || text.starts_with('[');
    looks_like_json && serde_json::from_str::<serde_json::Value>(text).is_ok()
}

fn is_link(text: &str) -> bool {
    const MAX_LINK_CHARS: usize = 2048;
    const PREFIXES: [&str; 4] = ["http://", "https://", "ftp://", "www."];
    is_single_line(text)
        && !text.chars().any(char::is_whitespace)
        && text.chars().count() <= MAX_LINK_CHARS
        && PREFIXES
            .iter()
            .any(|prefix| starts_with_ignore_ascii_case(text, prefix))
}

fn is_email(text: &str) -> bool {
    const MAX_EMAIL_CHARS: usize = 320;
    if !is_single_line(text)
        || text.chars().count() > MAX_EMAIL_CHARS
        || text.chars().any(char::is_whitespace)
    {
        return false;
    }
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    // 一个 `@`（domain 里不能再有）、域名含点且点不在首尾：`a@.com` / `a@com.` 不是邮箱
    !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

fn is_color(text: &str) -> bool {
    if !is_single_line(text) {
        return false;
    }
    let Some(hex) = text.strip_prefix('#') else {
        return is_css_color_function(text);
    };
    // #RGB / #RGBA / #RRGGBB / #RRGGBBAA：长度对且全是十六进制数字
    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// CSS 函数式颜色。大小写不敏感：`RGB(...)` 在 CSS 里与 `rgb(...)` 等价。
fn is_css_color_function(text: &str) -> bool {
    const PREFIXES: [&str; 4] = ["rgb(", "rgba(", "hsl(", "hsla("];
    text.ends_with(')')
        && PREFIXES
            .iter()
            .any(|prefix| starts_with_ignore_ascii_case(text, prefix))
}

fn is_path(text: &str) -> bool {
    const MAX_PATH_CHARS: usize = 1024;
    if !is_single_line(text) || text.chars().count() > MAX_PATH_CHARS {
        return false;
    }
    is_drive_path(text) || text.starts_with("\\\\")
}

/// `C:\...` / `C:/...`：盘符 + 冒号 + 分隔符（只要求形状，不要求路径存在）
fn is_drive_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn is_code(text: &str) -> bool {
    // shebang 本身就是「这是一段脚本」的最强信号，单行也算
    if text.starts_with("#!") {
        return true;
    }
    // 单行文本不判代码：`const a = 1;` 和一句普通英文在形状上没有区别
    if !text.chars().any(|ch| ch == '\n' || ch == '\r') {
        return false;
    }
    const TOKENS: [&str; 11] = [
        "{",
        "}",
        ";",
        "=>",
        "</",
        "function ",
        "def ",
        "fn ",
        "class ",
        "import ",
        "SELECT ",
    ];
    TOKENS.iter().any(|token| text.contains(token))
}

fn is_single_line(text: &str) -> bool {
    !text.chars().any(|ch| ch == '\n' || ch == '\r')
}

/// 前缀比较（ASCII 大小写不敏感），不分配、不按字节切片切到字符中间
fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

// ---------------- 落盘 ----------------

pub fn history_file<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("clipboard-history.json"))
}

/// 读取历史；文件缺失、损坏、版本不认识都回落到空历史（**不回写**）
pub fn load<R: Runtime>(app: &AppHandle<R>) -> ClipboardHistory {
    match history_file(app) {
        Ok(path) => load_from(&path),
        Err(e) => {
            eprintln!("[Kitova] 剪贴板历史路径不可用: {e}");
            ClipboardHistory::default()
        }
    }
}

pub fn save<R: Runtime>(app: &AppHandle<R>, h: &ClipboardHistory) -> Result<(), String> {
    save_to(&history_file(app)?, h)
}

// 纯文件读写单独拆出来，便于用临时目录直接单测（AppHandle 在单测里造不出来）

/// 第一版文件：`{"version":1,"entries":[{id,text,truncated,copiedAt}]}`
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyHistory {
    #[serde(default)]
    entries: Vec<LegacyEntry>,
}

/// 第一版单条记录。新增字段全部 `default`：v1 里本就没有，缺省即迁移规则。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyEntry {
    id: u64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    truncated: bool,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    source: Option<String>,
    #[serde(default = "one_hit")]
    hits: u32,
    /// 用 `String` 而不是枚举：v1 里没有这个字段，将来手改出空串也不该让整份历史作废
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    copied_at: i64,
}

/// 第一版没有 `hits`，缺省按「复制过一次」算
fn one_hit() -> u32 {
    1
}

impl LegacyHistory {
    /// v1 → v2：内存里直接视为 v2，**下一次变更**才按 v2 落盘（load 不写盘）
    fn into_current(self) -> ClipboardHistory {
        ClipboardHistory {
            version: HISTORY_VERSION,
            revision: 0,
            entries: self
                .entries
                .into_iter()
                .map(LegacyEntry::into_current)
                .collect(),
        }
    }
}

impl LegacyEntry {
    fn into_current(self) -> StoredClipEntry {
        // kind 缺失 / 空串 / 不认识 → 用文本补算（v1 根本没有这个字段）
        let kind = self
            .kind
            .as_deref()
            .and_then(parse_kind)
            .unwrap_or_else(|| classify(&self.text));
        StoredClipEntry {
            id: self.id,
            text: self.text,
            truncated: self.truncated,
            pinned: self.pinned,
            source: self.source,
            kind,
            hits: self.hits,
            copied_at: self.copied_at,
        }
    }
}

/// 迁移时把落盘里的 kind 字面量映射回枚举（不认识的返回 `None`，交给文本补算）
fn parse_kind(raw: &str) -> Option<ClipKind> {
    match raw.trim() {
        "text" => Some(ClipKind::Text),
        "link" => Some(ClipKind::Link),
        "email" => Some(ClipKind::Email),
        "json" => Some(ClipKind::Json),
        "code" => Some(ClipKind::Code),
        "color" => Some(ClipKind::Color),
        "path" => Some(ClipKind::Path),
        _ => None,
    }
}

fn load_from(path: &Path) -> ClipboardHistory {
    let Ok(raw) = fs::read_to_string(path) else {
        return ClipboardHistory::default();
    };
    // 先解析成 Value 只为读 version：v1 的结构与 v2 不同，必须先分流再反序列化
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        eprintln!(
            "[Kitova] 剪贴板历史解析失败（按空历史处理）{}",
            path.display()
        );
        return ClipboardHistory::default();
    };
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|version| u32::try_from(version).ok());
    match version {
        Some(HISTORY_VERSION) => match serde_json::from_value::<ClipboardHistory>(value) {
            Ok(history) => history,
            Err(e) => {
                eprintln!(
                    "[Kitova] 剪贴板历史解析失败（按空历史处理）{}: {e}",
                    path.display()
                );
                ClipboardHistory::default()
            }
        },
        Some(LEGACY_HISTORY_VERSION) => match serde_json::from_value::<LegacyHistory>(value) {
            Ok(legacy) => legacy.into_current(),
            Err(e) => {
                eprintln!(
                    "[Kitova] 剪贴板历史 v1 迁移失败（按空历史处理）{}: {e}",
                    path.display()
                );
                ClipboardHistory::default()
            }
        },
        other => {
            eprintln!(
                "[Kitova] 剪贴板历史版本不认识（{:?}，期望 {HISTORY_VERSION}，按空历史处理）{}",
                other,
                path.display()
            );
            ClipboardHistory::default()
        }
    }
}

fn save_to(path: &Path, h: &ClipboardHistory) -> Result<(), String> {
    let text = serde_json::to_string_pretty(h).map_err(|e| e.to_string())?;
    // 原子写：截断的历史会被当成空历史，用户刚复制的几条静默消失
    super::atomic::write(path, text)
        .map_err(|e| format!("写入剪贴板历史失败 {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kitova-test-clipboard-{tag}"));
        let _ = fs::remove_dir_all(&d);
        d
    }

    // ---------- 容量 / 淘汰 ----------

    #[test]
    fn capacity_drops_the_oldest_entries() {
        let mut h = ClipboardHistory::new();
        for i in 0..(MAX_ENTRIES + 5) {
            assert!(h.push(&format!("item-{i}"), None, i as i64));
        }
        assert_eq!(h.entries.len(), MAX_ENTRIES);
        assert_eq!(h.entries[0].text, format!("item-{}", MAX_ENTRIES + 4));
        assert_eq!(h.entries[MAX_ENTRIES - 1].text, "item-5");
        assert!(
            !h.entries.iter().any(|e| e.text == "item-4"),
            "最旧的 5 条应被丢弃"
        );
    }

    #[test]
    fn pinned_entries_survive_capacity_eviction() {
        let mut h = ClipboardHistory::new();
        for i in 0..MAX_ENTRIES {
            assert!(h.push(&format!("item-{i}"), None, i as i64));
        }
        // 固定最旧的那条：它必须躲过接下来的一次淘汰
        let oldest_id = h.entries[MAX_ENTRIES - 1].id;
        h.set_pinned(oldest_id, true).unwrap();

        assert!(h.push("fresh", None, 999));
        assert_eq!(h.entries.len(), MAX_ENTRIES, "条数上限仍需收敛");
        assert_eq!(h.entries[0].text, "fresh");
        assert!(
            h.entries.iter().any(|e| e.text == "item-0"),
            "固定项不能被淘汰"
        );
        assert!(
            !h.entries.iter().any(|e| e.text == "item-1"),
            "淘汰应落在队尾最旧的未固定项上"
        );
        assert!(h.entries.iter().any(|e| e.text == "fresh"));
    }

    #[test]
    fn total_bytes_budget_evicts_oldest_unpinned() {
        let mut h = ClipboardHistory::new();
        // 每条正好顶到单条上限：82 条就超过 8 MiB 总预算
        let per_entry = MAX_TEXT_BYTES;
        for i in 0..90u32 {
            let prefix = format!("{i:08}");
            let text = format!("{prefix}{}", "x".repeat(per_entry - prefix.len()));
            assert_eq!(text.len(), per_entry);
            assert!(h.push(&text, None, i as i64));
        }
        assert!(h.entries.len() < 90, "总字节超预算必须淘汰");
        assert!(
            h.total_bytes() <= MAX_TOTAL_BYTES,
            "收敛后仍有 {} 字节 > {MAX_TOTAL_BYTES}",
            h.total_bytes()
        );
        assert!(
            h.entries[0].text.starts_with("00000089"),
            "最新的那条必须留着"
        );
        assert!(
            !h.entries.iter().any(|e| {
                let bytes = e.text.as_bytes();
                bytes.len() >= 8 && &bytes[..8] == b"00000000"
            }),
            "最旧的那条应被淘汰"
        );
    }

    #[test]
    fn only_pinned_entries_may_exceed_limits() {
        let mut h = ClipboardHistory::new();
        // 每条都顶到单条上限并立刻固定：固定项不受总字节预算约束（上限 100 条足够）
        for i in 0..90u32 {
            let prefix = format!("{i:08}");
            let text = format!("{prefix}{}", "x".repeat(MAX_TEXT_BYTES - prefix.len()));
            assert!(h.push(&text, None, i as i64));
            let id = h.entries[0].id;
            h.set_pinned(id, true).unwrap();
        }
        assert!(
            h.total_bytes() > MAX_TOTAL_BYTES,
            "前提：固定项的总量已经超出预算"
        );
        assert_eq!(h.entries.len(), 90, "固定项一个都不能被淘汰");

        assert!(h.push("extra", None, 10_000));
        assert_eq!(
            h.entries.len(),
            91,
            "只剩固定项时允许超限，不能静默丢弃刚复制的内容"
        );
        assert_eq!(h.entries[0].text, "extra", "最新的一条必须留在队首");
        assert!(h.entries.iter().any(|e| e.text.starts_with("00000000")));
    }

    #[test]
    fn pin_limit_is_enforced() {
        let mut h = ClipboardHistory::new();
        for i in 0..(MAX_PINNED + 1) {
            h.push(&format!("item-{i}"), None, i as i64);
        }
        let ids: Vec<u64> = h.entries.iter().map(|e| e.id).collect();
        for id in &ids[..MAX_PINNED] {
            h.set_pinned(*id, true).unwrap();
        }
        let err = h.set_pinned(ids[MAX_PINNED], true).unwrap_err();
        assert!(
            err.contains(&MAX_PINNED.to_string()),
            "错误信息应说明上限：{err}"
        );
        assert!(
            !h.entries
                .iter()
                .any(|e| e.id == ids[MAX_PINNED] && e.pinned),
            "超限的那条不能被固定"
        );

        // 取消一条立刻腾出名额；重复固定同一状态必须幂等成功
        h.set_pinned(ids[0], false).unwrap();
        assert!(
            h.set_pinned(ids[MAX_PINNED], true).is_ok(),
            "空出的名额应可用"
        );
        assert!(
            h.set_pinned(ids[MAX_PINNED], true).is_ok(),
            "对已固定的项重复固定应幂等成功"
        );
        assert!(
            h.set_pinned(ids[0], true).is_err(),
            "名额已满（上限 {MAX_PINNED}），再固定应失败"
        );
    }

    #[test]
    fn set_pinned_is_idempotent_for_missing_id() {
        let mut h = ClipboardHistory::new();
        h.push("a", None, 1);
        assert!(h.set_pinned(9999, true).is_ok(), "前端列表过期不该报错");
        assert_eq!(h.revision, 1, "没有真正变更就不推进 revision");
    }

    // ---------- 去重 / 命中计数 / revision ----------

    #[test]
    fn duplicate_moves_to_top_with_new_id_and_time() {
        let mut h = ClipboardHistory::new();
        assert!(h.push("a", None, 1));
        assert!(h.push("b", None, 2));
        // 最新在前：entries[1] 是 "a"
        let old_id = h.entries[1].id;

        assert!(h.push("a", None, 3));
        assert_eq!(h.entries.len(), 2, "去重上移不能改变长度");
        assert_eq!(h.entries[0].text, "a");
        assert_eq!(h.entries[1].text, "b");
        assert!(h.entries[0].id > old_id, "上移后的条目必须换一个更大的 id");
        assert_eq!(h.entries[0].copied_at, 3, "copiedAt 应刷新为本次复制时刻");
        assert_eq!(h.entries[0].hits, 2, "第二次复制累加 hits");
    }

    #[test]
    fn duplicate_of_top_is_ignored() {
        let mut h = ClipboardHistory::new();
        assert!(h.push("same", None, 10));
        assert!(!h.push("same", None, 20), "与栈顶完全相同应直接丢弃");
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries[0].copied_at, 10, "被丢弃的重复复制不该刷新时间戳");
        assert_eq!(h.entries[0].hits, 1, "被丢弃的重复复制不该累加 hits");
    }

    #[test]
    fn duplicate_keeps_pinned_and_source() {
        let mut h = ClipboardHistory::new();
        assert!(h.push("dup", Some("Code"), 1));
        let id = h.entries[0].id;
        h.set_pinned(id, true).unwrap();
        assert!(h.push("other", None, 2));
        // 从 chrome 里又复制了同一段：固定状态与最初的来源都要沿用
        assert!(h.push("dup", Some("chrome"), 3));

        assert_eq!(h.entries[0].text, "dup");
        assert!(h.entries[0].pinned, "固定项被再次复制仍保持固定");
        assert_eq!(
            h.entries[0].source.as_deref(),
            Some("Code"),
            "来源应沿用旧条目，不被后一次复制的进程改写"
        );
        assert_eq!(h.entries[0].hits, 2);
    }

    #[test]
    fn new_entries_start_unpinned_with_one_hit() {
        let mut h = ClipboardHistory::new();
        h.push("hello", Some("  Code  "), 1);
        assert!(!h.entries[0].pinned);
        assert_eq!(h.entries[0].hits, 1);
        assert_eq!(
            h.entries[0].source.as_deref(),
            Some("Code"),
            "来源两端空白应清掉"
        );

        h.push("from nowhere", None, 2);
        assert_eq!(h.entries[0].source, None, "取不到来源时是 null 而不是空串");
    }

    #[test]
    fn hits_saturate_instead_of_overflowing() {
        let mut h = ClipboardHistory::new();
        h.push("dup", None, 1);
        h.entries[0].hits = u32::MAX;
        h.push("other", None, 2);
        assert!(h.push("dup", None, 3));
        assert_eq!(h.entries[0].hits, u32::MAX, "hits 必须是饱和加法");
    }

    #[test]
    fn revision_increments_on_every_real_change() {
        let mut h = ClipboardHistory::new();
        assert_eq!(h.revision, 0, "新历史从 0 开始");

        assert!(h.push("a", None, 1));
        assert_eq!(h.revision, 1);
        assert!(!h.push("a", None, 2), "与栈顶重复不算变更");
        assert_eq!(h.revision, 1);

        assert!(h.push("b", None, 3));
        assert_eq!(h.revision, 2);
        assert!(h.push("a", None, 4), "去重上移算一次变更");
        assert_eq!(h.revision, 3);

        let id = h.entries[0].id;
        h.set_pinned(id, true).unwrap();
        assert_eq!(h.revision, 4);
        h.set_pinned(id, true).unwrap();
        assert_eq!(h.revision, 4, "重复固定同一状态不算变更");

        let other = h.entries[1].id;
        assert!(h.remove(other));
        assert_eq!(h.revision, 5);
        assert!(!h.remove(other), "删除不存在的条目不推进 revision");
        assert_eq!(h.revision, 5);

        assert_eq!(h.clear(false), 0, "只剩固定项时没有可清的未固定项");
        assert_eq!(h.revision, 5);
        assert_eq!(h.clear(true), 1, "全部清空时连固定项一起删");
        assert_eq!(h.revision, 6);
    }

    #[test]
    fn revision_survives_a_save_load_roundtrip() {
        let dir = tmpdir("revision-roundtrip");
        let file = dir.join("clipboard-history.json");
        let mut h = ClipboardHistory::new();
        h.push("a", None, 1);
        h.push("b", None, 2);
        save_to(&file, &h).unwrap();

        let mut back = load_from(&file);
        assert_eq!(back.revision, 2, "revision 必须从文件续写，而不是归零");
        back.push("c", None, 3);
        assert_eq!(back.revision, 3);
        let _ = fs::remove_dir_all(&dir);
    }

    // ---------- 空白 / 截断 ----------

    #[test]
    fn blank_text_is_rejected() {
        let mut h = ClipboardHistory::new();
        for s in ["", " ", "\t\n  \r\n"] {
            assert!(!h.push(s, None, 1), "空白文本不应入栈: {s:?}");
        }
        assert!(h.entries.is_empty());
    }

    #[test]
    fn overlong_text_truncates_on_char_boundary() {
        let mut h = ClipboardHistory::new();
        // 3 字节汉字：MAX_TEXT_BYTES 落在第 34134 个字符中间（102400 % 3 == 1）
        let long = "汉".repeat(MAX_TEXT_BYTES / 3 + 10);
        assert!(long.len() > MAX_TEXT_BYTES);
        assert!(!long.is_char_boundary(MAX_TEXT_BYTES), "切点应落在字符中间");

        assert!(h.push(&long, None, 1));
        let e = &h.entries[0];
        assert!(e.truncated, "被截断的条目必须标记 truncated");
        assert!(e.text.len() <= MAX_TEXT_BYTES);
        assert_eq!(e.text.len() % 3, 0, "3 字节汉字必须整字保留");
        assert!(e.text.chars().all(|c| c == '汉'), "不能出现替换字符");
    }

    #[test]
    fn exactly_max_bytes_is_not_truncated() {
        let mut h = ClipboardHistory::new();
        // 1 字节 + N 个 3 字节汉字，正好顶到上限：不该算截断
        let exact = format!("a{}", "汉".repeat((MAX_TEXT_BYTES - 1) / 3));
        assert_eq!(exact.len(), MAX_TEXT_BYTES);
        assert!(h.push(&exact, None, 1));
        assert!(!h.entries[0].truncated);
        assert_eq!(h.entries[0].text, exact);
    }

    #[test]
    fn short_text_is_not_truncated() {
        let mut h = ClipboardHistory::new();
        assert!(h.push("hello 世界", None, 1));
        assert!(!h.entries[0].truncated);
        assert_eq!(h.entries[0].text, "hello 世界");
    }

    // ---------- 分类（§3.3 的顺序与阈值） ----------

    #[test]
    fn classify_prefers_json_over_every_other_kind() {
        assert_eq!(classify("{\"a\":1}"), ClipKind::Json);
        assert_eq!(classify("[1, 2, 3]"), ClipKind::Json);
        assert_eq!(
            classify("  {\n  \"a\": 1\n}  "),
            ClipKind::Json,
            "trim 后判定"
        );
        // 以 { 开头但解析不了：落到「含换行 + {」→ code
        assert_eq!(classify("{\n not json }"), ClipKind::Code);
        // 以 [ 开头但解析不了，没有换行 → text
        assert_eq!(classify("[not json]"), ClipKind::Text);
    }

    #[test]
    fn classify_links() {
        assert_eq!(classify("https://example.com/a?b=1"), ClipKind::Link);
        assert_eq!(
            classify("HTTP://EXAMPLE.COM"),
            ClipKind::Link,
            "前缀大小写不敏感"
        );
        assert_eq!(classify("ftp://files.example.com"), ClipKind::Link);
        assert_eq!(classify("www.example.com"), ClipKind::Link);
        assert_eq!(
            classify("https://example.com/has space"),
            ClipKind::Text,
            "内部空白不是链接"
        );
        let too_long = format!("https://example.com/{}", "a".repeat(2048));
        assert_eq!(
            classify(&too_long),
            ClipKind::Text,
            "超过 2048 字符不算链接"
        );
        assert_eq!(
            classify("https://a@b.com"),
            ClipKind::Link,
            "链接判定在邮箱之前"
        );
    }

    #[test]
    fn classify_emails() {
        assert_eq!(classify("someone@example.com"), ClipKind::Email);
        assert_eq!(classify("a.b+c@sub.example.co.uk"), ClipKind::Email);
        assert_eq!(
            classify("someone@localhost"),
            ClipKind::Text,
            "域名必须含点"
        );
        assert_eq!(classify("@example.com"), ClipKind::Text, "local 不能为空");
        assert_eq!(classify("a@b@c.com"), ClipKind::Text, "只能有一个 @");
        assert_eq!(classify("a@.com"), ClipKind::Text, "域名不能以点开头");
        assert_eq!(
            classify("some one@example.com"),
            ClipKind::Text,
            "不能有空白"
        );
    }

    #[test]
    fn classify_colors() {
        for text in ["#fff", "#FFF", "#abcd", "#A1B2C3", "#A1B2C3D4"] {
            assert_eq!(classify(text), ClipKind::Color, "{text}");
        }
        assert_eq!(classify("#fffff"), ClipKind::Text, "5 位十六进制不是颜色");
        assert_eq!(classify("#xyz"), ClipKind::Text, "非十六进制字符不是颜色");
        assert_eq!(classify("rgb(255, 0, 0)"), ClipKind::Color);
        assert_eq!(
            classify("RGBA(0,0,0,.5)"),
            ClipKind::Color,
            "函数名大小写不敏感"
        );
        assert_eq!(classify("hsl(120, 100%, 50%)"), ClipKind::Color);
        assert_eq!(classify("rgb(1,2,3"), ClipKind::Text, "缺右括号不是颜色");
        assert_eq!(classify("rgba(1,\n2)"), ClipKind::Text, "跨行不是颜色");
    }

    #[test]
    fn classify_paths() {
        assert_eq!(classify("C:\\Users\\me\\file.txt"), ClipKind::Path);
        assert_eq!(classify("D:/work/notes.md"), ClipKind::Path);
        assert_eq!(classify("\\\\server\\share\\file.txt"), ClipKind::Path);
        assert_eq!(
            classify("C:\\Program Files\\app\\x.txt"),
            ClipKind::Path,
            "带空格的路径仍然是路径"
        );
        assert_eq!(classify("C:"), ClipKind::Text, "没有分隔符不是路径");
        assert_eq!(
            classify("Users\\me"),
            ClipKind::Text,
            "没有盘符的片段不是路径"
        );
    }

    #[test]
    fn classify_code() {
        assert_eq!(classify("fn main() {\n}\n"), ClipKind::Code);
        assert_eq!(
            classify("#!/usr/bin/env bash"),
            ClipKind::Code,
            "shebang 单行也算代码"
        );
        assert_eq!(classify("SELECT *\nFROM t"), ClipKind::Code);
        assert_eq!(classify("<!-- x -->\n</div>"), ClipKind::Code);
        assert_eq!(
            classify("const a = 1;"),
            ClipKind::Text,
            "单行不判代码：与普通英文没法区分"
        );
        assert_eq!(classify("function f() {}"), ClipKind::Text, "单行不算代码");
    }

    #[test]
    fn classify_everything_else_is_plain_text() {
        assert_eq!(classify("hello world"), ClipKind::Text);
        assert_eq!(classify("今天天气不错"), ClipKind::Text);
        assert_eq!(classify("42"), ClipKind::Text);
    }

    // ---------- 预览（§2.1：空白折叠 + 前 240 字） ----------

    #[test]
    fn preview_collapses_whitespace_and_trims_edges() {
        assert_eq!(preview_of("  a\n\n\t b \r\n c  "), "a b c");
        assert_eq!(preview_of("a\r\nb"), "a b");
        // 连续空白（换行 + 制表 + 空格）合成一个空格，但两个分隔位置各留一个
        assert_eq!(preview_of("已经\n\n复制\t \t的 内容"), "已经 复制 的 内容");
    }

    #[test]
    fn preview_is_capped_at_240_unicode_chars() {
        let preview = preview_of(&"x".repeat(300));
        assert_eq!(preview.chars().count(), PREVIEW_CHARS);
        assert_eq!(preview_of(&"x".repeat(240)).chars().count(), 240);
        assert_eq!(preview_of(&"x".repeat(239)).chars().count(), 239);

        // 中文按字符计：300 个汉字裁到 240 个，而不是 80 个
        let chinese = preview_of(&"汉".repeat(300));
        assert_eq!(chinese.chars().count(), PREVIEW_CHARS);
        assert!(chinese.chars().all(|c| c == '汉'));
    }

    #[test]
    fn preview_space_counts_towards_the_limit() {
        // 折叠出来的空格也占一个字符位：239 个字 + 1 个空格 = 240
        let text = format!("{} {}", "a".repeat(239), "b".repeat(10));
        let preview = preview_of(&text);
        assert_eq!(preview.chars().count(), PREVIEW_CHARS);
        assert!(preview.ends_with(' '), "第 240 个字符是折叠出来的空格");
    }

    #[test]
    fn snapshot_derives_preview_and_text_bytes() {
        let mut h = ClipboardHistory::new();
        h.push(&"汉".repeat(300), Some("Code"), 1234);

        let view = h.snapshot();
        assert_eq!(view.version, HISTORY_VERSION);
        assert_eq!(view.revision, 1);
        let entry = &view.entries[0];
        assert_eq!(entry.preview.chars().count(), PREVIEW_CHARS);
        assert_eq!(entry.text_bytes, 900, "textBytes 是 UTF-8 字节数");
        assert_eq!(entry.source.as_deref(), Some("Code"));
        assert_eq!(entry.hits, 1);
        assert!(!entry.pinned);
        assert_eq!(entry.copied_at, 1234);
    }

    // ---------- 落盘 / 迁移 ----------

    #[test]
    fn load_missing_file_returns_empty_history() {
        let dir = tmpdir("missing");
        let h = load_from(&dir.join("clipboard-history.json"));
        assert!(h.entries.is_empty());
        assert_eq!(h.version, HISTORY_VERSION);
        assert_eq!(h.revision, 0);
    }

    #[test]
    fn load_corrupt_json_returns_empty_without_rewriting() {
        let dir = tmpdir("corrupt");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clipboard-history.json");
        fs::write(&file, "{ not json").unwrap();

        assert!(load_from(&file).entries.is_empty());
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "{ not json",
            "损坏文件不能被 load 顺手覆盖"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_unknown_version_returns_empty_without_rewriting() {
        let dir = tmpdir("version");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clipboard-history.json");
        let raw =
            r#"{"version":99,"entries":[{"id":1,"text":"x","truncated":false,"copiedAt":1}]}"#;
        fs::write(&file, raw).unwrap();

        assert!(load_from(&file).entries.is_empty());
        assert_eq!(fs::read_to_string(&file).unwrap(), raw);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_v1_file_migrates_to_v2_defaults() {
        let dir = tmpdir("migrate");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clipboard-history.json");
        let raw = r#"{"version":1,"entries":[
            {"id":3,"text":"{\"a\":1}","truncated":false,"copiedAt":1000},
            {"id":4,"text":"plain","truncated":true,"copiedAt":900}
        ]}"#;
        fs::write(&file, raw).unwrap();

        let h = load_from(&file);
        assert_eq!(h.version, HISTORY_VERSION, "内存里直接视为 v2");
        assert_eq!(h.revision, 0, "v1 没有 revision，缺省 0");
        assert_eq!(h.entries.len(), 2);
        assert_eq!(h.entries[0].text, "{\"a\":1}");
        assert!(!h.entries[0].pinned);
        assert_eq!(h.entries[0].source, None);
        assert_eq!(h.entries[0].hits, 1, "v1 没有 hits，缺省 1");
        assert_eq!(h.entries[0].kind, ClipKind::Json, "kind 缺失时用文本补算");
        assert_eq!(h.entries[0].copied_at, 1000);
        assert!(h.entries[1].truncated, "v1 的 truncated 要保留");
        assert_eq!(h.entries[1].kind, ClipKind::Text);

        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            raw,
            "load 只迁移到内存，不回写磁盘"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_change_after_migration_writes_v2() {
        let dir = tmpdir("migrate-write");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clipboard-history.json");
        fs::write(
            &file,
            r#"{"version":1,"entries":[{"id":1,"text":"hello","truncated":false,"copiedAt":1}]}"#,
        )
        .unwrap();

        let mut h = load_from(&file);
        h.push("fresh", None, 5);
        save_to(&file, &h).unwrap();

        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(value["version"], 2, "下一次变更按 v2 落盘");
        assert_eq!(value["revision"], 1);
        assert_eq!(value["entries"][0]["text"], "fresh");
        assert_eq!(value["entries"][1]["text"], "hello");
        assert_eq!(value["entries"][1]["kind"], "text", "迁移的条目补算了 kind");
        assert!(value["entries"][0].get("preview").is_none(), "预览不落盘");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_roundtrips() {
        let dir = tmpdir("roundtrip");
        let file = dir.join("clipboard-history.json");
        let mut h = ClipboardHistory::new();
        h.push("一", Some("Code"), 1);
        h.push("二", None, 2);
        let id = h.entries[1].id;
        h.set_pinned(id, true).unwrap();
        h.push("一", Some("chrome"), 3);
        save_to(&file, &h).unwrap();

        let back = load_from(&file);
        assert_eq!(back.version, HISTORY_VERSION);
        assert_eq!(back.revision, h.revision);
        assert_eq!(back.entries, h.entries, "entries 必须逐字段还原");
        assert_eq!(back.snapshot(), h.snapshot(), "派生视图也要一致");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn entries_serialize_as_camel_case_without_derived_fields() {
        let mut h = ClipboardHistory::new();
        // 判定前会 trim，所以「含换行」必须是正文内部的换行
        h.push("import os\nprint(1)", Some("Code"), 7);
        let json = serde_json::to_string(&h).unwrap();
        for expected in [
            "\"version\":2",
            "\"revision\":1",
            "\"id\":1",
            "\"text\":\"import os\\nprint(1)\"",
            "\"truncated\":false",
            "\"pinned\":false",
            "\"source\":\"Code\"",
            "\"kind\":\"code\"",
            "\"hits\":1",
            "\"copiedAt\":7",
        ] {
            assert!(json.contains(expected), "落盘 JSON 缺少 {expected}: {json}");
        }
        assert!(!json.contains("preview"), "preview 不该写进文件: {json}");
        assert!(
            !json.contains("textBytes"),
            "textBytes 不该写进文件: {json}"
        );
    }

    #[test]
    fn snapshot_serializes_ipc_view_with_camel_case() {
        let mut h = ClipboardHistory::new();
        h.push("fn main() {\n}\n", Some("Code"), 7);
        let json = serde_json::to_string(&h.snapshot()).unwrap();
        for expected in [
            "\"preview\":",
            "\"textBytes\":",
            "\"copiedAt\":7",
            "\"kind\":\"code\"",
            "\"hits\":1",
            "\"pinned\":false",
            "\"source\":\"Code\"",
        ] {
            assert!(json.contains(expected), "IPC 视图缺少 {expected}: {json}");
        }
        assert!(!json.contains("\"text\":"), "全文不进列表快照: {json}");
    }

    // ---------- 删除 / 清空 ----------

    #[test]
    fn remove_hits_and_misses() {
        let mut h = ClipboardHistory::new();
        h.push("a", None, 1);
        h.push("b", None, 2);
        let id = h.entries[0].id;

        assert!(h.remove(id));
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries[0].text, "a");
        assert!(!h.remove(id), "重复删除同一条应返回 false");
        assert!(!h.remove(9999));
    }

    #[test]
    fn clear_keeps_pinned_by_default() {
        let mut h = ClipboardHistory::new();
        h.push("keep", None, 1);
        h.push("drop-a", None, 2);
        h.push("drop-b", None, 3);
        let pinned = h.entries[2].id; // 最旧的 "keep"
        h.set_pinned(pinned, true).unwrap();

        assert_eq!(h.clear(false), 2, "只清未固定项");
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries[0].text, "keep");
        assert!(h.entries[0].pinned);
    }

    #[test]
    fn clear_can_include_pinned() {
        let mut h = ClipboardHistory::new();
        h.push("keep", None, 1);
        h.push("other", None, 2);
        let pinned = h.entries[1].id;
        h.set_pinned(pinned, true).unwrap();

        assert_eq!(h.clear(true), 2, "全部清空时返回总条数");
        assert!(h.entries.is_empty());
    }

    #[test]
    fn clear_with_nothing_to_remove_reports_zero() {
        let mut h = ClipboardHistory::new();
        h.push("keep", None, 1);
        let pinned = h.entries[0].id;
        h.set_pinned(pinned, true).unwrap();
        assert_eq!(h.clear(false), 0);
        assert_eq!(h.entries.len(), 1);
    }
}
