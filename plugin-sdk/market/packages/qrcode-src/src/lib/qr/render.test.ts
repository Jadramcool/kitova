import { describe, expect, it } from "vitest";
import {
  FALLBACK_BG,
  FALLBACK_FG,
  buildSvg,
  bytesToBase64,
  clampRenderSize,
  escapeXml,
  inFinderArea,
  sanitizeColor,
  svgToDataUrl,
  unpackMatrix,
  type QrMatrixBits,
  type QrRenderStyle,
} from "./render";

/**
 * 渲染测试。
 *
 * 最要紧的两条：
 * 1. **位序**（设计文档：行优先、MSB first）错一位整张码就废了；
 * 2. **颜色 / Logo 白名单**（注入面）—— 非法值必须回退而不是原样写进 SVG。
 */

const BASE_STYLE: QrRenderStyle = {
  fg: "#000000",
  bg: "#FFFFFF",
  dot: "square",
  eye: "square",
  margin: 0,
  size: 1024,
};

function bitsFor(size: number, dark: [number, number][] = []): QrMatrixBits {
  const bits = new Uint8Array(size * size);
  for (const [x, y] of dark) bits[y * size + x] = 1;
  return { size, bits };
}

function style(patch: Partial<QrRenderStyle> = {}): QrRenderStyle {
  return { ...BASE_STYLE, ...patch };
}

describe("位矩阵解包", () => {
  it("按 MSB first + 行优先解出 bits", () => {
    const bytes = new Uint8Array(56);
    // 0xBC = 1011 1100 → 前 8 个模块依次是 1,0,1,1,1,1,0,0
    bytes[0] = 0xbc;
    const unpacked = unpackMatrix(bytesToBase64(bytes), 21);
    expect(unpacked.size).toBe(21);
    expect(Array.from(unpacked.bits.slice(0, 8))).toEqual([1, 0, 1, 1, 1, 1, 0, 0]);
    // 第 9 个模块来自第二个字节的第 7 位（这里是 0）
    expect(unpacked.bits[8]).toBe(0);
  });

  it("尺寸非法 / Base64 非法 / 字节不足都显式报错", () => {
    expect(() => unpackMatrix("", 2)).toThrow(/尺寸非法/);
    expect(() => unpackMatrix("%%%", 21)).toThrow(/Base64/);
    expect(() => unpackMatrix("", 21)).toThrow(/字节数不足/);
  });
});

describe("SVG 结构", () => {
  it("以 <svg 开头、以 </svg> 结尾，且不写载荷明文", () => {
    const svg = buildSvg(bitsFor(21, [[10, 10]]), style());
    expect(svg.startsWith("<svg")).toBe(true);
    expect(svg.endsWith("</svg>")).toBe(true);
    expect(svg).toContain("<title>二维码</title>");
    expect(svg).not.toContain("<script");
    expect(svg).not.toContain("onload");
  });

  it("背景铺满 viewBox（码区 + 两侧边距）", () => {
    const svg = buildSvg(bitsFor(21), style({ margin: 4 }));
    expect(svg).toContain('viewBox="0 0 29 29"');
    expect(svg).toContain('<rect width="29" height="29" fill="#ffffff"/>');
  });

  it("尺寸收敛到 128–4096", () => {
    expect(buildSvg(bitsFor(21), style({ size: 10 }))).toContain('width="128"');
    expect(buildSvg(bitsFor(21), style({ size: 99999 }))).toContain('width="4096"');
    expect(clampRenderSize(1024)).toBe(1024);
  });
});

