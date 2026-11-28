import { describe, expect, it } from "vitest";

import {
  CLIP_KIND_ICON,
  CLIP_KIND_LABEL,
  CLIPBOARD_EVENT_NEW,
  KIND_FILTERS,
  absoluteTime,
  filterEntries,
  formatBytes,
  groupEntries,
  matchesQuery,
  nextSelectionAfterRemove,
  relativeTime,
  resolveKey,
  resolveSelection,
  textStats,
  usesMonospace,
  type KeyContext,
} from "./clipboard";
import type { ClipEntry, ClipKind } from "../types/clipboard";

/** 造一条历史：只写测试关心的字段，其余给稳定缺省值 */
function entry(overrides: Partial<ClipEntry> = {}): ClipEntry {
  return {
    id: overrides.id ?? 1,
    preview: overrides.preview ?? "示例文本",
    textBytes: overrides.textBytes ?? 8,
    truncated: overrides.truncated ?? false,
    pinned: overrides.pinned ?? false,
    source: overrides.source ?? null,
    hits: overrides.hits ?? 1,
    kind: overrides.kind ?? "text",
    copiedAt: overrides.copiedAt ?? 0,
  };
}

/** 键位上下文缺省值：大多数用例只关心其中一两项 */
function key(partial: Partial<KeyContext> & Pick<KeyContext, "key">): KeyContext {
  return { index: 0, count: 3, ...partial };
}

describe("CLIPBOARD_EVENT_NEW —— 事件名与宿主契约一致", () => {
  it("是 clipboard://new", () => {
    expect(CLIPBOARD_EVENT_NEW).toBe("clipboard://new");
  });
});

describe("relativeTime —— 相对时间分级", () => {
  /** 固定「现在」：从 2024-01-01 00:00:00 UTC 起算，断言不随真实时钟漂移 */
  const now = Date.UTC(2024, 0, 1);

  it("不足 1 分钟显示「刚刚」", () => {
    expect(relativeTime(now - 59_000, now)).toBe("刚刚");
    expect(relativeTime(now, now)).toBe("刚刚");
  });

  it("未来时间戳（时钟回拨）也显示「刚刚」，不出现负数", () => {
    expect(relativeTime(now + 5 * 60_000, now)).toBe("刚刚");
  });

  it("1 分钟 ~ 59 分钟按分钟计，且向下取整", () => {
    expect(relativeTime(now - 60_000, now)).toBe("1 分钟前");
    expect(relativeTime(now - 3 * 60_000 - 1_000, now)).toBe("3 分钟前");
    expect(relativeTime(now - 59 * 60_000, now)).toBe("59 分钟前");
  });

  it("满 1 小时进位到小时，满 24 小时进位到天", () => {
    expect(relativeTime(now - 60 * 60_000, now)).toBe("1 小时前");
    expect(relativeTime(now - 24 * 60 * 60_000, now)).toBe("1 天前");
    expect(relativeTime(now - 5 * 24 * 60 * 60_000, now)).toBe("5 天前");
  });

  it("非数字输入返回空串（不留「NaN 天前」）", () => {
    expect(relativeTime(Number.NaN, now)).toBe("");
  });
});

describe("absoluteTime —— 预览区的绝对时间", () => {
  it("按本地时间格式化为 YYYY-MM-DD HH:mm", () => {
    const ts = new Date(2024, 0, 5, 9, 7, 0).getTime();
    expect(absoluteTime(ts)).toBe("2024-01-05 09:07");
  });

  it("非法时间戳返回空串", () => {
    expect(absoluteTime(Number.NaN)).toBe("");
    expect(absoluteTime(Number.POSITIVE_INFINITY)).toBe("");
  });
});

