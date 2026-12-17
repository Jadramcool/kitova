import { describe, expect, it } from "vitest";
import type { LauncherApp, LauncherItem } from "../types/launcher";
import type { CatalogEntry } from "../types/toolbox";
import {
  browseLauncherItems,
  buildLauncherItems,
  ensurePinyinLoaded,
  moveLauncherSelection,
  rankLauncherItems,
  rankLauncherItemsForInput,
} from "./launcher";

function app(overrides: Partial<LauncherApp> = {}): LauncherApp {
  return {
    id: "app:wechat",
    name: "微信",
    path: "C:\\Menu\\微信.lnk",
    source: "user",
    keywords: [],
    icon: null,
    pinned: false,
    lastUsedAt: null,
    useCount: 0,
    ...overrides,
  };
}

function feature(overrides: Partial<CatalogEntry> = {}): CatalogEntry {
  return {
    key: "plugin:system:quick-note",
    source: { pluginId: "system", featureId: "quick-note" },
    name: "速记",
    icon: null,
    description: "快速记录",
    kind: "module",
    origin: "系统工具",
    system: true,
    enabled: true,
    authorized: true,
    entry: null,
    permissions: [],
    quickInput: [],
    host: true,
    pluginVersion: "0.1.0",
    runnable: true,
    ...overrides,
  };
}

function item(overrides: Partial<LauncherItem> = {}): LauncherItem {
  return {
    kind: "app",
    key: "app:example",
    name: "Example",
    description: "当前用户开始菜单",
    icon: "\ue7c4",
    iconUrl: null,
    origin: "当前用户开始菜单",
    badge: "应用",
    runnable: true,
    notice: null,
    pinned: false,
    recentAt: 0,
    useCount: 0,
    app: app({ id: "app:example", name: "Example" }),
    ...overrides,
  } as LauncherItem;
}

