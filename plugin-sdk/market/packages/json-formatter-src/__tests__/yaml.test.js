import { describe, expect, it } from "vitest";
import { fromYaml, toYaml } from "../js/lib/yaml.js";

describe("toYaml", () => {
  it("嵌套映射与序列", () => {
    const out = toYaml({ a: 1, b: { c: "x" }, d: [1, 2] });
    expect(out).toBe("a: 1\nb:\n  c: x\nd:\n  - 1\n  - 2\n");
  });

  it("空容器写 {} / []", () => {
    expect(toYaml({ a: {}, b: [] })).toBe("a: {}\nb: []\n");
  });

  it("有歧义的字符串加引号", () => {
    const out = toYaml({ a: "true", b: "123", c: "a: b", d: "", e: " x" });
    expect(out).toContain('a: "true"');
    expect(out).toContain('b: "123"');
    expect(out).toContain('c: "a: b"');
    expect(out).toContain('d: ""');
    expect(out).toContain('e: " x"');
  });

  it("多行文本走块标量", () => {
    const out = toYaml({ a: "x\ny" });
    expect(out).toBe("a: |-\n  x\n  y\n");
  });

  it("顶层标量直接输出", () => {
    expect(toYaml("abc")).toBe("abc\n");
    expect(toYaml(null)).toBe("null\n");
  });

  it("对象数组用短横线起头的映射", () => {
    expect(toYaml([{ a: 1 }])).toBe("-\n  a: 1\n");
  });
});

describe("fromYaml", () => {
  it("映射与嵌套", () => {
    expect(fromYaml("a: 1\nb:\n  c: x\n")).toEqual({ a: 1, b: { c: "x" } });
  });

  it("序列", () => {
    expect(fromYaml("d:\n  - 1\n  - 2\n")).toEqual({ d: [1, 2] });
  });

  it("对象数组（- k: v 写法）", () => {
    expect(fromYaml("list:\n  - a: 1\n    b: 2\n")).toEqual({ list: [{ a: 1, b: 2 }] });
  });

  it("标量类型", () => {
    const value = fromYaml("a: true\nb: null\nc: 1.5\nd: \"x\"\ne: 'y'\n");
    expect(value).toEqual({ a: true, b: null, c: 1.5, d: "x", e: "y" });
  });

  it("注释被忽略（引号内的 # 不算）", () => {
    expect(fromYaml("a: 1 # 注释\nb: \"x # y\"\n")).toEqual({ a: 1, b: "x # y" });
  });

  it("块标量 | 与 >", () => {
    expect(fromYaml("a: |\n  x\n  y\n")).toEqual({ a: "x\ny" });
    expect(fromYaml("a: >\n  x\n  y\n")).toEqual({ a: "x y" });
  });

  it("空文档返回 null", () => {
    expect(fromYaml("\n# 只有注释\n")).toBe(null);
  });

  it("流式写法明确报错", () => {
    expect(() => fromYaml("a: {b: 1}")).toThrow(/流式/);
  });

  it("多文档明确报错", () => {
    expect(() => fromYaml("a: 1\n---\nb: 2\n")).toThrow(/多文档/);
  });

  it("缩进错乱明确报错", () => {
    expect(() => fromYaml("a: 1\n  b: 2\n   c: 3\n")).toThrow();
  });
});
