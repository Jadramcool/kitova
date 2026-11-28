import type { QrEyeStyle, QrMatrix, QrStyle } from "../../types/qrcode";
import { isValidHexColor, logoWidthFraction } from "./capacity";

/**
 * 矩阵 → SVG（纯函数，字符串拼接）。
 *
 * 为什么不用 DOM 拼：导出要的是**同一份字符串**，预览（`<img>` 的 data URL）、
 * 保存 SVG、栅格化 PNG 三处必须完全一致 —— 用 DOM 生成再序列化会因为浏览器
 * 补全属性 / 命名空间而与导出的字符串产生差异。
 *
 * 位序约定（docs/modules/qrcode.md，宿主侧打包）：
 * - `size × size` 个模块，行优先；
 * - bit index = `y * size + x`；
 * - 每个字节 **MSB first**；`1` = 深色、`0` = 浅色；不含 quiet zone。
 */

/** 解包后的矩阵 */
export interface QrMatrixBits {
  size: number;
  /** 长度 = size²，元素为 0 / 1 */
  bits: Uint8Array;
}

/**
 * 渲染参数：**直接复用 `QrStyle` 的全部字段**（fg/bg/dot/eye/margin/size），
 * 只额外加 Logo。这样 `QrPreview` 传进来的样式对象不需要做任何字段映射。
 */
export interface QrRenderStyle extends QrStyle {
  /** Logo：data URL + 占码宽百分比（5–25） */
  logo?: { dataUrl: string; ratio: number } | null;
}

/** 颜色白名单：只接受 `#RRGGBB`，其余一律回退 */
export const FALLBACK_FG = "#000000";
export const FALLBACK_BG = "#FFFFFF";

export const MIN_SIZE = 128;
export const MAX_SIZE = 4096;

/** Logo 只允许内嵌位图（data URL）；外部 href / SVG / javascript: 一律拒绝 */
export const LOGO_DATA_URL_RE = /^data:image\/(?:png|jpeg|webp);base64,[a-z0-9+/=\s]+$/i;

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(Math.max(value, min), max);
}

/** 数字格式化：模块坐标最多 3 位小数，避免 `4.704000000000001` 这种浮点噪声进 SVG */
function num(value: number): string {
  return String(Math.round(value * 1000) / 1000);
}

/** 渲染尺寸收敛到 128–4096（宿主保存时另有校验，这里先兜一层） */
export function clampRenderSize(px: number): number {
  return Math.round(clamp(px, MIN_SIZE, MAX_SIZE));
}

/** 转义写入 SVG/XML 的动态文本 */
export function escapeXml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

/** 颜色白名单；非法值回退到给定默认色 */
export function sanitizeColor(value: string, fallback: string): string {
  return isValidHexColor(value) ? value.toLowerCase() : fallback;
}

