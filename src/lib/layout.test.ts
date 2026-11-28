import { describe, expect, it } from "vitest";

import { initialSidebarCollapsed, SIDEBAR_AUTO_COLLAPSE_WIDTH } from "./layout";

describe("initialSidebarCollapsed", () => {
  it("默认窗口宽度下折叠侧栏", () => {
    expect(initialSidebarCollapsed(null, 980)).toBe(true);
  });

  it("断点边界也折叠", () => {
    expect(initialSidebarCollapsed("0", SIDEBAR_AUTO_COLLAPSE_WIDTH)).toBe(true);
  });

  it("宽窗口恢复用户的手动选择", () => {
    expect(initialSidebarCollapsed("0", 1081)).toBe(false);
    expect(initialSidebarCollapsed("1", 1440)).toBe(true);
  });

  it("小窗口优先于此前保存的展开状态", () => {
    expect(initialSidebarCollapsed("0", 900)).toBe(true);
  });
});