describe("launcher catalog", () => {
  it("merges apps and Kitova features", () => {
    const list = buildLauncherItems([app()], [feature()], []);
    expect(list).toHaveLength(2);
    expect(list[0]).toMatchObject({ kind: "app", name: "微信", badge: "应用" });
    expect(list[1]).toMatchObject({ kind: "feature", name: "速记", badge: "窗口" });
  });

  it("labels Windows AppsFolder and manually added entries", () => {
    const list = buildLauncherItems(
      [
        app({ id: "app:chatgpt", name: "ChatGPT", source: "apps-folder" }),
        app({ id: "app:trae", name: "Trae CN", source: "manual" }),
      ],
      [],
      [],
    );
    expect(list.map((entry) => entry.origin)).toEqual(["Windows 应用", "手动添加"]);
  });

  it("marks unavailable features with their reason", () => {
    const list = buildLauncherItems([], [feature({ authorized: false })], []);
    expect(list[0].runnable).toBe(false);
    expect(list[0].notice).toContain("授权");
  });

  it("searches Chinese names by full pinyin and initials", async () => {
    await ensurePinyinLoaded();
    const list = buildLauncherItems([app()], [], []);
    expect(rankLauncherItems(list, "weixin")[0]?.name).toBe("微信");
    expect(rankLauncherItems(list, "wx")[0]?.name).toBe("微信");
  });

  it("matches CJK and ASCII names cleanly even before pinyin loads", () => {
    const list = buildLauncherItems(
      [
        app(),
        item({ key: "app:code", name: "Code" }).kind === "app"
          ? app({ id: "app:code", name: "Code" })
          : app(),
      ],
      [],
      [],
    );
    expect(rankLauncherItems(list, "微")[0]?.name).toBe("微信");
    expect(rankLauncherItems(list, "code")[0]?.name).toBe("Code");
  });

  it("puts an exact name match before a partial match", () => {
    const list = [item({ key: "a", name: "Code Helper" }), item({ key: "b", name: "Code" })];
    expect(rankLauncherItems(list, "code").map((entry) => entry.name)).toEqual([
      "Code",
      "Code Helper",
    ]);
  });

  it("shows pinned and recent entries first before searching", () => {
    const list = [
      item({ key: "plain", name: "Zulu" }),
      item({ key: "recent", name: "Beta", recentAt: Date.now() }),
      item({ key: "pinned", name: "Alpha", pinned: true }),
    ];
    expect(rankLauncherItems(list, "").map((entry) => entry.key)).toEqual([
      "pinned",
      "recent",
      "plain",
    ]);
  });

  it("can find apps by source keywords", () => {
    const list = buildLauncherItems(
      [app({ name: "Visual Studio Code", keywords: ["Developer", "Editors"] })],
      [],
      [],
    );
    expect(rankLauncherItems(list, "developer")[0]?.name).toBe("Visual Studio Code");
  });

  it("marks pinned features and keeps pinned entries in their own section", () => {
    const list = buildLauncherItems(
      [app()],
      [feature(), feature({ key: "plugin:json", name: "JSON" })],
      [],
      ["plugin:json"],
    );
    const browse = browseLauncherItems(list);
    expect(browse.apps.map((entry) => entry.name)).toEqual(["微信"]);
    expect(browse.tools.map((entry) => entry.name)).toEqual(["速记"]);
    expect(browse.pinned.map((entry) => entry.name)).toEqual(["JSON"]);
    expect(browse.flat.map((entry) => entry.name)).toEqual(["微信", "速记", "JSON"]);
  });

  it("builds a separate app grid and two-row tool grid for the empty query", () => {
    const apps = Array.from({ length: 30 }, (_, index) =>
      app({ id: `app:${index}`, name: `应用 ${index}` }),
    );
    const features = Array.from({ length: 10 }, (_, index) =>
      feature({ key: `plugin:tool:${index}`, name: `工具 ${index}` }),
    );
    const list = buildLauncherItems(apps, features, []);
    const browse = browseLauncherItems(list);
    expect(browse.apps).toHaveLength(12);
    expect(browse.tools).toHaveLength(8);
    expect(browse.pinned).toHaveLength(0);
    expect(browse.flat).toHaveLength(20);
  });

  it("moves across grid rows and adjacent launcher sections", () => {
    const sections = [
      { start: 0, count: 12, columns: 6 },
      { start: 12, count: 8, columns: 4 },
      { start: 20, count: 3, columns: 6 },
    ];
    expect(moveLauncherSelection(0, "down", sections)).toBe(6);
    expect(moveLauncherSelection(6, "down", sections)).toBe(12);
    expect(moveLauncherSelection(12, "down", sections)).toBe(16);
    expect(moveLauncherSelection(16, "down", sections)).toBe(20);
    expect(moveLauncherSelection(20, "up", sections)).toBe(19);
    expect(moveLauncherSelection(11, "right", sections)).toBe(0);
    expect(moveLauncherSelection(0, "left", sections)).toBe(11);
  });

  it("filters pasted-content matches and ranks a JSON-specific tool first", () => {
    const list = buildLauncherItems(
      [app()],
      [
        feature({
          key: "plugin:text:convert",
          name: "文本转换",
          quickInput: ["text"],
        }),
        feature({
          key: "plugin:json:format",
          name: "JSON 工具",
          quickInput: ["text", "json"],
        }),
        feature({
          key: "plugin:image:resize",
          name: "调整图片",
          quickInput: ["files", "images"],
        }),
      ],
      [],
    );
    const ranked = rankLauncherItemsForInput(list, "", ["text", "json"]);
    expect(ranked.map((entry) => entry.name)).toEqual(["JSON 工具", "文本转换"]);
  });

  it("matches description/origin/keywords case-insensitively", () => {
    const list = buildLauncherItems(
      [app({ id: "app:alpha", name: "Alpha", keywords: ["Docker-Compose"] })],
      [],
      [],
    );
    expect(rankLauncherItems(list, "docker-compose")).toHaveLength(1);
    expect(rankLauncherItems(list, "DOCKER-COMPOSE")).toHaveLength(1);
  });
});