/** 标准 Base64 → 字节（atob 在 WebView2 / Node / happy-dom 都有） */
function decodeBase64(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** 字节 → 标准 Base64（带 padding；分块避免超长参数爆栈） */
export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

/** 字节 → `data:image/svg+xml;base64,...`（UTF-8 安全） */
export function svgToDataUrl(svg: string): string {
  return `data:image/svg+xml;base64,${bytesToBase64(new TextEncoder().encode(svg))}`;
}

/**
 * 解包位矩阵。
 *
 * 校验三件事并显式报错（而不是画出半张码）：size 在 21–177、Base64 可解、
 * 字节数足够装下 size² 个 bit。
 */
export function unpackMatrix(base64: string, size: number): QrMatrixBits {
  if (!Number.isInteger(size) || size < 21 || size > 177) {
    throw new Error(`二维码矩阵尺寸非法：${size}`);
  }
  let bytes: Uint8Array;
  try {
    bytes = decodeBase64(base64.replace(/\s+/g, ""));
  } catch {
    throw new Error("二维码矩阵不是合法的 Base64");
  }
  const needed = Math.ceil((size * size) / 8);
  if (bytes.length < needed) {
    throw new Error(`二维码矩阵字节数不足：需要 ${needed}，实际 ${bytes.length}`);
  }
  const bits = new Uint8Array(size * size);
  for (let index = 0; index < size * size; index += 1) {
    const byte = bytes[index >> 3] ?? 0;
    // MSB first：第 7 位是这一字节里的第一个模块
    bits[index] = (byte >> (7 - (index & 7))) & 1;
  }
  return { size, bits };
}

/** 直接从一个 `QrMatrix` 解包 */
export function matrixFromBase64(matrix: QrMatrix): QrMatrixBits {
  return unpackMatrix(matrix.modules, matrix.size);
}

/** 三个定位角（finder pattern）的左上角坐标 */
export function finderOrigins(size: number): [number, number][] {
  return [
    [0, 0],
    [size - 7, 0],
    [0, size - 7],
  ];
}

/** 该模块是否落在三个定位角内（这些区域由码眼单独绘制） */
export function inFinderArea(x: number, y: number, size: number): boolean {
  return (x < 7 && y < 7) || (x >= size - 7 && y < 7) || (x < 7 && y >= size - 7);
}

/** 取模块值（越界按浅色） */
function moduleAt(bits: QrMatrixBits, x: number, y: number): number {
  if (x < 0 || y < 0 || x >= bits.size || y >= bits.size) return 0;
  return bits.bits[y * bits.size + x] ?? 0;
}

/** 方形码点按「水平连续段」合并，减少 SVG 节点数 */
function squareRunRects(bits: QrMatrixBits, offset: number): string[] {
  const rects: string[] = [];
  const { size } = bits;
  for (let y = 0; y < size; y += 1) {
    let x = 0;
    while (x < size) {
      if (moduleAt(bits, x, y) === 1 && !inFinderArea(x, y, size)) {
        let run = 1;
        while (
          x + run < size &&
          moduleAt(bits, x + run, y) === 1 &&
          !inFinderArea(x + run, y, size)
        ) {
          run += 1;
        }
        rects.push(
          `<rect x="${x + offset}" y="${y + offset}" width="${run}" height="1" shape-rendering="crispEdges"/>`,
        );
        x += run;
      } else {
        x += 1;
      }
    }
  }
  return rects;
}

/** 圆角码点：每模块一个带 rx 的 rect */
function roundedRects(bits: QrMatrixBits, offset: number): string[] {
  const rects: string[] = [];
  const { size } = bits;
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      if (moduleAt(bits, x, y) !== 1 || inFinderArea(x, y, size)) continue;
      rects.push(
        `<rect x="${num(x + offset + 0.06)}" y="${num(y + offset + 0.06)}" width="0.88" height="0.88" rx="0.3"/>`,
      );
    }
  }
  return rects;
}

/** 点状码点：每模块一个圆 */
function dotCircles(bits: QrMatrixBits, offset: number): string[] {
  const circles: string[] = [];
  const { size } = bits;
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      if (moduleAt(bits, x, y) !== 1 || inFinderArea(x, y, size)) continue;
      circles.push(
        `<circle cx="${num(x + offset + 0.5)}" cy="${num(y + offset + 0.5)}" r="0.42"/>`,
      );
    }
  }
  return circles;
}

/** 三个定位角：7×7 外框 + 5×5 留白 + 3×3 内芯（圆角只作用于外框） */
function eyeMarkup(
  size: number,
  offset: number,
  fg: string,
  bg: string,
  eye: QrEyeStyle,
): string[] {
  const outerRx = eye === "rounded" ? 1.8 : 0;
  const innerRx = eye === "rounded" ? 1.25 : 0;
  const coreRx = eye === "rounded" ? 0.9 : 0;
  return finderOrigins(size).flatMap(([x, y]) => {
    const ox = x + offset;
    const oy = y + offset;
    return [
      `<rect x="${num(ox)}" y="${num(oy)}" width="7" height="7" rx="${num(outerRx)}" fill="${fg}"/>`,
      `<rect x="${num(ox + 1)}" y="${num(oy + 1)}" width="5" height="5" rx="${num(innerRx)}" fill="${bg}"/>`,
      `<rect x="${num(ox + 2)}" y="${num(oy + 2)}" width="3" height="3" rx="${num(coreRx)}" fill="${fg}"/>`,
    ];
  });
}

