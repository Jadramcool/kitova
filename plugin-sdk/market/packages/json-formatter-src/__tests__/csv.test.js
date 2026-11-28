import { describe, expect, it } from "vitest";
import { detectDelimiter, fromCsv, toCsv } from "../js/lib/csv.js";

describe("toCsv", () => {
  it("对象数组取键的并集做表头", () => {
    const out = toCsv([{ a: 1 }, { b: 2 }]);
    expect(out).toBe("a,b\n1,\n,2\n");
  });

  it("嵌套对象摊平成点号列", () => {
    const out = toCsv([{ a: { b: 1 } }]);
    expect(out).toBe("a.b\n1\n");
  });

  it("含分隔符 / 引号 / 换行的单元格会被引起来", () => {
    const out = toCsv([{ a: "x,y", b: 'q"q', c: "l1\nl2" }]);
    expect(out).toContain('"x,y"');
    expect(out).toContain('"q""q"');
    expect(out).toContain('"l1\nl2"');
  });

  it("二维数组按行输出，表头补列名", () => {
    expect(toCsv([[1, 2], [3, 4]])).toBe("列1,列2\n1,2\n3,4\n");
  });

  it("单个对象退化成 键/值 两列", () => {
    expect(toCsv({ a: 1 })).toBe("键,值\na,1\n");
  });

  it("空数组报错", () => {
    expect(() => toCsv([])).toThrow(/空数组/);
  });
});

describe("fromCsv", () => {
  it("带表头解析成对象数组", () => {
    expect(fromCsv("a,b\n1,2\n")).toEqual([{ a: "1", b: "2" }]);
  });

  it("引号字段里的分隔符与换行", () => {
    expect(fromCsv('a,b\n"x,y","l1\nl2"\n')).toEqual([{ a: "x,y", b: "l1\nl2" }]);
  });

  it("双写引号还原", () => {
    expect(fromCsv('a\n"q""q"\n')).toEqual([{ a: 'q"q' }]);
  });

  it("自动识别分号与制表符", () => {
    expect(detectDelimiter("a;b\n1;2")).toBe(";");
    expect(detectDelimiter("a\tb\n1\t2")).toBe("\t");
    expect(fromCsv("a;b\n1;2\n")).toEqual([{ a: "1", b: "2" }]);
  });

  it("header:false 返回二维数组", () => {
    expect(fromCsv("1,2\n3,4\n", { header: false })).toEqual([["1", "2"], ["3", "4"]]);
  });

  it("空输入返回空数组", () => {
    expect(fromCsv("")).toEqual([]);
  });
});
