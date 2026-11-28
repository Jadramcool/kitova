import { describe, expect, it } from "vitest";
import {
  CONTRAST_MIN,
  byteCapacity,
  capacityLevel,
  capacityRatio,
  checkStyle,
  contrastRatio,
  formatInt,
  hasBlockingStyleIssue,
  isLightOnDark,
  isValidHexColor,
  logoCoverageLevel,
  logoCoverageMessage,
  logoCoveragePercent,
  logoThreshold,
  logoWidthFraction,
  moduleSize,
  printSizeCm,
  relativeLuminance,
} from "./capacity";

/** 容量 / 对比度 / Logo 阈值的数值测试（阈值表见 docs/modules/qrcode.md） */
describe("容量表", () => {
  it("关键版本与容错的 Byte 上限", () => {
    expect(byteCapacity(1, "L")).toBe(17);
    expect(byteCapacity(1, "H")).toBe(7);
    expect(byteCapacity(10, "Q")).toBe(151);
    expect(byteCapacity(40, "M")).toBe(2331);
    expect(byteCapacity(40, "L")).toBe(2953);
    expect(byteCapacity(40, "H")).toBe(1273);
  });

  it("版本越界返回 0（调用方按不可用处理）", () => {
    expect(byteCapacity(0, "L")).toBe(0);
    expect(byteCapacity(41, "L")).toBe(0);
    expect(byteCapacity(1.5, "L")).toBe(0);
  });

  it("模块数 = 17 + 4 × 版本", () => {
    expect(moduleSize(1)).toBe(21);
    expect(moduleSize(40)).toBe(177);
  });
});

describe("容量条", () => {
  it("比例与档位", () => {
    expect(capacityRatio(10, 100)).toBe(0.1);
    expect(capacityRatio(1, 0)).toBe(0);
    expect(capacityLevel(0.69)).toBe("ok");
    expect(capacityLevel(0.7)).toBe("warn");
    expect(capacityLevel(0.9)).toBe("high");
    expect(capacityLevel(1)).toBe("high");
    expect(capacityLevel(1.01)).toBe("over");
  });

  it("千分位格式化", () => {
    expect(formatInt(0)).toBe("0");
    expect(formatInt(2953)).toBe("2,953");
    expect(formatInt(1234567)).toBe("1,234,567");
  });
});

describe("对比度", () => {
  it("黑白 = 21:1，同色 = 1:1", () => {
    expect(contrastRatio("#000000", "#FFFFFF")).toBeCloseTo(21, 5);
    expect(contrastRatio("#000000", "#000000")).toBeCloseTo(1, 5);
  });

  it("非法颜色返回 null（不抛）", () => {
    expect(contrastRatio("red", "#FFFFFF")).toBeNull();
    expect(contrastRatio("#000000", "#FFF")).toBeNull();
    expect(relativeLuminance("rgb(0,0,0)")).toBeNull();
  });

  it("相对亮度：白 = 1，黑 = 0", () => {
    expect(relativeLuminance("#FFFFFF")).toBeCloseTo(1, 5);
    expect(relativeLuminance("#000000")).toBeCloseTo(0, 5);
  });

  it("浅色码点 + 深色背景可被识别", () => {
    expect(isLightOnDark("#FFFFFF", "#000000")).toBe(true);
    expect(isLightOnDark("#000000", "#FFFFFF")).toBe(false);
  });

  it("颜色白名单", () => {
    expect(isValidHexColor("#a1b2c3")).toBe(true);
    expect(isValidHexColor("#A1B2C3")).toBe(true);
    expect(isValidHexColor("#fff")).toBe(false);
    expect(isValidHexColor("white")).toBe(false);
  });
});

