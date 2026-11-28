import type { CropAspect, CropRect, OutputFormat, ResizeFit, ResizeMode } from "../types";
import { COMPRESSION_LEVEL_QUALITY, DEFAULT_SETTINGS } from "../types";

export const MAX_OUTPUT_DIMENSION = 16_384;
export const MAX_OUTPUT_PIXELS = 64_000_000;
export const MAX_FILE_STEM_LENGTH = 200;

const WINDOWS_RESERVED_STEM = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;
const HEX_COLOR = /^#[0-9a-f]{6}$/i;

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** index;
  return `${value >= 100 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function percentChange(before: number, after: number): number {
  if (before <= 0) return 0;
  return ((after - before) / before) * 100;
}

export function fileStem(name: string): string {
  const normalized = name.replace(/\\/g, "/").split("/").pop() ?? name;
  const dot = normalized.lastIndexOf(".");
  return dot > 0 ? normalized.slice(0, dot) : normalized;
}

export function sanitizeFileStem(value: string): string {
  const cleaned = value
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "-")
    .replace(/\s+/g, " ")
    .replace(/[. ]+$/g, "")
    .trim()
    .slice(0, MAX_FILE_STEM_LENGTH)
    .replace(/[. ]+$/g, "");
  const safe = cleaned || "image";
  return WINDOWS_RESERVED_STEM.test(safe) ? `${safe}_` : safe;
}

export function normalizeCrop(crop: CropRect): CropRect {
  const source =
    crop && typeof crop === "object" ? (crop as Partial<CropRect>) : {};
  const x = clamp(numberSetting(source.x, 0), 0, 0.99);
  const y = clamp(numberSetting(source.y, 0), 0, 0.99);
  const width = clamp(numberSetting(source.width, 1), 0.01, 1 - x);
  const height = clamp(numberSetting(source.height, 1), 0.01, 1 - y);
  return { x, y, width, height };
}

function numberSetting(
  value: unknown,
  fallback: number,
  min = -Infinity,
  max = Infinity,
): number {
  if (value === undefined || value === null || value === "") return fallback;
  const parsed = typeof value === "number" ? value : Number(value);
  return Number.isFinite(parsed) ? clamp(parsed, min, max) : fallback;
}

function oneOf<T extends string | number>(
  value: unknown,
  allowed: readonly T[],
  fallback: T,
): T {
  return allowed.includes(value as T) ? (value as T) : fallback;
}

function textSetting(value: unknown, fallback: string, maxLength: number): string {
  return typeof value === "string" ? value.slice(0, maxLength) : fallback;
}

function colorSetting(value: unknown, fallback: string): string {
  return typeof value === "string" && HEX_COLOR.test(value)
    ? value.toLowerCase()
    : fallback;
}

function booleanSetting(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

export function cropFromPoints(
  start: { x: number; y: number },
  end: { x: number; y: number },
): CropRect {
  return normalizeCrop({
    x: Math.min(start.x, end.x),
    y: Math.min(start.y, end.y),
    width: Math.abs(end.x - start.x),
    height: Math.abs(end.y - start.y),
  });
}

export function aspectRatio(aspect: CropAspect): number | null {
  switch (aspect) {
    case "1:1":
      return 1;
    case "4:3":
      return 4 / 3;
    case "3:2":
      return 3 / 2;
    case "16:9":
      return 16 / 9;
    case "9:16":
      return 9 / 16;
    default:
      return null;
  }
}

/** 返回按目标像素比例居中的最大裁剪区域；坐标为原图归一化值。 */
export function centeredCropForAspect(
  aspect: CropAspect,
  imageWidth: number,
  imageHeight: number,
): CropRect {
  const target = aspectRatio(aspect);
  if (!target || imageWidth <= 0 || imageHeight <= 0) {
    return { x: 0, y: 0, width: 1, height: 1 };
  }
  const source = imageWidth / imageHeight;
  if (source > target) {
    const width = target / source;
    return { x: (1 - width) / 2, y: 0, width, height: 1 };
  }
  const height = source / target;
  return { x: 0, y: (1 - height) / 2, width: 1, height };
}

/** 应用当前比例约束；free 模式保留自由比例。 */
export function constrainCropToAspect(
  crop: CropRect,
  aspect: CropAspect,
  imageWidth: number,
  imageHeight: number,
): CropRect {
  const normalized = normalizeCrop(crop);
  const target = aspectRatio(aspect);
  if (!target || imageWidth <= 0 || imageHeight <= 0) return normalized;
  const imageAspect = imageWidth / imageHeight;
  const normalizedRatio = target / imageAspect;
  let width = normalized.width;
  let height = width / normalizedRatio;
  if (height > 1) {
    height = 1;
    width = height * normalizedRatio;
  }
  if (width > 1) {
    width = 1;
    height = width / normalizedRatio;
  }
  const centerX = normalized.x + normalized.width / 2;
  const centerY = normalized.y + normalized.height / 2;
  const x = clamp(centerX - width / 2, 0, 1 - width);
  const y = clamp(centerY - height / 2, 0, 1 - height);
  return { x, y, width, height };
}

export function rotatedDimensions(
  width: number,
  height: number,
  rotation: number,
): { width: number; height: number } {
  return rotation === 90 || rotation === 270
    ? { width: height, height: width }
    : { width, height };
}

function limitTarget(
  width: number,
  height: number,
  maxDimension = MAX_OUTPUT_DIMENSION,
  maxPixels = MAX_OUTPUT_PIXELS,
): { width: number; height: number } {
  const safeWidth = Math.max(1, Math.round(width));
  const safeHeight = Math.max(1, Math.round(height));
  const dimensionScale = Math.min(
    1,
    maxDimension / Math.max(safeWidth, safeHeight),
  );
  const pixelScale = Math.min(1, Math.sqrt(maxPixels / (safeWidth * safeHeight)));
  const scale = Math.min(dimensionScale, pixelScale);
  return {
    width: Math.max(1, Math.round(safeWidth * scale)),
    height: Math.max(1, Math.round(safeHeight * scale)),
  };
}

export function computeTargetSize(
  rotatedWidth: number,
  rotatedHeight: number,
  options: {
    resizeMode: ResizeMode;
    resizePercent: number;
    resizeLongEdge: number;
    resizeWidth: number;
    resizeHeight: number;
    allowUpscale: boolean;
    maxDimension?: number;
    maxPixels?: number;
  },
): { width: number; height: number } {
  const width = Math.max(1, rotatedWidth);
  const height = Math.max(1, rotatedHeight);
  const maxSide = Math.max(width, height);
  let scale = 1;

  switch (options.resizeMode) {
    case "percent":
      scale = clamp(options.resizePercent, 1, 400) / 100;
      break;
    case "long-edge":
      scale = Math.max(1, options.resizeLongEdge) / maxSide;
      break;
    case "exact":
      return limitTarget(
        options.resizeWidth,
        options.resizeHeight,
        options.maxDimension,
        options.maxPixels,
      );
    default:
      scale = 1;
  }

  if (!options.allowUpscale && scale > 1) scale = 1;
  return limitTarget(
    width * scale,
    height * scale,
    options.maxDimension,
    options.maxPixels,
  );
}

export function resolveMime(format: OutputFormat, sourceType: string): string {
  if (format === "png") return "image/png";
  if (format === "jpeg") return "image/jpeg";
  if (format === "webp") return "image/webp";
  const source = sourceType.toLowerCase();
  if (source === "image/jpeg" || source === "image/jpg") return "image/jpeg";
  if (source === "image/webp") return "image/webp";
  return "image/png";
}

export function extensionForMime(mime: string): string {
  if (mime === "image/jpeg") return "jpg";
  if (mime === "image/webp") return "webp";
  return "png";
}

export function formatLabel(mime: string): string {
  if (mime === "image/jpeg") return "JPEG";
  if (mime === "image/webp") return "WebP";
  return "PNG";
}

export function computeDrawRect(
  sourceWidth: number,
  sourceHeight: number,
  targetWidth: number,
  targetHeight: number,
  fit: ResizeFit,
): { x: number; y: number; width: number; height: number } {
  if (fit === "stretch") {
    return { x: 0, y: 0, width: targetWidth, height: targetHeight };
  }
  const scale =
    fit === "cover"
      ? Math.max(targetWidth / sourceWidth, targetHeight / sourceHeight)
      : Math.min(targetWidth / sourceWidth, targetHeight / sourceHeight);
  const width = sourceWidth * scale;
  const height = sourceHeight * scale;
  return {
    x: (targetWidth - width) / 2,
    y: (targetHeight - height) / 2,
    width,
    height,
  };
}

export function buildOutputName(input: {
  sourceName: string;
  index: number;
  width: number;
  height: number;
  mime: string;
  namingMode: "suffix" | "template" | "sequence";
  nameSuffix: string;
  nameTemplate: string;
  sequenceStart: number;
}): string {
  const stem = fileStem(input.sourceName);
  const extension = extensionForMime(input.mime);
  let next = stem;
  if (input.namingMode === "suffix") {
    next = `${stem}${input.nameSuffix}`;
  } else if (input.namingMode === "sequence") {
    next = String(input.sequenceStart + input.index).padStart(3, "0");
  } else {
    next = input.nameTemplate
      .replaceAll("{name}", stem)
      .replaceAll("{index}", String(input.sequenceStart + input.index).padStart(3, "0"))
      .replaceAll("{width}", String(input.width))
      .replaceAll("{height}", String(input.height))
      .replaceAll("{format}", extension);
  }
  return `${sanitizeFileStem(next)}.${extension}`;
}

export function uniqueFileNames(names: string[]): string[] {
  const used = new Set<string>();
  return names.map((name) => {
    const dot = name.lastIndexOf(".");
    const stem = dot > 0 ? name.slice(0, dot) : name;
    const ext = dot > 0 ? name.slice(dot) : "";
    let candidate = name;
    let suffix = 2;
    while (used.has(candidate.toLocaleLowerCase())) {
      candidate = `${stem}-${suffix}${ext}`;
      suffix += 1;
    }
    used.add(candidate.toLocaleLowerCase());
    return candidate;
  });
}

export function normalizeSettings(value: unknown): typeof DEFAULT_SETTINGS {
  const defaults = structuredClone(DEFAULT_SETTINGS);
  if (!value || typeof value !== "object") return defaults;
  const source = value as Record<string, unknown>;
  const compressionLevel = oneOf(
    source.compressionLevel,
    ["light", "balanced", "strong", "extreme", "custom"],
    "custom",
  );
  const quality =
    compressionLevel === "custom"
      ? numberSetting(source.quality, defaults.quality, 0.1, 1)
      : COMPRESSION_LEVEL_QUALITY[compressionLevel];
  return {
    format: oneOf(source.format, ["keep", "png", "jpeg", "webp"], defaults.format),
    compressionEnabled: booleanSetting(
      source.compressionEnabled,
      defaults.compressionEnabled,
    ),
    compressionLevel,
    quality,
    resizeEnabled: booleanSetting(
      source.resizeEnabled,
      defaults.resizeEnabled,
    ),
    resizeMode: oneOf(
      source.resizeMode,
      ["none", "percent", "long-edge", "exact"],
      defaults.resizeMode,
    ),
    resizePercent: numberSetting(
      source.resizePercent,
      defaults.resizePercent,
      1,
      400,
    ),
    resizeLongEdge: numberSetting(
      source.resizeLongEdge,
      defaults.resizeLongEdge,
      1,
      MAX_OUTPUT_DIMENSION,
    ),
    resizeWidth: numberSetting(
      source.resizeWidth,
      defaults.resizeWidth,
      1,
      MAX_OUTPUT_DIMENSION,
    ),
    resizeHeight: numberSetting(
      source.resizeHeight,
      defaults.resizeHeight,
      1,
      MAX_OUTPUT_DIMENSION,
    ),
    resizeFit: oneOf(
      source.resizeFit,
      ["contain", "cover", "stretch"],
      defaults.resizeFit,
    ),
    allowUpscale: booleanSetting(source.allowUpscale, defaults.allowUpscale),
    backgroundColor: colorSetting(source.backgroundColor, defaults.backgroundColor),
    transformEnabled: booleanSetting(
      source.transformEnabled,
      defaults.transformEnabled,
    ),
    rotation: oneOf(source.rotation, [0, 90, 180, 270] as const, defaults.rotation),
    flipX: booleanSetting(source.flipX, defaults.flipX),
    flipY: booleanSetting(source.flipY, defaults.flipY),
    cropEnabled: booleanSetting(source.cropEnabled, defaults.cropEnabled),
    cropAspect: oneOf(
      source.cropAspect,
      ["free", "1:1", "4:3", "3:2", "16:9", "9:16"],
      defaults.cropAspect,
    ),
    crop: normalizeCrop((source.crop ?? defaults.crop) as CropRect),
    watermarkEnabled: booleanSetting(
      source.watermarkEnabled,
      defaults.watermarkEnabled,
    ),
    watermarkText: textSetting(source.watermarkText, defaults.watermarkText, 120),
    watermarkPosition: oneOf(
      source.watermarkPosition,
      [
        "top-left",
        "top",
        "top-right",
        "left",
        "center",
        "right",
        "bottom-left",
        "bottom",
        "bottom-right",
      ],
      defaults.watermarkPosition,
    ),
    watermarkOpacity: numberSetting(
      source.watermarkOpacity,
      defaults.watermarkOpacity,
      0.05,
      1,
    ),
    watermarkScale: numberSetting(
      source.watermarkScale,
      defaults.watermarkScale,
      1,
      20,
    ),
    watermarkColor: colorSetting(source.watermarkColor, defaults.watermarkColor),
    namingMode: oneOf(
      source.namingMode,
      ["suffix", "template", "sequence"],
      defaults.namingMode,
    ),
    nameSuffix: textSetting(source.nameSuffix, defaults.nameSuffix, 32),
    nameTemplate: textSetting(source.nameTemplate, defaults.nameTemplate, 100),
    sequenceStart: Math.round(
      numberSetting(source.sequenceStart, defaults.sequenceStart, 0, 99_999),
    ),
  };
}
