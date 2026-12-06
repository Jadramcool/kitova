import { describe, expect, it } from "vitest";

import type { PluginMeta } from "../types";
import type { Feature, FeatureKind } from "../types/features";
import {
  countPlugins,
  enabledFeatureCount,
  filterPlugins,
  isAuthorized,
  isDraft,
  isFeatureOn,
  isPluginActive,
  permLabel,
  sortPlugins,
} from "./plugins";

function feature(id: string, kind: FeatureKind = "action"): Feature {
  return {
    id,
    kind,
    name: `功能 ${id}`,
    icon: null,
    description: "",
    entry: null,
    permissions: [],
    quickInput: [],
    size: null,
    host: false,
  };
}

interface Opts {
  permissions?: string[];
  granted?: string[];
  system?: boolean;
  disabled?: boolean;
  dev?: boolean;
  loadError?: string | null;
  description?: string;
  dir?: string;
  features?: Feature[];
  disabledFeatures?: string[];
}

function plugin(id: string, o: Opts = {}): PluginMeta {
  return {
    id,
    name: id,
    version: "0.1.0",
    description: o.description ?? "",
    apiVersion: 1,
    minHostVersion: null,
    entry: "index.html",
    hotkey: null,
    dir: o.dir ?? "",
    permissions: o.permissions ?? [],
    granted: o.granted ?? [],
    native: null,
    features: o.features ?? [],
    dev: o.dev ?? false,
    system: o.system ?? false,
    disabled: o.disabled ?? false,
    disabledFeatures: o.disabledFeatures ?? [],
    loadError: o.loadError ?? null,
  } as PluginMeta;
}

describe("permLabel", () => {
  it("已知权限给中文名", () => {
    expect(permLabel("storage")).toBe("本地存储");
    expect(permLabel("clipboard:read")).toBe("读取剪贴板");
    expect(permLabel("quick-input:read")).toBe("读取快捷面板输入");
    expect(permLabel("launcher:provide")).toBe("提供快捷面板结果");
  });

  it("未知权限原样返回（宿主新加的权限不该被藏起来）", () => {
    expect(permLabel("telepathy")).toBe("telepathy");
  });
});

describe("isDraft", () => {
  it("有 loadError 就是草稿", () => {
    expect(isDraft(plugin("x", { loadError: "清单解析失败" }))).toBe(true);
  });

  it("正常插件不是草稿", () => {
    expect(isDraft(plugin("x"))).toBe(false);
  });
});

describe("isAuthorized", () => {
  it("granted ⊇ permissions 才算授权", () => {
    const p = plugin("x", { permissions: ["storage", "hotkey"], granted: ["storage", "hotkey"] });
    expect(isAuthorized(p)).toBe(true);
  });

  it("⬅ 只授权一部分不算 —— 是超集判定，不是有交集就行", () => {
    const p = plugin("x", { permissions: ["storage", "hotkey"], granted: ["storage"] });
    expect(isAuthorized(p)).toBe(false);
  });

  it("没声明任何权限的插件天然可用", () => {
    expect(isAuthorized(plugin("x"))).toBe(true);
  });

  it("⬅ 系统插件永远可用（免授权），哪怕 permissions 非空而 granted 为空", () => {
    const p = plugin("system", { system: true, permissions: ["window", "process"], granted: [] });
    expect(isAuthorized(p)).toBe(true);
  });

  it("授权多于声明也无妨", () => {
    const p = plugin("x", { permissions: ["storage"], granted: ["storage", "hotkey"] });
    expect(isAuthorized(p)).toBe(true);
  });
});

describe("isFeatureOn", () => {
  it("缺省启用（opt-out：只有被移出的才在名单里）", () => {
    expect(isFeatureOn(plugin("x", { features: [feature("a")] }), "a")).toBe(true);
  });

  it("在 disabledFeatures 里就是关掉的", () => {
    expect(isFeatureOn(plugin("x", { disabledFeatures: ["a"] }), "a")).toBe(false);
  });
});

describe("isPluginActive", () => {
  it("停用的插件即使保留授权也不可用", () => {
    const p = plugin("x", { permissions: ["storage"], granted: ["storage"], disabled: true });
    expect(isAuthorized(p)).toBe(true);
    expect(isPluginActive(p)).toBe(false);
  });

  it("已授权且未停用时可用", () => {
    const p = plugin("x", { permissions: ["storage"], granted: ["storage"] });
    expect(isPluginActive(p)).toBe(true);
  });
});