describe("码点形状", () => {
  it("方形按水平连续段合并成一个 rect", () => {
    const svg = buildSvg(
      bitsFor(21, [
        [10, 10],
        [11, 10],
        [12, 10],
      ]),
      style(),
    );
    expect(svg).toContain(
      '<rect x="10" y="10" width="3" height="1" shape-rendering="crispEdges"/>',
    );
  });

  it("定位角区域不画数据码点，改由码眼绘制", () => {
    const svg = buildSvg(bitsFor(21, [[0, 0]]), style());
    expect(svg).not.toContain('<rect x="0" y="0" width="1" height="1"');
    // 三个定位角，每个外框都是 7×7
    expect(svg.match(/width="7" height="7"/g)).toHaveLength(3);
  });

  it("圆角码点每模块一个 rx rect", () => {
    const svg = buildSvg(bitsFor(21, [[10, 10]]), style({ dot: "rounded" }));
    expect(svg).toContain('<rect x="10.06" y="10.06" width="0.88" height="0.88" rx="0.3"/>');
  });

  it("圆点码点画 circle", () => {
    const svg = buildSvg(bitsFor(21, [[10, 10]]), style({ dot: "dot" }));
    expect(svg).toContain('<circle cx="10.5" cy="10.5" r="0.42"/>');
  });

  it("圆角码眼只改外框的 rx", () => {
    const svg = buildSvg(bitsFor(21), style({ eye: "rounded" }));
    expect(svg).toContain('rx="1.8"');
    expect(svg).toContain('rx="1.25"');
    expect(svg).toContain('rx="0.9"');
  });

  it("inFinderArea 只覆盖三个角", () => {
    expect(inFinderArea(0, 0, 21)).toBe(true);
    expect(inFinderArea(20, 0, 21)).toBe(true);
    expect(inFinderArea(0, 20, 21)).toBe(true);
    expect(inFinderArea(20, 20, 21)).toBe(false);
    expect(inFinderArea(10, 10, 21)).toBe(false);
  });
});

describe("颜色白名单", () => {
  it("非法颜色回退到默认色（不原样写进 SVG）", () => {
    const svg = buildSvg(bitsFor(21), style({ fg: "red", bg: "#fff" }));
    expect(svg).toContain(`fill="${FALLBACK_FG}"`);
    expect(svg).toContain(`fill="${FALLBACK_BG}"`);
    expect(svg).not.toContain("red");
  });

  it("合法颜色统一小写", () => {
    const svg = buildSvg(bitsFor(21), style({ fg: "#FF0000", bg: "#00FF00" }));
    expect(svg).toContain('fill="#ff0000"');
    expect(svg).toContain('fill="#00ff00"');
    expect(sanitizeColor("#ABCDEF", "#000000")).toBe("#abcdef");
    expect(sanitizeColor("rgb(0,0,0)", "#000000")).toBe("#000000");
  });

  it("escapeXml 转义五个危险字符", () => {
    expect(escapeXml(`<a href="x">'&'</a>`)).toBe(
      "&lt;a href=&quot;x&quot;&gt;&apos;&amp;&apos;&lt;/a&gt;",
    );
  });
});

describe("Logo", () => {
  const validLogo = { dataUrl: "data:image/png;base64,AAAA", ratio: 20 };

  it("合法 data URL 写入 <image>，尺寸按占比计算", () => {
    const svg = buildSvg(bitsFor(21), style({ logo: validLogo }));
    expect(svg).toContain("<image");
    // 21 × 20% = 4.2 个模块
    expect(svg).toContain('width="4.2"');
    expect(svg).toContain('href="data:image/png;base64,AAAA"');
    expect(svg).toContain("<clipPath");
  });

  it("非位图 / 外部 URL 的 Logo 被拒绝", () => {
    const svg = buildSvg(
      bitsFor(21),
      style({ logo: { dataUrl: "data:image/svg+xml;base64,AAAA", ratio: 20 } }),
    );
    expect(svg).not.toContain("<image");
    const external = buildSvg(
      bitsFor(21),
      style({ logo: { dataUrl: "https://example.com/logo.png", ratio: 20 } }),
    );
    expect(external).not.toContain("<image");
  });

  it("Logo 底板比图片略大（白底圆角）", () => {
    const svg = buildSvg(bitsFor(21), style({ logo: validLogo }));
    // 4.2 × 1.12 = 4.704
    expect(svg).toContain('width="4.704"');
  });
});

describe("data URL", () => {
  it("预览 data URL 是 base64 且能还原 UTF-8 SVG", () => {
    const svg = buildSvg(bitsFor(21, [[10, 10]]), style());
    const url = svgToDataUrl(svg);
    expect(url.startsWith("data:image/svg+xml;base64,")).toBe(true);
    const base64 = url.slice("data:image/svg+xml;base64,".length);
    const binary = atob(base64);
    const bytes = Uint8Array.from(binary, (char) => char.charCodeAt(0));
    const decoded = new TextDecoder().decode(bytes);
    expect(decoded).toBe(svg);
    expect(decoded).toContain("二维码");
  });
});
