import { describe, expect, it } from "vitest";
import type { SearchItem } from "../types";
import {
  buildLauncherProviderPayload,
  MAX_LAUNCHER_RESULTS,
  MAX_LAUNCHER_TITLE_BYTES,
  selectLauncherItems,
} from "./launcher";

function item(
  id: string,
  name: string,
  path: string,
  overrides: Partial<SearchItem> = {},
): SearchItem {
  const separator = path.lastIndexOf("\\");
  return {
    id,
    name,
    path,
    parentPath: separator >= 0 ? path.slice(0, separator) : "",
    kind: "file",
    extension: name.includes(".") ? name.split(".").pop() ?? "" : "",
    size: 10,
    modifiedAt: 1,
    available: true,
    ...overrides,
  };
}

describe("local search launcher provider payload", () => {
  it("keeps only available unique results and caps the payload at 20", () => {
    const items = Array.from({ length: 25 }, (_, index) =>
      item(`source-${index}`, `result-${index}.txt`, `D:\\results\\result-${index}.txt`),
    );
    items.push(item("duplicate", "duplicate.txt", "D:\\results\\RESULT-0.txt"));
    items.push(item("missing", "missing.txt", "D:\\results\\missing.txt", { available: false }));

    expect(selectLauncherItems(items)).toHaveLength(MAX_LAUNCHER_RESULTS);

    let sequence = 0;
    const payload = buildLauncherProviderPayload(items, 7, () => `opaque-${++sequence}`);
    expect(payload.items).toHaveLength(20);
    expect(payload.items[0]).toEqual({
      id: "opaque-1",
      title: "result-0.txt",
      subtitle: "D:\\results",
    });
    expect(payload.bindings.get("opaque-1")?.item.id).toBe("source-0");
    expect(payload.bindings.get("opaque-1")?.request).toBe(7);
    expect(payload.items.some((entry) => entry.title === "missing.txt")).toBe(false);
    expect(payload.items.some((entry) => entry.title === "duplicate.txt")).toBe(false);
  });

  it("truncates display titles by UTF-8 bytes without mutating the source item", () => {
    const longName = `${"中".repeat(180)}${"😀".repeat(20)}.txt`;
    const source = item("source-long-title", longName, `D:\\docs\\${longName}`);
    const payload = buildLauncherProviderPayload([source], 3, () => "opaque-long-title");
    const title = payload.items[0]!.title;
    const encoded = new TextEncoder().encode(title);

    expect(encoded.length).toBeLessThanOrEqual(MAX_LAUNCHER_TITLE_BYTES);
    expect(title.endsWith("…")).toBe(true);
    expect(new TextDecoder().decode(encoded)).toBe(title);
    expect(source.name).toBe(longName);
    expect(payload.bindings.get("opaque-long-title")?.item.name).toBe(longName);
  });

  it("creates opaque ids that do not expose the source path", () => {
    const source = item("source-1", "secret.txt", "D:\\private\\secret.txt");
    const payload = buildLauncherProviderPayload([source], 1, () => "local-search:opaque");
    const id = payload.items[0]!.id;

    expect(id).toBe("local-search:opaque");
    expect(id).not.toContain(source.path);
  });
});