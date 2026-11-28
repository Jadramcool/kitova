import { describe, expect, it } from "vitest";
import type { FileEntry, RenameSettings } from "../types";
import {
  buildRenamePlan,
  compactDate,
  makeNewName,
  renameRuleError,
  replaceStem,
  sanitizeStem,
  validateNewFileName,
} from "./rename";

const settings: RenameSettings = {
  template: "{name}-{index}",
  startIndex: 3,
  padding: 3,
  find: "",
  replace: "",
  useRegex: false,
  caseMode: "keep",
};

function file(name: string, path = `C:\\files\\${name}`): FileEntry {
  return {
    path,
    name,
    extension: name.split(".").pop()?.toLowerCase() ?? "",
    size: 1234,
    modifiedMs: new Date(2026, 10, 7, 12, 0, 0).getTime(),
  };
}

describe("file rename helpers", () => {
  it("renders template tokens and keeps the original extension", () => {
    expect(makeNewName(file("photo.JPG"), 2, settings)).toBe("photo-005.JPG");
  });

  it("expands tokens once so source names cannot inject replacement syntax", () => {
    expect(makeNewName(file("{index}-$&.txt"), 2, settings)).toBe("{index}-$&-005.txt");
  });

  it("supports date, size and extension tokens", () => {
    const name = makeNewName(file("report.pdf"), 0, {
      ...settings,
      template: "{date}-{name}-{bytes}-{ext}",
      startIndex: 1,
      padding: 2,
    });
    expect(name).toBe("2026-11-07-report-1234-pdf.pdf");
  });

  it("applies literal and regex replacement", () => {
    expect(replaceStem("draft final final", { ...settings, find: "final", replace: "v1" })).toBe(
      "draft v1 v1",
    );
    expect(
      replaceStem("IMG_001", {
        ...settings,
        find: "IMG_(\\d+)",
        replace: "photo-$1",
        useRegex: true,
      }),
    ).toBe("photo-001");
  });

  it("sanitizes invalid Windows characters", () => {
    expect(sanitizeStem('a<b>:c?.')).toBe("a-b--c-");
  });

  it("marks duplicate and existing target conflicts in a batch", () => {
    const files = [file("a.txt"), file("b.txt"), file("keep.txt")];
    const plan = buildRenamePlan(files, new Set([files[0].path, files[1].path]), {
      ...settings,
      template: "{index}",
      startIndex: 1,
      padding: 1,
    });
    expect(plan[0].newName).toBe("1.txt");
    expect(plan[1].newName).toBe("2.txt");
    expect(plan.every((item) => !item.conflict)).toBe(true);

    const sameTarget = buildRenamePlan(files, new Set([files[0].path, files[1].path]), {
      ...settings,
      template: "same",
    });
    expect(sameTarget.map((item) => item.conflict)).toEqual([
      "同目录批次内重名",
      "同目录批次内重名",
    ]);

    const existingTarget = buildRenamePlan(files, new Set([files[0].path]), {
      ...settings,
      template: "keep",
    });
    expect(existingTarget[0].conflict).toBe("目录中已有同名文件");
  });

  it("allows the same target name in different directories", () => {
    const files = [
      file("alpha.txt", "C:\\left\\alpha.txt"),
      file("beta.txt", "C:\\right\\beta.txt"),
    ];
    const plan = buildRenamePlan(files, new Set(files.map((item) => item.path)), {
      ...settings,
      template: "same",
    });
    expect(plan.every((item) => !item.conflict)).toBe(true);
  });

  it("rejects rename chains that still target another source in the batch", () => {
    const files = [
      file("a.txt", "C:\\same\\a.txt"),
      file("aa.txt", "C:\\same\\aa.txt"),
    ];
    const plan = buildRenamePlan(files, new Set(files.map((item) => item.path)), {
      ...settings,
      template: "{name}",
      find: "a",
      replace: "aa",
    });
    expect(plan[0].conflict).toBe("目标仍是批次内待改名文件");
  });

  it("reports invalid regular expressions and Windows reserved names before execution", () => {
    expect(
      renameRuleError({ ...settings, find: "(", replace: "x", useRegex: true }),
    ).toBe("正则表达式无效");
    expect(renameRuleError({ ...settings, find: "(", useRegex: false })).toBeNull();
    expect(validateNewFileName("CON.txt")).toBe("Windows 保留名");
    expect(validateNewFileName("report .txt")).toBeNull();
    expect(validateNewFileName("report.txt ")).toBe("文件名不能以点或空格结尾");
  });

  it("normalizes empty and out-of-range numeric settings", () => {
    expect(
      makeNewName(file("photo.jpg"), 0, {
        ...settings,
        startIndex: Number.NaN,
        padding: Number.NaN,
      }),
    ).toBe("photo-01.jpg");
    expect(
      makeNewName(file("photo.jpg"), 0, {
        ...settings,
        startIndex: -4,
        padding: 99,
      }),
    ).toBe("photo-000000000000.jpg");
  });

  it("formats compact local date", () => {
    expect(compactDate(new Date(2026, 0, 2).getTime())).toBe("2026-01-02");
  });
});
