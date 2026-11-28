import { describe, expect, it } from "vitest";
import type { CatalogEntry } from "../types/toolbox";
import {
  catalogNotice,
  filterCatalogEntries,
  isCatalogRunnable,
  stepCatalogIndex,
} from "./featureLauncher";

function entry(overrides: Partial<CatalogEntry> = {}): CatalogEntry {
  return {
    key: "plugin:system:quick-note",
    source: { pluginId: "system", featureId: "quick-note" },
    name: "速记",
    icon: null,
    description: "全局热键速记",
    kind: "module",
    origin: "系统工具",
    system: true,
    enabled: true,
    authorized: true,
    entry: null,
    permissions: [],
    quickInput: [],
    host: true,
    pluginVersion: "0.7.0",
    runnable: true,
    ...overrides,
  };
}

describe("feature launcher", () => {
  it("filters by name, description and origin", () => {
    const list = [
      entry(),
      entry({ key: "p:json", name: "JSON 工具", origin: "JSON 插件", description: "" }),
    ];
    expect(filterCatalogEntries(list, "速记")).toHaveLength(1);
    expect(filterCatalogEntries(list, "系统")).toHaveLength(1);
    expect(filterCatalogEntries(list, "json")).toHaveLength(1);
  });

  it("requires enabled, authorized and runnable", () => {
    expect(isCatalogRunnable(entry())).toBe(true);
    expect(isCatalogRunnable(entry({ enabled: false }))).toBe(false);
    expect(isCatalogRunnable(entry({ authorized: false }))).toBe(false);
    expect(isCatalogRunnable(entry({ runnable: false }))).toBe(false);
  });

  it("explains unavailable states", () => {
    expect(catalogNotice(entry({ authorized: false }))).toContain("授权");
    expect(catalogNotice(entry({ enabled: false }))).toContain("停用");
    expect(catalogNotice(entry({ kind: "widget", runnable: false }))).toContain("看板");
    expect(catalogNotice(entry())).toBeNull();
  });

  it("wraps single-level selection", () => {
    expect(stepCatalogIndex(2, 1, 3)).toBe(0);
    expect(stepCatalogIndex(0, -1, 3)).toBe(2);
    expect(stepCatalogIndex(0, 1, 0)).toBe(0);
  });
});
