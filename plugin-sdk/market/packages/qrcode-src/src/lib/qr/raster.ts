import { bytesToBase64, clampRenderSize, svgToDataUrl } from "./render";

/**
 * SVG → PNG 栅格化（仅浏览器 / WebView2）。
 *
 * 流程（docs/modules/qrcode.md，按 WebView2 的实际能力调整）：
 * `SVG → data URL → <img> + decode() → canvas（先铺背景）→ toBlob → 字节 → Base64`。
 *
 * 为什么不用 `createImageBitmap(new Blob([svg]))`：Chromium / WebView2 对
 * **SVG Blob** 的位图解码支持并不可靠（常见 `source image could not be decoded`），
 * 会让「保存 PNG / 复制图片」直接失败。`<img>` 走的是完整的 SVG 图片解码路径，
 * 也天然带上内嵌 Logo；`createImageBitmap` 只保留为可选兜底，不作为主路径。
 *
 * `loadImage` 可注入，便于单测（happy-dom 没有真实图片解码器）。
 */

/** 位图的最小接口（`HTMLImageElement` / `ImageBitmap` 都满足） */
export interface RasterImage {
  width: number;
  height: number;
  close?: () => void;
}

/** 可注入的浏览器能力，便于单测 */
export interface RasterDeps {
  createCanvas?: (size: number) => HTMLCanvasElement;
  /** 主路径：加载 `data:image/svg+xml;base64,...` 并等解码完成 */
  loadImage?: (dataUrl: string) => Promise<RasterImage>;
  /** 兜底：SVG Blob → createImageBitmap（默认不启用） */
  createBitmap?: (blob: Blob) => Promise<RasterImage>;
}

/** 默认画布：一个不进 DOM 的离屏 canvas */
function defaultCreateCanvas(size: number): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  return canvas;
}

/** 默认图片加载：`new Image()` + `decode()`；不支持 decode 时退回 onload */
async function defaultLoadImage(dataUrl: string): Promise<RasterImage> {
  if (typeof Image === "undefined") {
    throw new Error("当前环境不支持图片解码，请改用「保存 SVG」");
  }
  const image = new Image();
  image.decoding = "sync";
  image.src = dataUrl;
  if (typeof image.decode === "function") {
    await image.decode();
    return image;
  }
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error("SVG 图片解码失败，请改用「保存 SVG」"));
  });
  return image;
}

/** 兜底：SVG Blob → createImageBitmap；环境不支持时给出可操作错误 */
async function bitmapFallback(blob: Blob): Promise<RasterImage> {
  if (typeof createImageBitmap !== "function") {
    throw new Error("当前环境不支持图片栅格化，请改用「保存 SVG」");
  }
  return createImageBitmap(blob);
}

/** canvas → PNG Blob（失败给出明确原因，不返回空） */
function canvasToBlob(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob) resolve(blob);
      else reject(new Error("PNG 编码失败（画布内容为空）"));
    }, "image/png");
  });
}

/** Blob → 字节 */
async function blobToBytes(blob: Blob): Promise<Uint8Array> {
  if (typeof blob.arrayBuffer === "function") return new Uint8Array(await blob.arrayBuffer());
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("读取 PNG 数据失败"));
    reader.onload = () => {
      const buffer = reader.result;
      if (buffer instanceof ArrayBuffer) resolve(new Uint8Array(buffer));
      else reject(new Error("读取 PNG 数据失败"));
    };
    reader.readAsArrayBuffer(blob);
  });
}

/** 把 SVG 变成可 `drawImage` 的源：`<img>` 主路径，失败才试 createImageBitmap */
async function loadSvgSource(
  svg: string,
  deps: RasterDeps,
): Promise<{ image: RasterImage; close?: () => void }> {
  const dataUrl = svgToDataUrl(svg);
  if (deps.loadImage) {
    const image = await deps.loadImage(dataUrl);
    return { image, close: image.close?.bind(image) };
  }

  try {
    const image = await defaultLoadImage(dataUrl);
    return { image, close: image.close?.bind(image) };
  } catch {
    const bitmap = await (deps.createBitmap ?? bitmapFallback)(
      new Blob([svg], { type: "image/svg+xml" }),
    );
    return { image: bitmap, close: bitmap.close?.bind(bitmap) };
  }
}

/**
 * 把 SVG 栅格化成 PNG 字节。
 *
 * @param svg SVG 字符串（`buildSvg` 的输出，样式与 Logo 已写进 SVG）
 * @param px 目标边长；收敛到 128–4096（4096 时内存约 67MB）
 * @param bg 先铺的底色（默认白；PNG 默认不透明，透明码只允许 SVG 导出）
 */
export async function svgToPngBytes(
  svg: string,
  px: number,
  bg = "#FFFFFF",
  deps: RasterDeps = {},
): Promise<Uint8Array> {
  const size = clampRenderSize(px);
  const canvas = (deps.createCanvas ?? defaultCreateCanvas)(size);
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法获取画布上下文，当前环境不支持导出 PNG");

  const source = await loadSvgSource(svg, deps);
  try {
    // 先铺背景：SVG 若留了透明区域（用户把背景设为怪异值），PNG 也不会变成透明洞
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, size, size);
    ctx.drawImage(source.image as unknown as CanvasImageSource, 0, 0, size, size);
  } finally {
    source.close?.();
  }

  const png = await canvasToBlob(canvas);
  return blobToBytes(png);
}

/** 栅格化并返回 Base64（不带 `data:` 前缀，直接喂给 `qr_save_image`） */
export async function svgToPngBase64(
  svg: string,
  px: number,
  bg = "#FFFFFF",
  deps: RasterDeps = {},
): Promise<string> {
  return bytesToBase64(await svgToPngBytes(svg, px, bg, deps));
}

/** Base64 → 字节（复制图片、测试用） */
export function base64ToBytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/**
 * 把 PNG 字节写进系统剪贴板。
 *
 * WebView2 支持 `navigator.clipboard.write` 时可用；调用方负责在失败时
 * 降级提示「当前环境不支持复制图片，请用保存 PNG」。
 */
export async function copyPngToClipboard(bytes: Uint8Array): Promise<void> {
  if (typeof navigator === "undefined" || !navigator.clipboard?.write) {
    throw new Error("当前环境不支持复制图片，请改用「保存 PNG」");
  }
  if (typeof ClipboardItem === "undefined") {
    throw new Error("当前环境不支持复制图片，请改用「保存 PNG」");
  }
  const blob = new Blob([bytes], { type: "image/png" });
  await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
}
