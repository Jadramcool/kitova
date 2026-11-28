import { describe, expect, it } from "vitest";

import type { CatalogEntry } from "../types/toolbox";
import {
  KIND_LABEL,
  countByKind,
  countHidden,
  countPending,
  filterEntries,
  groupByOrigin,
  visibleEntries,
} from "./catalog";

interface Opts {
  kind?: string;
  origin?: string;
  description?: string;
  system?: boolean;
  enabled?: boolean;
  authorized?: boolean;
}

function entry(name: string, o: Opts = {}): CatalogEntry {
  return {
    key: `plugin:p:${name}`,
    source: { pluginId: "p", featureId: name },
    name,
    icon: null,
    description: o.description ?? "",
    kind: o.kind ?? "action",
    origin: o.origin ?? "某插件",
    system: o.system ?? false,
    enabled: o.enabled ?? true,
    authorized: o.authorized ?? true,
    entry: null,
    permissions: [],
    quickInput: [],
    host: false,
    pluginVersion: "0.1.0",
    runnable: true,
  };
}

describe("visibleEntries", () => {
  it("已授权且未被移出的才显示", () => {
    const list = [entry("a"), entry("b", { enabled: false }), entry("c", { authorized: false })];
    expect(visibleEntries(list).map((e) => e.name)).toEqual(["a"]);
  });

  it("两个条件都要满足才行", () => {
    const list = [entry("a", { enabled: false, authorized: false })];
    expect(visibleEntries(list)).toEqual([]);
  });
});

describe("countHidden / countPending", () => {
  const list = [
    entry("a"),
    entry("b", { enabled: false }),
    entry("c", { authorized: false }),
    entry("d", { enabled: false, authorized: false }),
  ];

  it("hidden 数的是被移出工具箱的", () => {
    expect(countHidden(list)).toBe(2);
  });

  it("pending 数的是未授权的", () => {
    expect(countPending(list)).toBe(2);
  });

  it("两者可以重叠（未授权 + 已移出算两处）", () => {
    expect(countHidden(list) + countPending(list)).toBe(4);
  });
});

describe("filterEntries", () => {
  const list = [
    entry("剪贴板历史", { kind: "widget", origin: "系统工具", system: true }),
    entry("置顶窗口", { kind: "action", origin: "系统工具", system: true }),
    entry("密码生成器", { kind: "action", origin: "Hello 插件", description: "生成随机密码" }),
  ];

  it("空关键字 + all → 原样", () => {
    expect(filterEntries(list, "", "all")).toHaveLength(3);
    expect(filterEntries(list, "   ", "all")).toHaveLength(3);
  });

  it("按名字匹配", () => {
    expect(filterEntries(list, "剪贴", "all").map((e) => e.name)).toEqual(["剪贴板历史"]);
  });

  it("按描述匹配", () => {
    expect(filterEntries(list, "随机", "all").map((e) => e.name)).toEqual(["密码生成器"]);
  });

  it("按来源匹配", () => {
    expect(filterEntries(list, "Hello", "all").map((e) => e.name)).toEqual(["密码生成器"]);
  });

  it("多词是 AND，不是 OR", () => {
    // 「剪贴 历史」两词都在同一个条目里 → 命中
    expect(filterEntries(list, "剪贴 历史", "all")).toHaveLength(1);
    // 「剪贴 密码」分属不同条目 → 谁都不该命中
    expect(filterEntries(list, "剪贴 密码", "all")).toHaveLength(0);
  });

  it("大小写不敏感", () => {
    expect(filterEntries(list, "HELLO", "all")).toHaveLength(1);
  });

  it("能按中文粒度标签搜（用户搜「组件」想看的是 widget）", () => {
    expect(filterEntries(list, KIND_LABEL.widget, "all").map((e) => e.name)).toEqual([
      "剪贴板历史",
    ]);
  });

  it("认不出的 kind 用原串兜底匹配", () => {
    const odd = [entry("怪东西", { kind: "gadget" })];
    expect(filterEntries(odd, "gadget", "all")).toHaveLength(1);
  });

  it("分类 system 只留系统插件的", () => {
    expect(filterEntries(list, "", "system").map((e) => e.name)).toEqual([
      "剪贴板历史",
      "置顶窗口",
    ]);
  });

  it("未知分类按 kind 精确匹配", () => {
    expect(filterEntries(list, "", "action").map((e) => e.name)).toEqual([
      "置顶窗口",
      "密码生成器",
    ]);
  });

  it("搜索与分类叠加生效", () => {
    expect(filterEntries(list, "系统", "widget").map((e) => e.name)).toEqual(["剪贴板历史"]);
  });
});

describe("countByKind", () => {
  const list = [
    entry("a", { kind: "action" }),
    entry("b", { kind: "action" }),
    entry("c", { kind: "widget" }),
    entry("d", { kind: "module" }),
  ];

  it("按粒度分类计数", () => {
    expect(countByKind(list)).toEqual({ all: 4, action: 2, widget: 1, module: 1 });
  });

  it("空列表全是 0", () => {
    expect(countByKind([])).toEqual({ all: 0, action: 0, widget: 0, module: 0 });
  });
});

describe("groupByOrigin", () => {
  it("按来源分组并保持组内顺序", () => {
    const list = [
      entry("a1", { origin: "甲" }),
      entry("b1", { origin: "乙" }),
      entry("a2", { origin: "甲" }),
    ];
    const g = groupByOrigin(list);
    expect(g.map((x) => x.origin)).toEqual(["甲", "乙"]);
    expect(g[0].items.map((e) => e.name)).toEqual(["a1", "a2"]);
  });

  it("含系统插件的组分到最前（哪怕它不是第一个出现的）", () => {
    const list = [
      entry("a1", { origin: "普通插件" }),
      entry("s1", { origin: "系统工具", system: true }),
    ];
    expect(groupByOrigin(list).map((x) => x.origin)).toEqual(["系统工具", "普通插件"]);
  });

  it("组内只要有一个系统项，整组就算系统组", () => {
    const list = [
      entry("x1", { origin: "混合" }),
      entry("x2", { origin: "混合", system: true }),
      entry("y1", { origin: "普通" }),
    ];
    const g = groupByOrigin(list);
    expect(g[0].origin).toBe("混合");
    expect(g[0].system).toBe(true);
  });

  it("空列表给空数组", () => {
    expect(groupByOrigin([])).toEqual([]);
  });
});