describe("类型元数据 —— 每个 ClipKind 都有标签与图标", () => {
  const kinds: ClipKind[] = ["text", "link", "email", "code", "json", "color", "path"];

  it("标签非空、图标是单个私有区字符（图标字体码位，不是 emoji）", () => {
    for (const kind of kinds) {
      expect(CLIP_KIND_LABEL[kind]).toBeTruthy();
      const icon = CLIP_KIND_ICON[kind];
      expect(icon.length).toBe(1);
      expect(icon.charCodeAt(0)).toBeGreaterThanOrEqual(0xe000);
    }
  });

  it("筛选 chips 覆盖全部类型 + 全部，顺序与契约 §6.1 一致", () => {
    expect(KIND_FILTERS.map((f) => f.value)).toEqual([
      "all",
      "text",
      "link",
      "code",
      "json",
      "color",
      "path",
      "email",
    ]);
    expect(new Set(KIND_FILTERS.map((f) => f.value))).toEqual(new Set(["all", ...kinds]));
  });

  it("只有代码 / JSON 用等宽正文", () => {
    expect(usesMonospace("code")).toBe(true);
    expect(usesMonospace("json")).toBe(true);
    expect(usesMonospace("text")).toBe(false);
    expect(usesMonospace("link")).toBe(false);
  });
});

describe("matchesQuery —— 大小写不敏感子串匹配", () => {
  it("空查询（含纯空白）全通过", () => {
    expect(matchesQuery(entry({ preview: "abc" }), "")).toBe(true);
    expect(matchesQuery(entry({ preview: "abc" }), "   ")).toBe(true);
  });

  it("匹配 preview，大小写不敏感", () => {
    const e = entry({ preview: "Hello Kitova" });
    expect(matchesQuery(e, "hello")).toBe(true);
    expect(matchesQuery(e, "KITOVA")).toBe(true);
    expect(matchesQuery(e, "kitova")).toBe(true);
    expect(matchesQuery(e, "nope")).toBe(false);
  });

  it("匹配来源进程名，大小写不敏感", () => {
    const e = entry({ preview: "abc", source: "Code" });
    expect(matchesQuery(e, "code")).toBe(true);
    expect(matchesQuery(e, "cOdE")).toBe(true);
    expect(matchesQuery(e, "chrome")).toBe(false);
  });

  it("source 为 null 时不匹配、也不抛错", () => {
    const e = entry({ preview: "abc", source: null });
    expect(matchesQuery(e, "null")).toBe(false);
    expect(matchesQuery(e, "abc")).toBe(true);
  });
});

describe("filterEntries —— 搜索 / 类型 / 固定叠加", () => {
  const entries = [
    entry({ id: 1, preview: "https://a.dev", source: "chrome", kind: "link" }),
    entry({ id: 2, preview: "const a = 1;", source: "Code", kind: "code", pinned: true }),
    entry({ id: 3, preview: "a@b.co", source: null, kind: "email" }),
    entry({ id: 4, preview: "colors #fff", source: "Photoshop", kind: "color", pinned: true }),
  ];

  it("无条件时原样返回（保持宿主顺序，不重新排序）", () => {
    expect(filterEntries(entries).map((e) => e.id)).toEqual([1, 2, 3, 4]);
  });

  it("类型筛选只留同类", () => {
    expect(filterEntries(entries, { kind: "code" }).map((e) => e.id)).toEqual([2]);
  });

  it("「固定」筛选只留 pinned", () => {
    expect(filterEntries(entries, { pinnedOnly: true }).map((e) => e.id)).toEqual([2, 4]);
  });

  it("搜索与类型、固定是 AND 叠加", () => {
    expect(filterEntries(entries, { query: "a", kind: "link" }).map((e) => e.id)).toEqual([1]);
    expect(filterEntries(entries, { query: "code", kind: "link" })).toEqual([]);
    expect(filterEntries(entries, { query: "code", pinnedOnly: true }).map((e) => e.id)).toEqual([
      2,
    ]);
  });

  it("搜索可命中来源进程名", () => {
    expect(filterEntries(entries, { query: "photoshop" }).map((e) => e.id)).toEqual([4]);
  });
});