describe("Logo 覆盖率", () => {
  it("阈值表：L 5/7、M 9/12、Q 14/18、H 20/25", () => {
    expect(logoThreshold("L")).toEqual({ recommended: 5, warn: 7 });
    expect(logoThreshold("M")).toEqual({ recommended: 9, warn: 12 });
    expect(logoThreshold("Q")).toEqual({ recommended: 14, warn: 18 });
    expect(logoThreshold("H")).toEqual({ recommended: 20, warn: 25 });
  });

  it("比例按码宽计，与阈值同口径", () => {
    expect(logoCoveragePercent(20)).toBe(20);
    expect(logoCoveragePercent(-3)).toBe(0);
    expect(logoCoveragePercent(120)).toBe(100);
    expect(logoWidthFraction(20)).toBeCloseTo(0.2, 5);
  });

  it("档位与文案", () => {
    expect(logoCoverageLevel(18, "H")).toBe("ok");
    expect(logoCoverageLevel(22, "H")).toBe("warn");
    expect(logoCoverageLevel(25, "H")).toBe("danger");
    expect(logoCoverageLevel(22, "Q")).toBe("danger");
    expect(logoCoverageMessage(22, "H")).toContain("超过 H 的建议上限 20%");
    expect(logoCoverageMessage(26, "H")).toContain("警告阈值 25%");
    expect(logoCoverageMessage(26, "H", false)).toBe("");
  });
});

describe("物理尺寸", () => {
  it("300dpi 换算（px / 300 × 2.54）", () => {
    expect(printSizeCm(1024)).toBeCloseTo(8.67, 2);
    expect(printSizeCm(300)).toBeCloseTo(2.54, 2);
    expect(printSizeCm(0)).toBe(0);
  });
});

describe("样式体检", () => {
  const base = { fg: "#000000", bg: "#FFFFFF", margin: 4, dot: "square" as const };

  it("默认样式没有提示", () => {
    expect(checkStyle({ style: base, ecc: "M", logoRatio: null })).toEqual([]);
    expect(hasBlockingStyleIssue({ style: base, ecc: "M", logoRatio: null })).toBe(false);
  });

  it("对比度低于 3:1 阻止导出", () => {
    const style = { ...base, fg: "#999999" };
    const issues = checkStyle({ style, ecc: "M", logoRatio: null });
    expect(issues[0]).toMatchObject({ level: "danger", code: "contrast-block" });
    expect(hasBlockingStyleIssue({ style, ecc: "M", logoRatio: null })).toBe(true);
    expect(contrastRatio(style.fg, style.bg) as number).toBeLessThan(CONTRAST_MIN);
  });

  it("3:1 – 4.5:1 之间只警告", () => {
    const issues = checkStyle({ style: { ...base, fg: "#888888" }, ecc: "M", logoRatio: null });
    expect(issues.some((issue) => issue.level === "warning")).toBe(true);
    expect(issues.some((issue) => issue.level === "danger")).toBe(false);
  });

  it("浅色码点 / 小边距 / 圆点码点分别提示", () => {
    const lightOnDark = checkStyle({
      style: { ...base, fg: "#FFFFFF", bg: "#000000" },
      ecc: "M",
      logoRatio: null,
    });
    expect(lightOnDark.some((issue) => issue.code === "light-on-dark")).toBe(true);

    const margin = checkStyle({ style: { ...base, margin: 2 }, ecc: "M", logoRatio: null });
    expect(margin.some((issue) => issue.code === "margin-small")).toBe(true);

    const dot = checkStyle({ style: { ...base, dot: "dot" }, ecc: "M", logoRatio: null });
    expect(dot.some((issue) => issue.code === "dot-style" && issue.level === "info")).toBe(true);
  });

  it("Logo 覆盖率超过建议值时给警告", () => {
    const issues = checkStyle({ style: base, ecc: "H", logoRatio: 22 });
    expect(issues.some((issue) => issue.code === "logo-coverage")).toBe(true);
    expect(hasBlockingStyleIssue({ style: base, ecc: "H", logoRatio: 22 })).toBe(false);
  });

  it("问题按严重度排序", () => {
    const issues = checkStyle({
      style: { ...base, fg: "#999999", margin: 1, dot: "dot" },
      ecc: "H",
      logoRatio: 23,
    });
    expect(issues[0].level).toBe("danger");
    const last = issues[issues.length - 1];
    expect(last.level).toBe("info");
  });
});
