import { zipSync, type Zippable } from "fflate";
import type { CropRect, ImageSettings, ProcessedImage } from "../types";
import {
  buildOutputName,
  computeDrawRect,
  computeTargetSize,
  extensionForMime,
  normalizeCrop,
  resolveMime,
  rotatedDimensions,
  uniqueFileNames,
} from "./image-utils";

interface SaveFilePickerOptions {
  suggestedName?: string;
  types?: { description: string; accept: Record<string, string[]> }[];
}

interface FileSystemWritable {
  write(data: Blob): Promise<void>;
  close(): Promise<void>;
}

interface FileSystemFileHandle {
  createWritable(): Promise<FileSystemWritable>;
}

type SaveFilePicker = (options: SaveFilePickerOptions) => Promise<FileSystemFileHandle>;
type DirectoryPicker = () => Promise<{
  getFileHandle(name: string, options: { create: boolean }): Promise<FileSystemFileHandle>;
}>;

function canvasContext(canvas: HTMLCanvasElement): CanvasRenderingContext2D {
  const context = canvas.getContext("2d", { alpha: true });
  if (!context) throw new Error("当前 WebView 不支持 Canvas 2D");
  return context;
}

export async function loadImageSource(file: File): Promise<{
  source: CanvasImageSource;
  width: number;
  height: number;
  close: () => void;
}> {
  if (typeof createImageBitmap === "function") {
    try {
      const bitmap = await createImageBitmap(file, { imageOrientation: "from-image" });
      return {
        source: bitmap,
        width: bitmap.width,
        height: bitmap.height,
        close: () => bitmap.close(),
      };
    } catch {
      // SVG 与少数 WebView 版本不支持 createImageBitmap，退回 HTMLImageElement。
    }
  }

  const url = URL.createObjectURL(file);
  const image = new Image();
  image.decoding = "async";
  image.src = url;
  try {
    await image.decode();
  } catch {
    URL.revokeObjectURL(url);
    throw new Error("图片解码失败，文件可能已损坏");
  }
  return {
    source: image,
    width: image.naturalWidth,
    height: image.naturalHeight,
    close: () => URL.revokeObjectURL(url),
  };
}

function cropPixels(crop: CropRect, width: number, height: number): CropRect {
  const safe = normalizeCrop(crop);
  return {
    x: Math.round(safe.x * width),
    y: Math.round(safe.y * height),
    width: Math.max(1, Math.round(safe.width * width)),
    height: Math.max(1, Math.round(safe.height * height)),
  };
}

function drawWatermark(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  settings: ImageSettings,
): void {
  const text = settings.watermarkText.trim().slice(0, 120);
  if (!settings.watermarkEnabled || !text) return;
  const maxWidth = width * 0.9;
  let fontSize = Math.max(10, Math.round((Math.min(width, height) * settings.watermarkScale) / 100));
  context.save();
  context.globalAlpha = settings.watermarkOpacity;
  context.lineJoin = "round";
  context.textBaseline = "middle";
  do {
    context.font = `600 ${fontSize}px "Segoe UI", "Microsoft YaHei UI", sans-serif`;
    if (context.measureText(text).width <= maxWidth || fontSize <= 10) break;
    fontSize -= 1;
  } while (fontSize > 10);

  const metrics = context.measureText(text);
  const textWidth = metrics.width;
  const textHeight = fontSize;
  const margin = Math.max(12, Math.round(Math.min(width, height) * 0.025));
  const positions: Record<ImageSettings["watermarkPosition"], [number, number]> = {
    "top-left": [margin, margin + textHeight / 2],
    top: [(width - textWidth) / 2, margin + textHeight / 2],
    "top-right": [width - margin - textWidth, margin + textHeight / 2],
    left: [margin, height / 2],
    center: [(width - textWidth) / 2, height / 2],
    right: [width - margin - textWidth, height / 2],
    "bottom-left": [margin, height - margin - textHeight / 2],
    bottom: [(width - textWidth) / 2, height - margin - textHeight / 2],
    "bottom-right": [width - margin - textWidth, height - margin - textHeight / 2],
  };
  const [x, y] = positions[settings.watermarkPosition];
  context.textAlign = "left";
  context.strokeStyle = "rgba(0, 0, 0, 0.38)";
  context.lineWidth = Math.max(2, Math.round(fontSize / 12));
  context.strokeText(text, x, y);
  context.fillStyle = settings.watermarkColor;
  context.fillText(text, x, y);
  context.restore();
}

function canvasToBlob(canvas: HTMLCanvasElement, mime: string, quality: number): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => (blob ? resolve(blob) : reject(new Error("浏览器无法编码当前图片格式"))),
      mime,
      quality,
    );
  });
}

