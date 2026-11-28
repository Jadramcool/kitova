import { describe, expect, it } from "vitest";
import {
  escapeToJsonString,
  formatBytes,
  formatValue,
  locate,
  minifyText,
  parseJsonText,
  sortKeysDeep,
  statsOf,
  unescapeFromJsonString,
} from "../js/lib/json.js";

describe("parseJsonText 校验", () => {
  it("合法 JSON 返回 ok", () => {
    const r = parseJsonText('{"a":1,"b":[true,null,"x"]}');
    expect(r.ok).toBe(true);
    expect(r.value).toEqual({ a: 1, b: [true, null, "x"] });
    expect(r.warnings).toEqual([]);
  });

  it("空输入明确报错", () => {
    const r = parseJsonText("   ");
    expect(r.ok).toBe(false);
    expect(r.error.message).toContain("输入为空");
  });

  it("多余逗号定位到具体行列", () => {
    const r = parseJsonText('{\n  "a": 1,\n}');
    expect(r.ok).toBe(false);
    expect(r.error.message).toContain("第 3 行");
    expect(r.error.detail).toContain("逗号");
  });

  it("缺少冒号", () => {
    const r = parseJsonText('{"a" 1}');
    expect(r.ok).toBe(false);
    expect(r.error.detail).toContain("冒号");
  });

  it("字符串未闭合", () => {
    const r = parseJsonText('{"a": "abc}');
    expect(r.ok).toBe(false);
    expect(r.error.detail).toContain("双引号");
  });

  it("非法转义", () => {
    const r = parseJsonText('{"a":"\\q"}');
    expect(r.ok).toBe(false);
    expect(r.error.detail).toContain("转义");
  });

  it("前导 0 的数字", () => {
    const r = parseJsonText("[01]");
    expect(r.ok).toBe(false);
    expect(r.error.detail).toContain("数字格式非法");
  });

  it("顶层值后有多余内容", () => {
    const r = parseJsonText('{"a":1} x');
    expect(r.ok).toBe(false);
    expect(r.error.detail).toContain("多余内容");
  });

  it("单引号不给过", () => {
    const r = parseJsonText("{'a':1}");
    expect(r.ok).toBe(false);
    expect(r.error.detail).toContain("双引号");
  });

  it("超出安全整数的数字给出告警但依然解析", () => {
    const r = parseJsonText('{"id":123456789012345678901}');
    expect(r.ok).toBe(true);
    expect(r.warnings[0]).toContain("安全整数");
  });

  it("剥掉 BOM 后正常解析", () => {
    const r = parseJsonText("\uFEFF{\"a\":1}");
    expect(r.ok).toBe(true);
  });
});

describe("locate", () => {
  it("把 offset 换算成行列", () => {
    const text = "ab\ncd";
    expect(locate(text, 0)).toMatchObject({ line: 1, column: 1, lineText: "ab" });
    expect(locate(text, 3)).toMatchObject({ line: 2, column: 1, lineText: "cd" });
  });
});

describe("格式化 / 压缩", () => {
  it("按缩进美化", () => {
    const out = formatValue({ a: 1, b: [1, 2] }, { indent: 2 });
    expect(out).toBe('{\n  "a": 1,\n  "b": [\n    1,\n    2\n  ]\n}');
  });

  it("支持 Tab 缩进", () => {
    expect(formatValue({ a: 1 }, { indent: "\t" })).toBe('{\n\t"a": 1\n}');
  });

  it("压缩只删字符串外的空白", () => {
    const src = '{ "a" : "x  y\n" , "b" : [ 1 , 2 ] }';
    expect(minifyText(src)).toBe('{"a":"x  y\n","b":[1,2]}');
  });

  it("压缩不改动大整数原文", () => {
    const src = '{ "id" : 123456789012345678901 }';
    expect(minifyText(src)).toBe('{"id":123456789012345678901}');
  });

  it("压缩不会破坏字符串里的转义引号", () => {
    expect(minifyText('{ "a" : "\\" , b" }')).toBe('{"a":"\\" , b"}');
  });

  it("键排序递归生效且保持数组顺序", () => {
    const sorted = sortKeysDeep({ b: 1, a: { d: 2, c: [3, 1] } });
    expect(Object.keys(sorted)).toEqual(["a", "b"]);
    expect(Object.keys(sorted.a)).toEqual(["c", "d"]);
    expect(sorted.a.c).toEqual([3, 1]);
  });
});

describe("转义 / 反转义", () => {
  it("转义后是合法 JSON 字符串字面量", () => {
    const lit = escapeToJsonString('a"b\nc');
    expect(lit).toBe('"a\\"b\\nc"');
    expect(JSON.parse(lit)).toBe('a"b\nc');
  });

  it("反转义带引号的字面量", () => {
    expect(unescapeFromJsonString('"a\\nb"')).toBe("a\nb");
  });

  it("反转义没有引号的片段", () => {
    expect(unescapeFromJsonString("a\\tb")).toBe("a\tb");
  });
});

