import { describe, expect, it } from "vitest";
import { clampMenuPosition, edgeMenuIndex, isEditableTarget, nextMenuIndex } from "./contextMenu";
import type { ContextMenuItem } from "../types/contextMenu";

const menu: ContextMenuItem[] = [
  { label: "复制" },
  { kind: "separator" },
  { label: "禁用", disabled: true },
  { label: "粘贴" },
];

describe("context menu", () => {
  it("navigates only actionable items", () => {
    expect(nextMenuIndex(menu, -1, 1)).toBe(0);
    expect(nextMenuIndex(menu, 0, 1)).toBe(3);
    expect(nextMenuIndex(menu, 3, 1)).toBe(0);
    expect(nextMenuIndex(menu, 0, -1)).toBe(3);
  });

  it("finds first and last actionable items", () => {
    expect(edgeMenuIndex(menu, "first")).toBe(0);
    expect(edgeMenuIndex(menu, "last")).toBe(3);
  });

  it("keeps the menu inside the viewport", () => {
    expect(clampMenuPosition(790, 590, 200, 160, 800, 600)).toEqual({ x: 592, y: 432 });
    expect(clampMenuPosition(-20, -10, 200, 160, 800, 600)).toEqual({ x: 8, y: 8 });
  });

  it("recognizes editable controls but ignores non-text inputs", () => {
    expect(isEditableTarget(document.createElement("textarea"))).toBe(true);
    expect(isEditableTarget(document.createElement("input"))).toBe(true);
    const range = document.createElement("input");
    range.type = "range";
    expect(isEditableTarget(range)).toBe(false);
  });
});