describe("groupEntries —— 已固定 / 今天 / 昨天 / 更早", () => {
  /** 本地时间构造，避免测试受运行机器时区影响 */
  const at = (day: number, hour: number, minute = 0) =>
    new Date(2024, 0, day, hour, minute, 0).getTime();
  const now = at(15, 12);

  it("固定项只进「已固定」组，不在时间组重复", () => {
    const pinnedToday = entry({ id: 1, pinned: true, copiedAt: at(15, 9) });
    const normalToday = entry({ id: 2, copiedAt: at(15, 10) });
    const groups = groupEntries([pinnedToday, normalToday], now);

    expect(groups.map((g) => g.key)).toEqual(["pinned", "today"]);
    expect(groups[0].entries.map((e) => e.id)).toEqual([1]);
    expect(groups[1].entries.map((e) => e.id)).toEqual([2]);
  });

  it("今天 / 昨天 / 更早按本地日历日划分（跨零点也算昨天）", () => {
    const today = entry({ id: 1, copiedAt: at(15, 0, 1) });
    const yesterday = entry({ id: 2, copiedAt: at(14, 23, 59) });
    const earlier = entry({ id: 3, copiedAt: at(13, 23, 59) });
    const groups = groupEntries([today, yesterday, earlier], now);

    expect(groups.map((g) => [g.key, g.entries.map((e) => e.id)])).toEqual([
      ["today", [1]],
      ["yesterday", [2]],
      ["earlier", [3]],
    ]);
  });

  it("未来时间戳（时钟回拨）归入今天", () => {
    const tomorrow = entry({ id: 1, copiedAt: at(16, 1) });
    expect(groupEntries([tomorrow], now).map((g) => g.key)).toEqual(["today"]);
  });

  it("空组不返回", () => {
    expect(groupEntries([entry({ id: 1, copiedAt: at(15, 8) })], now).map((g) => g.key)).toEqual([
      "today",
    ]);
    expect(groupEntries([], now)).toEqual([]);
  });

  it("组内保持输入顺序（宿主已按 copiedAt 倒序）", () => {
    const older = entry({ id: 1, copiedAt: at(13, 8) });
    const newer = entry({ id: 2, copiedAt: at(13, 9) });
    expect(groupEntries([newer, older], now)[0].entries.map((e) => e.id)).toEqual([2, 1]);
  });

  it("分组标题取固定文案，且组数与原条目数无关", () => {
    const groups = groupEntries(
      [entry({ id: 1, pinned: true, copiedAt: at(10, 8) }), entry({ id: 2, copiedAt: at(15, 8) })],
      now,
    );
    expect(groups.map((g) => g.label)).toEqual(["已固定", "今天"]);
  });
});

describe("resolveSelection —— 刷新 / 筛选后保住选中项", () => {
  it("原 id 仍在可见集里就保留", () => {
    expect(resolveSelection([3, 5, 9], 5)).toBe(5);
  });

  it("原 id 已不在（被淘汰 / 被筛掉）时落到可见第一条", () => {
    expect(resolveSelection([3, 5, 9], 7)).toBe(3);
  });

  it("没有选中项时选第一条；没有可见项时返回 null", () => {
    expect(resolveSelection([3, 5], null)).toBe(3);
    expect(resolveSelection([], 5)).toBeNull();
    expect(resolveSelection([], null)).toBeNull();
  });
});

describe("nextSelectionAfterRemove —— 删除后的选中回落", () => {
  it("删中间一条：选中留在原位，即自动指向下一条", () => {
    expect(nextSelectionAfterRemove([1, 2, 3], 2)).toBe(3);
  });

  it("删第一条：指向新的第一条", () => {
    expect(nextSelectionAfterRemove([1, 2, 3], 1)).toBe(2);
  });

  it("删最后一条：退到新的末位", () => {
    expect(nextSelectionAfterRemove([1, 2, 3], 3)).toBe(2);
  });

  it("删光：没有选中项", () => {
    expect(nextSelectionAfterRemove([7], 7)).toBeNull();
    expect(nextSelectionAfterRemove([], 7)).toBeNull();
  });

  it("要删的 id 已不在列表里（列表过期）：回到第一条", () => {
    expect(nextSelectionAfterRemove([1, 2, 3], 9)).toBe(1);
  });
});

