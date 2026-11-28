import { describe, expect, it } from "vitest";
import { fromXml, safeXmlName, toXml } from "../js/lib/xml.js";

describe("toXml", () => {
  it("标量 / 数组 / 对象", () => {
    const xml = toXml({ a: 1, b: [1, 2] }, { declaration: false });
    expect(xml).toContain("<root>");
    expect(xml).toContain("<a>1</a>");
    expect(xml).toContain("<item>");
    expect(xml.match(/<item>/g).length).toBe(2);
  });

  it("@ 键变属性，#text 变文本内容", () => {
    const xml = toXml({ "@id": 7, "#text": "hi" }, { declaration: false });
    expect(xml).toBe('<root id="7">hi</root>');
  });

  it("空对象与 null 自闭合", () => {
    expect(toXml({ a: {}, b: null }, { declaration: false })).toBe("<root>\n  <a/>\n  <b/>\n</root>");
  });

  it("转义文本与属性", () => {
    const xml = toXml({ "@k": 'a"b', v: "<x>&" }, { declaration: false });
    expect(xml).toContain('k="a&quot;b"');
    expect(xml).toContain("<v>&lt;x&gt;&amp;</v>");
  });

  it("非法元素名会被修正", () => {
    expect(safeXmlName("1a")).toBe("n1a");
    expect(safeXmlName("a b")).toBe("a_b");
    expect(safeXmlName("")).toBe("n");
  });
});

describe("fromXml", () => {
  it("简单元素与属性", () => {
    const value = fromXml('<root id="3"><name>x</name></root>');
    expect(value).toEqual({ root: { "@id": 3, name: "x" } });
  });

  it("重复同名子元素合成数组", () => {
    const value = fromXml("<root><i>1</i><i>2</i><i>3</i></root>");
    expect(value.root.i).toEqual([1, 2, 3]);
  });

  it("数字与布尔按可无损还原才转换", () => {
    const value = fromXml("<root><a>01</a><b>true</b><c>1.50</c></root>");
    expect(value.root.a).toBe("01");
    expect(value.root.b).toBe(true);
    expect(value.root.c).toBe("1.50");
  });

  it("实体与 CDATA", () => {
    expect(fromXml("<r><a>&lt;x&gt;</a></r>").r.a).toBe("<x>");
    expect(fromXml("<r><a><![CDATA[x < y]]></a></r>").r.a).toBe("x < y");
  });

  it("跳过声明与注释", () => {
    const value = fromXml('<?xml version="1.0"?><!-- c --><r><a>1</a></r>');
    expect(value).toEqual({ r: { a: 1 } });
  });

  it("JSON → XML → JSON 往返（标量类型保住）", () => {
    const source = { a: 1, b: true, c: "x", d: null };
    const back = fromXml(toXml(source, { declaration: false }));
    expect(back).toEqual({ root: { a: 1, b: true, c: "x", d: null } });
  });

  it("标签不匹配要报错", () => {
    expect(() => fromXml("<r><a></r>")).toThrow(/不匹配/);
  });

  it("多个根节点要报错", () => {
    expect(() => fromXml("<a>1</a><b>2</b>")).toThrow(/多余内容/);
  });

  it("属性值没加引号要报错", () => {
    expect(() => fromXml("<a b=1></a>")).toThrow(/引号/);
  });
});