export async function processImage(
  file: File,
  settings: ImageSettings,
  index: number,
  settingsRevision: number,
  sourceBits?: Awaited<ReturnType<typeof loadImageSource>>,
  outputLimit?: { maxDimension?: number; maxPixels?: number },
): Promise<ProcessedImage> {
  const loaded = sourceBits ?? (await loadImageSource(file));
  try {
    if (!loaded.width || !loaded.height) throw new Error("无法读取图片尺寸");
    const crop =
      settings.cropEnabled ? settings.crop : { x: 0, y: 0, width: 1, height: 1 };
    const pixels = cropPixels(crop, loaded.width, loaded.height);
    const rotation = settings.transformEnabled ? settings.rotation : 0;
    const transformed = rotatedDimensions(
      pixels.width,
      pixels.height,
      rotation,
    );
    const resizeMode = settings.resizeEnabled ? settings.resizeMode : "none";
    const target = computeTargetSize(transformed.width, transformed.height, {
      ...settings,
      resizeMode,
      ...outputLimit,
    });
    const output = document.createElement("canvas");
    output.width = target.width;
    output.height = target.height;
    const context = canvasContext(output);
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = "high";
    const mime = resolveMime(settings.format, file.type);
    if (mime === "image/jpeg") {
      context.fillStyle = settings.backgroundColor;
      context.fillRect(0, 0, output.width, output.height);
    }
    const draw = computeDrawRect(
      transformed.width,
      transformed.height,
      output.width,
      output.height,
      resizeMode === "exact" ? settings.resizeFit : "stretch",
    );
    context.save();
    context.translate(draw.x + draw.width / 2, draw.y + draw.height / 2);
    context.scale(draw.width / transformed.width, draw.height / transformed.height);
    context.rotate((rotation * Math.PI) / 180);
    context.scale(
      settings.transformEnabled && settings.flipX ? -1 : 1,
      settings.transformEnabled && settings.flipY ? -1 : 1,
    );
    context.drawImage(
      loaded.source,
      pixels.x,
      pixels.y,
      pixels.width,
      pixels.height,
      -pixels.width / 2,
      -pixels.height / 2,
      pixels.width,
      pixels.height,
    );
    context.restore();
    drawWatermark(context, output.width, output.height, settings);
    const blob = await canvasToBlob(
      output,
      mime,
      mime === "image/png"
        ? 1
        : settings.compressionEnabled
          ? settings.quality
          : 1,
    );
    const name = buildOutputName({
      sourceName: file.name,
      index,
      width: output.width,
      height: output.height,
      mime,
      namingMode: settings.namingMode,
      nameSuffix: settings.nameSuffix,
      nameTemplate: settings.nameTemplate,
      sequenceStart: settings.sequenceStart,
    });
    return {
      blob,
      url: URL.createObjectURL(blob),
      width: output.width,
      height: output.height,
      size: blob.size,
      format: mime,
      name,
      settingsRevision,
    };
  } finally {
    if (!sourceBits) loaded.close();
  }
}

function isAbort(error: unknown): boolean {
  return error instanceof DOMException && error.name === "AbortError";
}

function errorName(error: unknown): string {
  return typeof error === "object" && error !== null && "name" in error
    ? String(error.name)
    : "";
}

async function directoryEntryExists(
  directory: Awaited<ReturnType<DirectoryPicker>>,
  name: string,
): Promise<boolean> {
  try {
    await directory.getFileHandle(name, { create: false });
    return true;
  } catch (error) {
    const name = errorName(error);
    if (name === "NotFoundError") return false;
    if (name === "TypeMismatchError") return true;
    throw error;
  }
}

async function availableDirectoryNames(
  directory: Awaited<ReturnType<DirectoryPicker>>,
  names: string[],
): Promise<string[]> {
  const reserved = new Set<string>();
  const available: string[] = [];

  for (const name of names) {
    const dot = name.lastIndexOf(".");
    const stem = dot > 0 ? name.slice(0, dot) : name;
    const extension = dot > 0 ? name.slice(dot) : "";
    let candidate = name;
    let suffix = 2;

    while (
      reserved.has(candidate.toLocaleLowerCase()) ||
      (await directoryEntryExists(directory, candidate))
    ) {
      candidate = `${stem}-${suffix}${extension}`;
      suffix += 1;
    }

    reserved.add(candidate.toLocaleLowerCase());
    available.push(candidate);
  }

  return available;
}

export async function saveBlob(blob: Blob, fileName: string, mime: string): Promise<boolean> {
  const picker = (window as unknown as { showSaveFilePicker?: SaveFilePicker })
    .showSaveFilePicker;
  if (picker) {
    try {
      const handle = await picker({
        suggestedName: fileName,
        types: [{ description: "导出文件", accept: { [mime]: [`.${extensionForMime(mime)}`] } }],
      });
      const writable = await handle.createWritable();
      await writable.write(blob);
      await writable.close();
      return true;
    } catch (error) {
      if (isAbort(error)) return false;
      // 某些 WebView 暴露了 API 但策略拒绝，继续使用下载回退。
    }
  }
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = fileName;
  anchor.style.display = "none";
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
  return true;
}

export async function saveImageBatch(results: ProcessedImage[]): Promise<"files" | "zip" | "cancelled"> {
  if (!results.length) return "cancelled";
  if (results.length === 1) {
    const saved = await saveBlob(results[0].blob, results[0].name, results[0].format);
    return saved ? "files" : "cancelled";
  }

  const picker = (window as unknown as { showDirectoryPicker?: DirectoryPicker })
    .showDirectoryPicker;
  if (picker) {
    try {
      const directory = await picker();
      const names = await availableDirectoryNames(
        directory,
        results.map((item) => item.name),
      );
      for (let index = 0; index < results.length; index += 1) {
        const handle = await directory.getFileHandle(names[index], { create: true });
        const writable = await handle.createWritable();
        await writable.write(results[index].blob);
        await writable.close();
      }
      return "files";
    } catch (error) {
      if (isAbort(error)) return "cancelled";
      // 回退到 ZIP，避免导出流程彻底中断。
    }
  }

  const entries: Zippable = {};
  const names = uniqueFileNames(results.map((item) => item.name));
  for (let index = 0; index < results.length; index += 1) {
    const bytes = new Uint8Array(await results[index].blob.arrayBuffer());
    entries[names[index]] = [bytes, { level: 0 }];
  }
  const zip = zipSync(entries);
  const blob = new Blob([zip as BlobPart], { type: "application/zip" });
  await saveBlob(blob, `kitova-images-${Date.now()}.zip`, "application/zip");
  return "zip";
}
