import { describe, expect, it } from "vitest";
import { extensionBadge, formatBytes, parseExtensions, shortPath } from "./format";

describe("local search format helpers", () => {
  it("formats byte values", () => {
    expect(formatBytes(0)).toBe("—");
    expect(formatBytes(1536)).toBe("1.50 KB");
  });

  it("normalizes extension filters", () => {
    expect(parseExtensions(".PDF, docx；PDF")).toEqual(["pdf", "docx"]);
  });

  it("creates compact extension badges", () => {
    expect(extensionBadge("", "folder")).toBe("DIR");
    expect(extensionBadge("", "file")).toBe("FILE");
    expect(extensionBadge("typescript", "file")).toBe("TYPE");
  });

  it("shortens long paths from the left", () => {
    const longPath = `D:\\${"very-long-folder\\".repeat(8)}final.txt`;
    const shortened = shortPath(longPath, 40);
    expect(shortened.startsWith("…")).toBe(true);
    expect(shortened.endsWith("final.txt")).toBe(true);
    expect(shortened.length).toBeLessThanOrEqual(40);
  });
});