describe("formatBytes —— 字节格式化", () => {
  it("0 / 负数 / 非数字都归为 0 B", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-5)).toBe("0 B");
    expect(formatBytes(Number.NaN)).toBe("0 B");
  });

  it("B / KB / MB 分级，并去掉多余的 .0", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(240 * 1024)).toBe("240 KB");
    expect(formatBytes(1024 * 1024)).toBe("1 MB");
    expect(formatBytes(1024 * 1024 * 2.5)).toBe("2.5 MB");
  });
});

describe("textStats —— 字数 / 行数", () => {
  it("空串是 0 字 0 行", () => {
    expect(textStats("")).toEqual({ chars: 0, lines: 0 });
  });

  it("单行文本按码点计字", () => {
    expect(textStats("abc")).toEqual({ chars: 3, lines: 1 });
    expect(textStats("😀😀")).toEqual({ chars: 2, lines: 1 });
  });

  it("\\n / \\r\\n / \\r 都算换行，且不重复计数", () => {
    expect(textStats("a\nb")).toEqual({ chars: 3, lines: 2 });
    expect(textStats("a\r\nb")).toEqual({ chars: 3, lines: 2 });
    expect(textStats("a\rb")).toEqual({ chars: 3, lines: 2 });
    expect(textStats("a\nb\nc")).toEqual({ chars: 5, lines: 3 });
  });
});