describe("statsOf / formatBytes", () => {
  it("统计节点与深度", () => {
    const s = statsOf({ a: 1, b: [true, null], c: { d: "x" } });
    expect(s.objects).toBe(2);
    expect(s.arrays).toBe(1);
    expect(s.keys).toBe(4);
    expect(s.depth).toBe(3);
    expect(s.bytes).toBeGreaterThan(0);
  });

  it("字节数换算", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(3 * 1024 * 1024)).toBe("3.00 MB");
  });
});

describe("sortKeysDeep 保留 __proto__ 自有键", () => {
  it("键名为 __proto__ 时不再静默丢失", () => {
    const value = parseJsonText('{"__proto__":"x","a":1}').value;
    const sorted = sortKeysDeep(value);
    expect(Object.getOwnPropertyNames(sorted).sort()).toEqual(["__proto__", "a"]);
    expect(Object.getPrototypeOf(sorted)).toBe(Object.prototype);
  });

  it("值为对象时不会污染排序结果的原型", () => {
    const value = parseJsonText('{"__proto__":{"polluted":true},"b":2}').value;
    const sorted = sortKeysDeep(value);
    expect(Object.getPrototypeOf(sorted)).toBe(Object.prototype);
    expect("polluted" in sorted).toBe(false);
    expect(formatValue(value, { sortKeys: true, indent: 0 })).toBe('{"__proto__":{"polluted":true},"b":2}');
  });

  it("嵌套数组里的 __proto__ 同样保留", () => {
    const inner = parseJsonText('{"__proto__":1}').value;
    expect(formatValue({ list: [inner] }, { sortKeys: true, indent: 0 })).toBe('{"list":[{"__proto__":1}]}');
  });
});

describe("statsOf 遇到环不会挂死", () => {
  it("环形引用只展开一次", () => {
    const a = { x: 1 };
    a.self = a;
    const s = statsOf(a);
    expect(s.objects).toBe(1);
    expect(s.bytes).toBe(0);
  });

  it("共享引用不会被重复展开", () => {
    const shared = { k: 1 };
    expect(statsOf({ a: shared, b: shared }).objects).toBe(2);
  });
});

describe("formatValue 不接受没有 JSON 表示的值", () => {
  it("顶层 undefined / 函数直接报错，而不是输出 null", () => {
    expect(() => formatValue(undefined)).toThrow(TypeError);
    expect(() => formatValue(() => 1)).toThrow(/没有 JSON 表示/);
  });

  it("对象内部值为 undefined 仍按 JSON 规则丢弃", () => {
    expect(formatValue({ a: 1, f: undefined }, { indent: 0 })).toBe('{"a":1}');
  });
});

describe("unescapeFromJsonString 两条路径一致且无损", () => {
  it("引号不配对时也剥掉外层引号", () => {
    expect(unescapeFromJsonString('"a" "b"')).toBe('a" "b');
  });

  it("不加引号的输入不再被 trim 掉首尾空白", () => {
    expect(unescapeFromJsonString("  hi  ")).toBe("  hi  ");
    expect(unescapeFromJsonString('  "  a  "  ')).toBe("  a  ");
  });
});

describe("缩进非法值回落默认", () => {
  it("非法 indent 用 2，而不是静默压成一行", () => {
    expect(formatValue({ a: 1 }, { indent: "abc" })).toBe('{\n  "a": 1\n}');
    expect(formatValue({ a: 1 }, { indent: 0 })).toBe('{"a":1}');
  });
});

describe("整数型键的排序例外", () => {
  it("整数型键按数值升序输出（引擎规则），其余按键名", () => {
    expect(formatValue(JSON.parse('{"10":1,"9":2,"b":3}'), { sortKeys: true, indent: 0 })).toBe('{"9":2,"10":1,"b":3}');
  });
});

describe("多个超范围整数一起报告", () => {
  it("告警里带上出现次数", () => {
    const r = parseJsonText('{"a":12345678901234567890,"b":98765432109876543210}');
    expect(r.warnings).toHaveLength(1);
    expect(r.warnings[0]).toContain("共 2 处");
  });

  it("安全整数与浮点数不误报", () => {
    expect(parseJsonText('{"id":9007199254740991}').warnings).toEqual([]);
    expect(parseJsonText('{"weight":1.23456789012345678e300}').warnings).toEqual([]);
    expect(parseJsonText('{"id":9007199254740993}').warnings).toHaveLength(1);
  });
});

describe("成功结果带原文 text", () => {
  it("text 是剥掉 BOM 后的原文", () => {
    expect(parseJsonText("\uFEFF{\"a\":1}").text).toBe('{"a":1}');
  });
});

describe("压缩改切片实现后行为不变", () => {
  it("转义引号与未闭合字符串都不被改写", () => {
    expect(minifyText('{ "a" : "\\\\" }')).toBe('{"a":"\\\\"}');
    expect(minifyText('{"a":"x')).toBe('{"a":"x');
  });
});
