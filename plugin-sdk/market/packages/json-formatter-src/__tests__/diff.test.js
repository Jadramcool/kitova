import { describe, expect, it } from "vitest";
import { describeChange, diffLines, diffValues } from "../js/lib/diff.js";

describe("diffValues", () => {
  it("区分新增 / 删除 / 修改", () => {
    const r = diffValues({ a: 1, b: 2 }, { a: 1, b: 3, c: 4 });
    const kinds = r.changes.map((c) => c.kind + ":" + c.path);
    expect(kinds).toContain("change:$.b");
    expect(kinds).toContain("add:$.c");
  });

  it("删除的键标记为 remove", () => {
    const r = diffValues({ a: 1 }, {});
    expect(r.changes[0]).toMatchObject({ kind: "remove", path: "$.a" });
    expect(r.stats.removed).toBe(1);
  });

  it("类型变化单独标记", () => {
    const r = diffValues({ a: 1 }, { a: "1" });
    expect(r.changes[0].typeChanged).toBe(true);
    expect(r.stats.typeChanged).toBe(1);
    expect(describeChange(r.changes[0])).toContain("类型变化");
  });

  it("数组按下标比对，长度差给增删", () => {
    const r = diffValues([1, 2], [1, 3, 4]);
    const paths = r.changes.map((c) => c.kind + ":" + c.path);
    expect(paths).toEqual(["change:$[1]", "add:$[2]"]);
  });

  it("嵌套路径带引号键", () => {
    const r = diffValues({ "a-b": 1 }, { "a-b": 2 });
    expect(r.changes[0].path).toBe('$["a-b"]');
  });

  it("相同输入没有变更", () => {
    const r = diffValues({ a: [1, { b: null }] }, { a: [1, { b: null }] });
    expect(r.changes).toEqual([]);
    expect(r.truncated).toBe(false);
  });

  it("超过上限标记 truncated", () => {
    const a = {};
    const b = {};
    for (let i = 0; i < 50; i++) {
      a["k" + i] = i;
      b["k" + i] = i + 1;
    }
    const r = diffValues(a, b, { maxChanges: 10 });
    expect(r.changes.length).toBe(10);
    expect(r.truncated).toBe(true);
  });
});

describe("diffLines", () => {
  it("公共前后缀只算一次 same", () => {
    const r = diffLines("a\nb\nc", "a\nx\nc");
    expect(r.stats.same).toBe(2);
    expect(r.stats.removed).toBe(1);
    expect(r.stats.added).toBe(1);
    const kinds = r.rows.map((row) => row.kind);
    expect(kinds).toEqual(["same", "remove", "add", "same"]);
  });

  it("行号正确", () => {
    const r = diffLines("a\nb", "a\nc");
    const removed = r.rows.find((row) => row.kind === "remove");
    const added = r.rows.find((row) => row.kind === "add");
    expect(removed.aLine).toBe(2);
    expect(removed.bLine).toBe(null);
    expect(added.bLine).toBe(2);
  });

  it("末尾换行不产生多余空行", () => {
    expect(diffLines("a\n", "a\n").rows.length).toBe(1);
  });

  it("空文本对空文本没有行", () => {
    const r = diffLines("", "");
    expect(r.rows).toEqual([]);
  });
});