/** Logo 图层：先画底色圆角底板（比 Logo 大 12%），再贴圆角图片 */
function logoMarkup(
  size: number,
  offset: number,
  bg: string,
  logo: { dataUrl: string; ratio: number },
): string {
  if (!LOGO_DATA_URL_RE.test(logo.dataUrl)) return "";
  const codeSide = size;
  const logoSide = codeSide * logoWidthFraction(logo.ratio);
  const plateSide = Math.min(logoSide * 1.12, codeSide * 0.3);
  const center = offset + codeSide / 2;
  const x = center - logoSide / 2;
  const y = center - logoSide / 2;
  const plateX = center - plateSide / 2;
  const plateY = center - plateSide / 2;
  const radius = plateSide * 0.18;
  return [
    `<rect x="${num(plateX)}" y="${num(plateY)}" width="${num(plateSide)}" height="${num(plateSide)}" rx="${num(radius)}" fill="${bg}"/>`,
    `<clipPath id="wfqr-logo-clip"><rect x="${num(x)}" y="${num(y)}" width="${num(logoSide)}" height="${num(logoSide)}" rx="${num(radius * 0.72)}"/></clipPath>`,
    `<image x="${num(x)}" y="${num(y)}" width="${num(logoSide)}" height="${num(logoSide)}" href="${logo.dataUrl}" preserveAspectRatio="xMidYMid slice" clip-path="url(#wfqr-logo-clip)"/>`,
  ].join("");
}

/**
 * 生成完整 SVG。
 *
 * 关键约束：
 * - 背景铺满 `(size + 2×margin)` 的整个 viewBox；码区始终是浅底（不跟主题反色）；
 * - 颜色只走白名单，非法值回退默认色；
 * - `<title>` 只写「二维码」，**不写载荷原文**（避免明文泄露，设计文档第 8 条）；
 * - 输出以 `<svg` 开头（宿主保存时按这个前缀校验，不能加 XML 声明）。
 */
export function buildSvg(bits: QrMatrixBits, style: QrRenderStyle): string {
  const margin = Math.round(clamp(style.margin, 0, 8));
  const total = bits.size + margin * 2;
  const px = clampRenderSize(style.size);
  const fg = sanitizeColor(style.fg, FALLBACK_FG);
  const bg = sanitizeColor(style.bg, FALLBACK_BG);
  const rounded = style.dot !== "square";
  const hint = rounded ? "geometricPrecision" : "crispEdges";

  const modules =
    style.dot === "square"
      ? squareRunRects(bits, margin)
      : style.dot === "rounded"
        ? roundedRects(bits, margin)
        : dotCircles(bits, margin);
  const eyes = eyeMarkup(bits.size, margin, fg, bg, style.eye);
  const logo = style.logo ? logoMarkup(bits.size, margin, bg, style.logo) : "";

  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${px}" height="${px}" viewBox="0 0 ${total} ${total}" role="img" aria-label="二维码" shape-rendering="${hint}">`,
    `<title>二维码</title>`,
    `<rect width="${total}" height="${total}" fill="${bg}"/>`,
    `<g fill="${fg}">`,
    ...modules,
    ...eyes,
    `</g>`,
    logo,
    `</svg>`,
  ].join("");
}

/** 预览用：把 SVG 包成 `<img>` 可用的 data URL（CSP 已允许 `data:`） */
export function previewDataUrl(bits: QrMatrixBits, style: QrRenderStyle): string {
  return svgToDataUrl(buildSvg(bits, style));
}
