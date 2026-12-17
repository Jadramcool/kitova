import type { ClipEntry, ClipKind } from "../types/clipboard";

/**
 * 剪贴板历史窗口的纯逻辑：相对时间、搜索匹配、筛选、时间分组、键位解析、
 * 字节 / 字数格式化、删除后的选中回落。
 *
 * 为什么不写在 `ClipboardView.vue` 里：这些规则全是「给定状态 → 新状态」的纯计算，
 * 长在组件里就只能靠开窗口手点来验证。组件只负责把结论落到 ref / 调宿主命令 ——
 * 与 `lib/featureLauncher.ts` 同一做法（规则与单测在 `clipboard.test.ts`）。
 */

/** 宿主在历史变更后广播的事件名（契约用 `clipboard://` 前缀，不是 EVENTS 里的短横线风格） */
export const CLIPBOARD_EVENT_NEW = "clipboard://new";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/**
 * 相对时间（刚刚 / N 分钟前 / N 小时前 / N 天前）。
 *
 * `now` 可注入：单测不该依赖真实时钟，`Date.now()` 只作缺省值。
 * 未来时间戳（时钟回拨、宿主写入的时间比本机快）按「刚刚」处理 ——
 * 显示「-1 分钟前」比不准更让人怀疑程序坏了。
 */
export function relativeTime(copiedAt: number, now: number = Date.now()): string {
  if (!Number.isFinite(copiedAt)) return "";
  const diff = now - copiedAt;
  if (diff < MINUTE) return "刚刚";
  if (diff < HOUR) return `${Math.floor(diff / MINUTE)} 分钟前`;
  if (diff < DAY) return `${Math.floor(diff / HOUR)} 小时前`;
  return `${Math.floor(diff / DAY)} 天前`;
}

/**
 * 绝对时间（YYYY-MM-DD HH:mm，本地时区）。
 *
 * 预览区的「复制时间」用绝对时间：相对时间适合列表扫视，回查具体时刻时
 * 反而需要能对得上日历与聊天记录。非法时间戳返回空串，不留 `NaN`。
 */