describe("resolveKey —— 键位映射", () => {
  it("Esc：有搜索词先清空，没有则关窗；不受空列表影响", () => {
    expect(resolveKey(key({ key: "Escape", hasQuery: true }))).toEqual({
      kind: "clear-search",
    });
    expect(resolveKey(key({ key: "Escape", hasQuery: false }))).toEqual({ kind: "close" });
    expect(resolveKey(key({ key: "Escape", count: 0, hasQuery: false }))).toEqual({
      kind: "close",
    });
    expect(resolveKey(key({ key: "Escape", count: 0, hasQuery: true }))).toEqual({
      kind: "clear-search",
    });
  });

  it("Ctrl+F 聚焦搜索；Ctrl+Shift+F 属于其他组合，放行", () => {
    expect(resolveKey(key({ key: "f", ctrl: true }))).toEqual({ kind: "focus-search" });
    expect(resolveKey(key({ key: "F", ctrl: true, count: 0 }))).toEqual({
      kind: "focus-search",
    });
    expect(resolveKey(key({ key: "f", ctrl: true, shift: true }))).toEqual({ kind: "ignore" });
  });

  it("Ctrl+P 固定 / 取消固定；空列表不吞键", () => {
    expect(resolveKey(key({ key: "p", ctrl: true }))).toEqual({ kind: "toggle-pin" });
    expect(resolveKey(key({ key: "P", ctrl: true }))).toEqual({ kind: "toggle-pin" });
    expect(resolveKey(key({ key: "p", ctrl: true, count: 0 }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "p", ctrl: true, shift: true }))).toEqual({ kind: "ignore" });
  });

  it("Alt+1…9 复制第 N 条；越界或空列表放行", () => {
    expect(resolveKey(key({ key: "1", alt: true }))).toEqual({ kind: "copy", index: 0 });
    expect(resolveKey(key({ key: "3", alt: true }))).toEqual({ kind: "copy", index: 2 });
    expect(resolveKey(key({ key: "4", alt: true }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "0", alt: true }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "1", alt: true, count: 0 }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "1", alt: true, ctrl: true }))).toEqual({ kind: "ignore" });
  });

  it("其他 Ctrl / Alt / Meta 组合一律放行（Ctrl+C、Ctrl+↑、Meta+Enter）", () => {
    expect(resolveKey(key({ key: "c", ctrl: true }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "ArrowDown", ctrl: true }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "ArrowDown", alt: true }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "Enter", meta: true }))).toEqual({ kind: "ignore" });
  });

  it("↑↓ 移动且到边界停住，不循环", () => {
    expect(resolveKey(key({ key: "ArrowDown", index: 0 }))).toEqual({ kind: "move", index: 1 });
    expect(resolveKey(key({ key: "ArrowUp", index: 2 }))).toEqual({ kind: "move", index: 1 });
    expect(resolveKey(key({ key: "ArrowUp", index: 0 }))).toEqual({ kind: "move", index: 0 });
    expect(resolveKey(key({ key: "ArrowDown", index: 2 }))).toEqual({ kind: "move", index: 2 });
  });

  it("没有选中项时按 ↑↓ 落在第一条", () => {
    expect(resolveKey(key({ key: "ArrowDown", index: -1 }))).toEqual({ kind: "move", index: 0 });
    expect(resolveKey(key({ key: "ArrowUp", index: -1 }))).toEqual({ kind: "move", index: 0 });
  });

  it("Home / End 跳到首条 / 末条", () => {
    expect(resolveKey(key({ key: "Home", index: 2 }))).toEqual({ kind: "move", index: 0 });
    expect(resolveKey(key({ key: "End", index: 0 }))).toEqual({ kind: "move", index: 2 });
  });

  it("输入框内 Home / End 留给输入框（光标移动），不抢列表导航", () => {
    expect(resolveKey(key({ key: "Home", index: 2, inInput: true }))).toEqual({
      kind: "ignore",
    });
    expect(resolveKey(key({ key: "End", index: 0, inInput: true }))).toEqual({
      kind: "ignore",
    });
  });

  it("Enter 复制选中项（无选中时复制第一条）", () => {
    expect(resolveKey(key({ key: "Enter", index: 1 }))).toEqual({ kind: "copy", index: 1 });
    expect(resolveKey(key({ key: "Enter", index: -1 }))).toEqual({ kind: "copy", index: 0 });
  });

  it("Ctrl+Enter 去空格复制；无选中时取第一条，空列表不吞键", () => {
    expect(resolveKey(key({ key: "Enter", ctrl: true, index: 1 }))).toEqual({
      kind: "copy-stripped",
      index: 1,
    });
    expect(resolveKey(key({ key: "Enter", ctrl: true, index: -1 }))).toEqual({
      kind: "copy-stripped",
      index: 0,
    });
    expect(resolveKey(key({ key: "Enter", ctrl: true, count: 0, index: -1 }))).toEqual({
      kind: "ignore",
    });
    // Ctrl+Shift+Enter 不属于契约，放行
    expect(resolveKey(key({ key: "Enter", ctrl: true, shift: true }))).toEqual({
      kind: "ignore",
    });
  });

  it("Delete 删除；焦点在输入框内时不删（Shift+Delete 例外）", () => {
    expect(resolveKey(key({ key: "Delete", index: 1 }))).toEqual({ kind: "remove" });
    expect(resolveKey(key({ key: "Delete", index: 1, inInput: true }))).toEqual({
      kind: "ignore",
    });
    expect(resolveKey(key({ key: "Delete", index: 1, inInput: true, shift: true }))).toEqual({
      kind: "remove",
    });
    expect(resolveKey(key({ key: "Delete", index: 1, shift: true }))).toEqual({ kind: "remove" });
  });

  it("空列表只处理 Esc / Ctrl+F，其余不吞键", () => {
    for (const k of ["ArrowUp", "ArrowDown", "Home", "End", "Enter", "Delete"]) {
      expect(resolveKey(key({ key: k, count: 0, index: -1 }))).toEqual({ kind: "ignore" });
    }
  });

  it("无关按键放行（字母、Tab、F5）", () => {
    expect(resolveKey(key({ key: "a" }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "Tab" }))).toEqual({ kind: "ignore" });
    expect(resolveKey(key({ key: "F5" }))).toEqual({ kind: "ignore" });
  });
});
