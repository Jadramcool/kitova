import { describe, expect, it } from "vitest";
import {
  categoryDefinition,
  highlightParts,
  isSearchCategory,
  nextSortMode,
  sortSearchItems,
} from "./search";
import type { SearchItem } from "../types";

function item(name: string, size: number, modifiedAt: number): SearchItem {
  return {
    id: name,
    name,
    path: `D:\\${name}`,
    parentPath: "D:\\",
    kind: "file",
    extension: name.split(".").pop() ?? "",
    size,
    modifiedAt,
    available: true,
  };
}

describe("local search categories and sorting", () => {
  it("maps the Excel category to spreadsheet extensions", () => {
    expect(categoryDefinition("excel").extensions).toEqual(["xls", "xlsx", "csv"]);
    expect(isSearchCategory("image")).toBe(true);
    expect(isSearchCategory("unknown")).toBe(false);
  });

  it("sorts by modified time, name and size", () => {
    const items = [item("b.txt", 10, 2), item("a.txt", 30, 1), item("c.txt", 20, 3)];
    expect(sortSearchItems(items, "modified_desc").map((entry) => entry.name)).toEqual([
      "c.txt",
      "b.txt",
      "a.txt",
    ]);
    expect(sortSearchItems(items, "name_asc").map((entry) => entry.name)).toEqual([
      "a.txt",
      "b.txt",
      "c.txt",
    ]);
    expect(sortSearchItems(items, "size_desc").map((entry) => entry.name)).toEqual([
      "a.txt",
      "c.txt",
      "b.txt",
    ]);
  });

  it("cycles sort modes", () => {
    expect(nextSortMode("modified_desc")).toBe("name_asc");
    expect(nextSortMode("relevance")).toBe("modified_desc");
  });

  it("highlights every literal query occurrence without HTML", () => {
    expect(highlightParts("report-report.md", "report")).toEqual([
      { text: "report", match: true },
      { text: "-", match: false },
      { text: "report", match: true },
      { text: ".md", match: false },
    ]);
  });
});