export function absoluteTime(ts: number): string {
  if (!Number.isFinite(ts)) return "";
  const date = new Date(ts);
  if (Number.isNaN(date.getTime())) return "";
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

// ---------- 内容类型：标签 / 图标 / 筛选顺序 ----------

/**
 * 类型标签。键与宿主 `ClipKind` 一一对应，新增类型时这里必须同步，
 * 否则列表会退化成无标签的裸行。
 */
export const CLIP_KIND_LABEL: Record<ClipKind, string> = {
  text: "文本",
  link: "链接",
  email: "邮箱",
  code: "代码",
  json: "JSON",
  color: "颜色",
  path: "路径",
};

/**
 * 类型图标：系统图标字体的码位（不是 emoji，见 docs/UI.md §4）。
 * 选的码位都在 Segoe Fluent Icons / Segoe MDL2 Assets 两套字体里存在
 * （与 `--kt-font-icon` 的 fallback 链一致）。
 */
export const CLIP_KIND_ICON: Record<ClipKind, string> = {
  text: "\ue8d2", // Font / Aa
  link: "\ue71b", // Link
  email: "\ue715", // Mail
  code: "\ue943", // Code
  json: "\ue8a5", // Document
  color: "\ue790", // Color
  path: "\ue8b7", // Folder
};

/** 类型筛选的取值：`all` 表示不按类型过滤 */
export type ClipKindFilter = ClipKind | "all";

/** 类型筛选 chips 的顺序（与契约 §6.1 的列举一致；`all` 固定在最前） */
export const KIND_FILTERS: readonly { value: ClipKindFilter; label: string }[] = [
  { value: "all", label: "全部" },
  { value: "text", label: "文本" },
  { value: "link", label: "链接" },
  { value: "code", label: "代码" },
  { value: "json", label: "JSON" },
  { value: "color", label: "颜色" },
  { value: "path", label: "路径" },
  { value: "email", label: "邮箱" },
];

/**
 * 预览正文是否用等宽字体。
 *
 * 只有 code / json 需要：等宽让缩进和括号对得上；链接、路径用正文比例字体
 * 更易读（长 URL 本来就会被 `word-break` 折行）。
 */
export function usesMonospace(kind: ClipKind): boolean {
  return kind === "code" || kind === "json";
}

// ---------- 搜索与筛选 ----------

/**
 * 搜索匹配：**大小写不敏感的子串**，范围是宿主给的 `preview` 与来源进程名。
 *
 * 只搜 `preview`（前 240 字）是契约内的既有容量：全文在预览区按需拉，
 * 但搜索不往返宿主，长文本深处的词搜不到属于已知限制（见模块文档 §9）。
 * 空查询（含纯空白）视为「不过滤」。
 */
export function matchesQuery(entry: ClipEntry, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (needle === "") return true;
  if (entry.preview.toLowerCase().includes(needle)) return true;
  if (entry.source !== null && entry.source.toLowerCase().includes(needle)) return true;
  return false;
}

/** 列表的筛选条件：三项之间是 AND，彼此叠加 */
export interface ClipFilter {
  /** 搜索词（匹配 preview 与 source） */
  query?: string;
  /** 类型筛选，`all` 为不过滤 */
  kind?: ClipKindFilter;
  /** 只看固定项 */
  pinnedOnly?: boolean;
}

/** 按搜索词 + 类型 + 固定筛选（AND），保持宿主给的时间倒序 */
export function filterEntries(entries: ClipEntry[], filter: ClipFilter = {}): ClipEntry[] {
  const { query = "", kind = "all", pinnedOnly = false } = filter;
  return entries.filter(
    (entry) =>
      (kind === "all" || entry.kind === kind) &&
      (!pinnedOnly || entry.pinned) &&
      matchesQuery(entry, query),
  );
}

// ---------- 时间分组 ----------

export type ClipGroupKey = "pinned" | "today" | "yesterday" | "earlier";

/** 分组标题文案 */
export const CLIP_GROUP_LABEL: Record<ClipGroupKey, string> = {
  pinned: "已固定",
  today: "今天",
  yesterday: "昨天",
  earlier: "更早",
};

/** 一组列表行（分组顺序由 `groupEntries` 保证） */
export interface ClipGroup {
  key: ClipGroupKey;
  label: string;
  entries: ClipEntry[];
}

/** 某个时间戳当天零点（本地时区）的毫秒数 */
function startOfLocalDay(ts: number): number {
  const date = new Date(ts);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/**
 * 按「已固定 / 今天 / 昨天 / 更早」分组。
 *
 * 关键口径：
 * - 固定项**只出现在「已固定」组**，不在时间组里重复（否则同一条记录出现两次，
 *   按 Alt+N 取第 N 条时会指到两行中的一行，用户无法预测）；
 * - 今天 / 昨天按**本地日历日**判断，不是「距今 24 小时」—— 凌晨 00:10 复制的东西
 *   在 23:50 时属于「今天」，哪怕只隔了 23 小时；
 * - 空组不返回；组内保持输入顺序（宿主已按 copiedAt 倒序）；
 * - 未来时间戳（时钟回拨）归入「今天」，不制造「明天」组。
 */
export function groupEntries(entries: ClipEntry[], now: number = Date.now()): ClipGroup[] {
  if (entries.length === 0) return [];

  const todayStart = startOfLocalDay(now);
  const yesterday = new Date(todayStart);
  // 用 setDate(-1) 而不是减 24h：跨夏令时时「昨天零点」不一定是 24 小时前
  yesterday.setDate(yesterday.getDate() - 1);
  const yesterdayStart = yesterday.getTime();

  const buckets: Record<ClipGroupKey, ClipEntry[]> = {
    pinned: [],
    today: [],
    yesterday: [],
    earlier: [],
  };

  for (const entry of entries) {
    if (entry.pinned) {
      buckets.pinned.push(entry);
      continue;
    }
    const day = startOfLocalDay(entry.copiedAt);
    if (day >= todayStart) buckets.today.push(entry);
    else if (day >= yesterdayStart) buckets.yesterday.push(entry);
    else buckets.earlier.push(entry);
  }

  const order: ClipGroupKey[] = ["pinned", "today", "yesterday", "earlier"];
  const groups: ClipGroup[] = [];
  for (const key of order) {
    const list = buckets[key];
    if (list.length > 0) groups.push({ key, label: CLIP_GROUP_LABEL[key], entries: list });
  }
  return groups;
}

// ---------- 选中项回落 ----------

/**
 * 选中项失效时的回落：优先保住原 id（刷新 / 固定后选中项不该跳走），
 * 否则落到当前可见第一条；没有可见项时返回 null。
 *
 * 用 **id** 而不是下标是这一版的关键：新记录插在最前、固定项移到分组首、
 * 搜索改变可见集，都会让下标整体错位；按 id 保住才符合「我看的是这一条」。
 */
export function resolveSelection(
  visibleIds: readonly number[],
  preferredId: number | null,
): number | null {
  if (visibleIds.length === 0) return null;
  if (preferredId !== null && visibleIds.includes(preferredId)) return preferredId;
  return visibleIds[0];
}

/**
 * 删除一条之后的选中回落。
 *
 * `visibleIds` 是**删除前**的可见顺序。规则：留在原位置 —— 也就是自动选中
 * 刚删那条的「下一条」，连按 Delete 能一路往下删；删到末尾退到新的末位；
 * 删空返回 null。`removedId` 不在列表里（列表已过期）时回到第一条。
 */
export function nextSelectionAfterRemove(
  visibleIds: readonly number[],
  removedId: number,
): number | null {
  const index = visibleIds.indexOf(removedId);
  const rest = visibleIds.filter((id) => id !== removedId);
  if (rest.length === 0) return null;
  if (index < 0) return rest[0];
  return rest[Math.min(index, rest.length - 1)];
}

// ---------- 格式化 ----------

const BYTE_UNITS = ["B", "KB", "MB", "GB"] as const;

/**
 * 字节数 → 人类可读（`240 B` / `1.2 KB` / `3 MB`）。
 *
 * 保留一位小数并去掉多余的 `.0`：列表 / 预览里的数字要短，
 * `1.0 KB` 比 `1 KB` 多占一个字符却没有任何信息量。
 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const rounded = unit === 0 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${BYTE_UNITS[unit]}`;
}

/** 正文统计 */
export interface TextStats {
  /** 字符数（按 Unicode 码点计，emoji 算一个） */
  chars: number;
  /** 行数：空串为 0，其余按 `\r\n` / `\r` / `\n` 分行 */
  lines: number;
}

/**
 * 预览区的「字数 / 行数」。
 *
 * 按码点而不是 UTF-16 单元计数：`String#length` 会把 emoji 与部分汉字算成 2，
 * 用户按字数核对时会越看越不对。行数用三种换行符一起切，避免 Windows 剪贴板
 * 带来的 `\r\n` 被当成两行。
 */
export function textStats(text: string): TextStats {
  if (text === "") return { chars: 0, lines: 0 };
  let chars = 0;
  let lines = 1;
  const len = text.length;
  for (let i = 0; i < len;) {
    const code = text.charCodeAt(i);
    if (code === 0x0d) {
      chars += 1;
      lines += 1;
      i += i + 1 < len && text.charCodeAt(i + 1) === 0x0a ? 2 : 1;
      continue;
    }
    if (code === 0x0a) {
      chars += 1;
      lines += 1;
      i += 1;
      continue;
    }
    if (code >= 0xd800 && code <= 0xdbff && i + 1 < len) {
      const next = text.charCodeAt(i + 1);
      if (next >= 0xdc00 && next <= 0xdfff) {
        chars += 1;
        i += 2;
        continue;
      }
    }
    chars += 1;
    i += 1;
  }
  return { chars, lines };
}

// ---------- 键位解析 ----------

/** 一次按键的结论 */
export type ClipAction =
  /** 把选中项移到第 index 条（不循环，边界停住） */
  | { kind: "move"; index: number }
  /** 复制第 index 条（Enter / Alt+N 共用） */
  | { kind: "copy"; index: number }
  /** 复制第 index 条并删除所有空白（Ctrl+Enter） */
  | { kind: "copy-stripped"; index: number }
  /** 固定 / 取消固定选中项 */
  | { kind: "toggle-pin" }
  /** 删除选中项 */
  | { kind: "remove" }
  /** 聚焦搜索框并全选 */
  | { kind: "focus-search" }
  /** 清空搜索词（再按一次 Esc 才关窗） */
  | { kind: "clear-search" }
  /** 关窗（隐藏，不退出宿主） */
  | { kind: "close" }
  /** 这个键不归我管（不 preventDefault，放行给系统 / WebView 默认行为） */
  | { kind: "ignore" };

/** `resolveKey` 的上下文：一次键盘事件里与「该不该拦」有关的全部信息 */
export interface KeyContext {
  /** `KeyboardEvent.key` */
  key: string;
  ctrl?: boolean;
  alt?: boolean;
  meta?: boolean;
  shift?: boolean;
  /** 焦点是否在输入框 / 可编辑区里（Delete 的语义由此区分） */
  inInput?: boolean;
  /** 当前选中项下标；没有选中项为负数 */
  index: number;
  /** 当前可见条数 */
  count: number;
  /** 搜索框里是否有内容：Esc 先清空搜索，再关窗 */
  hasQuery?: boolean;
}

/**
 * 把一次按键理解成结论（键位见模块文档 §6.2）。
 *
 * 几条刻意的取舍：
 * - **箭头不循环**：这是时间序历史，从最新跳回最老会让用户失去方向感，
 *   而 Enter 就是写回剪贴板，跳错的代价更大；
 * - **带 Ctrl / Alt / Meta 的其他组合一律放行**：`Ctrl+C`、`Ctrl+↑` 是系统与
 *   WebView 的既有语义，这个窗口不该抢；只精确匹配契约里的几条；
 * - **Delete 在输入框里不生效**（输入框自己要删字符），但 `Shift+Delete`
 *   在任意焦点下都删 —— 那是明确想删记录；
 * - 空列表只处理 Esc / Ctrl+F：没有可操作对象时不吞按键。
 */
export function resolveKey(context: KeyContext): ClipAction {
  const {
    key,
    ctrl = false,
    alt = false,
    meta = false,
    shift = false,
    inInput = false,
    index,
    count,
    hasQuery = false,
  } = context;

  // Esc：不受列表是否为空影响 —— 窗口没有系统标题栏，它是唯一的键盘关窗方式
  if (!ctrl && !alt && !meta && key === "Escape") {
    return hasQuery ? { kind: "clear-search" } : { kind: "close" };
  }
  // Ctrl+F：重新聚焦搜索，同样不受空列表影响
  if (ctrl && !alt && !meta && !shift && (key === "f" || key === "F")) {
    return { kind: "focus-search" };
  }
  // Ctrl+P：固定 / 取消固定
  if (ctrl && !alt && !meta && !shift && (key === "p" || key === "P")) {
    return count > 0 ? { kind: "toggle-pin" } : { kind: "ignore" };
  }
  // Ctrl+Enter：去空格复制。放在「带修饰键一律放行」之前 —— 这是本窗口自己的组合
  if (ctrl && !alt && !meta && !shift && key === "Enter") {
    if (count <= 0) return { kind: "ignore" };
    return {
      kind: "copy-stripped",
      index: index < 0 ? 0 : Math.min(index, count - 1),
    };
  }
  // Alt+1…9：复制当前可见列表第 N 条（跳过固定分组之外的额外修饰键组合）
  if (alt && !ctrl && !meta && !shift && /^[1-9]$/.test(key)) {
    const target = Number(key) - 1;
    return target < count ? { kind: "copy", index: target } : { kind: "ignore" };
  }
  // 其余带修饰键的组合：放行
  if (ctrl || alt || meta) return { kind: "ignore" };

  if (count <= 0) return { kind: "ignore" };

  const current = index < 0 ? 0 : Math.min(index, count - 1);
  switch (key) {
    case "ArrowUp":
      // 没有选中项时，第一次按 ↑ 落在第一条（而不是「第一条再往上」）
      return { kind: "move", index: index <= 0 ? 0 : current - 1 };
    case "ArrowDown":
      return { kind: "move", index: index < 0 ? 0 : Math.min(current + 1, count - 1) };
    // Home / End 在搜索框里是「光标到行首 / 行尾」的既有语义，不能抢；
    // 焦点不在输入框时才当作列表导航
    case "Home":
      return inInput ? { kind: "ignore" } : { kind: "move", index: 0 };
    case "End":
      return inInput ? { kind: "ignore" } : { kind: "move", index: count - 1 };
    case "Enter":
      return { kind: "copy", index: current };
    case "Delete":
      if (!shift && inInput) return { kind: "ignore" };
      return { kind: "remove" };
    default:
      return { kind: "ignore" };
  }
}
