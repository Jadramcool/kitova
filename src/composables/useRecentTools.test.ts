import { beforeEach, describe, expect, it } from "vitest";

import { useRecentTools } from "./useRecentTools";

const STORAGE_KEY = "kitova.workbench.recent";

describe("useRecentTools", () => {
  beforeEach(() => {
    localStorage.clear();
    useRecentTools().recentTools.value = [];
  });

  it("按最近使用顺序记录，并去重", () => {
    const { recentTools, rememberTool } = useRecentTools();

    rememberTool("plugin:system:pin-window");
    rememberTool("plugin:system:clipboard-history");
    rememberTool("plugin:system:pin-window");

    expect(recentTools.value.map((item) => item.key)).toEqual([
      "plugin:system:pin-window",
      "plugin:system:clipboard-history",
    ]);
  });

  it("最多保留 4 条并写入本地存储", () => {
    const { recentTools, rememberTool } = useRecentTools();

    for (const key of ["a", "b", "c", "d", "e"]) rememberTool(key);

    expect(recentTools.value.map((item) => item.key)).toEqual(["e", "d", "c", "b"]);
    expect(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]")).toHaveLength(4);
  });
});
