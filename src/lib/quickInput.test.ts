import { describe, expect, it } from "vitest";
import {
  QUICK_INPUT_LIMITS,
  QuickInputError,
  acceptsQuickInput,
  quickInputChipLabel,
  readClipboardPayload,
  replaceQuickInputText,
  quickInputSummary,
} from "./quickInput";

function item(file: File): DataTransferItem {
  return {
    kind: "file",
    type: file.type,
    getAsFile: () => file,
  } as DataTransferItem;
}

function clipboard(text: string, files: File[] = []) {
  return {
    items: files.map(item),
    files,
    getData: (format: string) => (format === "text/plain" ? text : ""),
  };
}

describe("quick input clipboard parsing", () => {
  it("recognizes JSON, text, files and images from one paste", () => {
    const image = new File(["png"], "shot.png", { type: "image/png" });
    const input = readClipboardPayload(clipboard('{"name":"Kitova"}', [image]));

    expect(input?.types).toEqual(["text", "json", "files", "images"]);
    expect(input?.files[0]).toMatchObject({ name: "shot.png", mime: "image/png" });
    expect(quickInputSummary(input!)).toContain("JSON");
    expect(quickInputSummary(input!)).toContain("1 个文件");
    expect(quickInputChipLabel(input!)).toContain("JSON");
    expect(quickInputChipLabel(input!)).toContain("1 个图片");
  });

  it("keeps ordinary text separate from JSON", () => {
    const input = readClipboardPayload(clipboard("hello Kitova"));
    expect(input?.types).toEqual(["text"]);
    expect(input?.textPreview).toBe("hello Kitova");
  });

  it("ignores empty clipboard payloads", () => {
    expect(readClipboardPayload(clipboard("   "))).toBeNull();
    expect(readClipboardPayload(null)).toBeNull();
  });

  it("rejects oversized text before invoking the host", () => {
    const oversized = "x".repeat(QUICK_INPUT_LIMITS.textBytes + 1);
    expect(() => readClipboardPayload(clipboard(oversized))).toThrow(QuickInputError);
  });

  it("matches a feature only when a declared type is present", () => {
    expect(acceptsQuickInput(["images"], ["files", "images"])).toBe(true);
    expect(acceptsQuickInput(["json"], ["text"])).toBe(false);
  });

  it("reclassifies edited text when it becomes or stops being JSON", () => {
    const input = readClipboardPayload(clipboard('{"ok":true}'))!;
    const plain = replaceQuickInputText(input, "plain text")!;
    expect(plain.types).toEqual(["text"]);

    const json = replaceQuickInputText(plain, '{"ok":true}')!;
    expect(json.types).toEqual(["text", "json"]);
    expect(json.text).toBe('{"ok":true}');
  });
});