describe("enabledFeatureCount", () => {
  it("undefined 给 0（浮层没打开时）", () => {
    expect(enabledFeatureCount(undefined)).toBe(0);
  });

  it("数出启用的功能数", () => {
    const p = plugin("x", {
      features: [feature("a"), feature("b"), feature("c")],
      disabledFeatures: ["b"],
    });
    expect(enabledFeatureCount(p)).toBe(2);
  });
});

describe("filterPlugins", () => {
  const list = [
    plugin("hello", { description: "打个招呼" }),
    plugin("clip", { dir: "D:/dev/clip" }),
    plugin("bad", { loadError: "清单解析失败" }),
    plugin("sys", { system: true }),
    plugin("wip", { dev: true }),
    plugin("locked", { permissions: ["storage"], granted: [] }),
  ];

  it("空关键字 + all 给全部", () => {
    expect(filterPlugins(list, "", "all")).toHaveLength(6);
  });

  it("按 id / 描述 / 目录匹配", () => {
    expect(filterPlugins(list, "clip", "all").map((p) => p.id)).toEqual(["clip"]);
    // 描述是子串匹配：写「打个招呼」才对得上，写「打招呼」中间隔了个字就匹配不到
    expect(filterPlugins(list, "打个招呼", "all").map((p) => p.id)).toEqual(["hello"]);
    expect(filterPlugins(list, "dev", "all").map((p) => p.id)).toEqual(["clip"]);
  });

  it("分类 draft 只给加载失败的", () => {
    expect(filterPlugins(list, "", "draft").map((p) => p.id)).toEqual(["bad"]);
  });

  it("⬅ 分类 dev / pending / authorized 都要先排除草稿项", () => {
    // 一个加载失败的插件谈不上「开发中」或「待授权」
    expect(filterPlugins(list, "", "dev").map((p) => p.id)).toEqual(["wip"]);
    expect(filterPlugins(list, "", "pending").map((p) => p.id)).toEqual(["locked"]);
    expect(filterPlugins(list, "", "authorized").map((p) => p.id)).toEqual([
      "hello",
      "clip",
      "sys",
      "wip",
    ]);
  });

  it("未知分类按 all 处理", () => {
    expect(filterPlugins(list, "", "nonsense")).toHaveLength(6);
  });

  it("搜索与分类叠加（先按词筛，再按类筛）", () => {
    // "a" 命中 bad，分类 draft 再把它留下
    expect(filterPlugins(list, "a", "draft").map((p) => p.id)).toEqual(["bad"]);
    // 同一个词换成「已授权」分类，bad 是草稿所以被排除
    expect(filterPlugins(list, "a", "authorized").map((p) => p.id)).toEqual([]);
  });
});

describe("sortPlugins", () => {
  const draft = plugin("d", { loadError: "坏了" });
  const pending = plugin("p", { permissions: ["storage"], granted: [] });
  const ok1 = plugin("ok1");
  const ok2 = plugin("ok2");

  it("加载失败的排最前", () => {
    expect(sortPlugins([ok1, pending, draft]).map((p) => p.id)).toEqual(["d", "p", "ok1"]);
  });

  it("其次是待授权", () => {
    expect(sortPlugins([ok1, pending, ok2]).map((p) => p.id)).toEqual(["p", "ok1", "ok2"]);
  });

  it("同类内保持传入顺序（排序是稳定的）", () => {
    expect(sortPlugins([ok2, ok1]).map((p) => p.id)).toEqual(["ok2", "ok1"]);
  });

  it("不改原数组", () => {
    const input = [ok1, draft];
    const before = input.map((p) => p.id);
    sortPlugins(input);
    expect(input.map((p) => p.id)).toEqual(before);
  });
});

describe("countPlugins", () => {
  const list = [
    plugin("ok"),
    plugin("sys", { system: true }),
    plugin("pending", { permissions: ["storage"], granted: [] }),
    plugin("wip", { dev: true }),
    plugin("bad1", { loadError: "x" }),
    plugin("bad2", { loadError: "y" }),
  ];

  it("各分类计数", () => {
    expect(countPlugins(list)).toEqual({
      all: 6,
      authorized: 3, // ok / sys / wip
      pending: 1, // pending
      dev: 1, // wip
      draft: 2, // bad1 / bad2
    });
  });

  it("⬅ pending + authorized 恰好等于可用总数（口径一致，不出「少一个」的错觉）", () => {
    const c = countPlugins(list);
    expect(c.pending + c.authorized).toBe(c.all - c.draft);
  });

  it("空列表全 0", () => {
    expect(countPlugins([])).toEqual({ all: 0, authorized: 0, pending: 0, dev: 0, draft: 0 });
  });
});
