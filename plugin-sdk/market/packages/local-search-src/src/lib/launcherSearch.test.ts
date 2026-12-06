import { describe, expect, it, vi } from "vitest";
import type { SearchItem, SearchParams, SearchResponse } from "../types";
import {
  DEFAULT_LAUNCHER_SEARCH_PREFERENCES,
  LAUNCHER_CANDIDATE_LIMIT,
  normalizeLauncherSearchPreferences,
  prepareLauncherSearchItems,
  searchLauncherWithPreferences,
} from "./launcherSearch";

function item(
  id: string,
  name: string,
  overrides: Partial<SearchItem> = {},
): SearchItem {
  return {
    id,
    name,
    path: `D:\\results\\${name}`,
    parentPath: "D:\\results",
    kind: "file",
    extension: name.includes(".") ? (name.split(".").pop() ?? "") : "",
    size: 10,
    modifiedAt: 1,
    available: true,
    ...overrides,
  };
}

function response(items: SearchItem[]): SearchResponse {
  return { items, total: items.length, truncated: false, elapsedMs: 3 };
}

describe("launcher shared search", () => {
  it("normalizes existing preferences and falls back field by field", () => {
    expect(normalizeLauncherSearchPreferences(null)).toEqual(
      DEFAULT_LAUNCHER_SEARCH_PREFERENCES,
    );
    expect(
      normalizeLauncherSearchPreferences({
        category: "image",
        matchPath: true,
        sortMode: "name_asc",
      }),
    ).toEqual({ category: "image", matchPath: true, sortMode: "name_asc" });
    expect(
      normalizeLauncherSearchPreferences({
        category: "unknown",
        matchPath: "yes",
        sortMode: "unknown",
      }),
    ).toEqual(DEFAULT_LAUNCHER_SEARCH_PREFERENCES);
  });

  it("loads storage, uses the current category and sorts by the saved mode", async () => {
    const launcherSearch = vi.fn(async (_params: SearchParams) =>
      response([
        item("old", "zebra.pdf", { modifiedAt: 1 }),
        item("new", "alpha.pdf", { modifiedAt: 9 }),
      ]),
    );
    const loadStorage = vi.fn(async () => ({
      category: "pdf",
      matchPath: true,
      sortMode: "name_asc",
    }));

    const results = await searchLauncherWithPreferences(
      " report ",
      new AbortController().signal,
      { loadStorage, launcherSearch },
    );

    expect(loadStorage).toHaveBeenCalledTimes(1);
    expect(launcherSearch).toHaveBeenCalledWith({
      query: "report",
      matchPath: true,
      kind: "file",
      extensions: ["pdf"],
      limit: LAUNCHER_CANDIDATE_LIMIT,
    });
    expect(results.map((entry) => entry.id)).toEqual(["new", "old"]);
  });

  it("uses defaults when storage fails", async () => {
    const launcherSearch = vi.fn(async (_params: SearchParams) => response([]));
    const results = await searchLauncherWithPreferences(
      "report",
      new AbortController().signal,
      {
        loadStorage: vi.fn(async () => {
          throw new Error("storage unavailable");
        }),
        launcherSearch,
      },
    );

    expect(results).toEqual([]);
    expect(launcherSearch).toHaveBeenCalledWith(
      expect.objectContaining({ matchPath: false, kind: "all", extensions: [] }),
    );
  });

  it("does not load storage for empty or already-aborted queries", async () => {
    const loadStorage = vi.fn(async () => ({}));
    const launcherSearch = vi.fn(async (_params: SearchParams) => response([]));
    const controller = new AbortController();
    controller.abort();

    await expect(
      searchLauncherWithPreferences("   ", new AbortController().signal, {
        loadStorage,
        launcherSearch,
      }),
    ).resolves.toEqual([]);
    await expect(
      searchLauncherWithPreferences("report", controller.signal, {
        loadStorage,
        launcherSearch,
      }),
    ).resolves.toEqual([]);
    expect(loadStorage).not.toHaveBeenCalled();
    expect(launcherSearch).not.toHaveBeenCalled();
  });

  it("filters sensitive files while allowing folders with script-like names", () => {
    const results = prepareLauncherSearchItems(
      [
        item("exe", "installer.exe"),
        item("script", "deploy.ps1"),
        item("js", "tool.js"),
        item("folder", "scripts.exe", { kind: "folder", extension: "" }),
        item("safe", "report.pdf"),
      ],
      "name_asc",
    );

    expect(results.map((entry) => entry.id)).toEqual(["safe", "folder"]);
  });

  it("deduplicates paths and caps launcher results at 20", () => {
    const items = Array.from({ length: 24 }, (_, index) =>
      item(`safe-${index}`, `safe-${String(index).padStart(2, "0")}.txt`),
    );
    items.push(
      item("duplicate", "SAFE-00.txt", {
        path: "d:/results/safe-00.txt",
        available: true,
      }),
    );

    const results = prepareLauncherSearchItems(items, "name_asc");
    expect(results).toHaveLength(20);
    expect(results[0]?.id).toBe("safe-0");
    expect(results.some((entry) => entry.id === "duplicate")).toBe(false);
  });

  it("discards results that finish after the request was aborted", async () => {
    const controller = new AbortController();
    const launcherSearch = vi.fn(async (_params: SearchParams) => {
      controller.abort();
      return response([item("safe", "report.pdf")]);
    });

    await expect(
      searchLauncherWithPreferences("report", controller.signal, {
        loadStorage: vi.fn(async () => ({})),
        launcherSearch,
      }),
    ).resolves.toEqual([]);
  });
});
