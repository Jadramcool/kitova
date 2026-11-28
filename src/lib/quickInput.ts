import {
  QUICK_INPUT_TYPES,
  type QuickInputStageInput,
  type QuickInputType,
} from "../types/quickInput";

export const QUICK_INPUT_LIMITS = {
  textBytes: 1024 * 1024,
  fileCount: 50,
  fileBytes: 32 * 1024 * 1024,
  totalBytes: 32 * 1024 * 1024,
} as const;

export interface PendingQuickInputFile {
  file: File;
  name: string;
  mime: string;
  size: number;
}

export interface PendingQuickInput {
  text: string;
  files: PendingQuickInputFile[];
  types: QuickInputType[];
  textPreview: string | null;
  totalBytes: number;
}

interface ClipboardPayload {
  items?: ArrayLike<DataTransferItem>;
  files?: ArrayLike<File>;
  getData?: (format: string) => string;
}

export class QuickInputError extends Error {}

const EXTENSION_MIME: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  webp: "image/webp",
  gif: "image/gif",
  bmp: "image/bmp",
  svg: "image/svg+xml",
  txt: "text/plain",
  json: "application/json",
  csv: "text/csv",
  md: "text/markdown",
};

function byteLength(text: string) {
  return new TextEncoder().encode(text).length;
}

function inferMime(file: File) {
  if (file.type) return file.type.toLowerCase();
  const extension = file.name.split(".").pop()?.toLowerCase() ?? "";
  return EXTENSION_MIME[extension] ?? "application/octet-stream";
}

function uniqueFiles(files: File[]) {
  const seen = new Set<string>();
  return files.filter((file) => {
    const key = `${file.name}:${file.size}:${file.lastModified}:${file.type}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

function clipboardFiles(data: ClipboardPayload) {
  const fromItems: File[] = [];
  for (const item of Array.from(data.items ?? [])) {
    if (item.kind !== "file") continue;
    const file = item.getAsFile();
    if (file) fromItems.push(file);
  }
  return uniqueFiles(fromItems.length ? fromItems : Array.from(data.files ?? []));
}

/**
 * 把浏览器 `paste` 事件中的内容转成宿主可接收的草稿。
 *
 * 这里只读取用户刚刚粘贴的 `ClipboardData`，不会访问系统剪贴板。
 */
export function readClipboardPayload(data: ClipboardPayload | null): PendingQuickInput | null {
  if (!data) return null;
  const text = data.getData?.("text/plain") ?? "";
  const textBytes = byteLength(text);
  if (textBytes > QUICK_INPUT_LIMITS.textBytes) {
    throw new QuickInputError("粘贴文本超过 1 MB 上限");
  }

  const files = clipboardFiles(data).map((file) => ({
    file,
    name: file.name || "clipboard-file",
    mime: inferMime(file),
    size: file.size,
  }));
  if (files.length > QUICK_INPUT_LIMITS.fileCount) {
    throw new QuickInputError(`一次最多粘贴 ${QUICK_INPUT_LIMITS.fileCount} 个文件`);
  }
  for (const file of files) {
    if (file.size > QUICK_INPUT_LIMITS.fileBytes) {
      throw new QuickInputError(`文件「${file.name}」超过 32 MB 上限`);
    }
  }
  const fileBytes = files.reduce((sum, file) => sum + file.size, 0);
  if (textBytes + fileBytes > QUICK_INPUT_LIMITS.totalBytes) {
    throw new QuickInputError("粘贴内容总大小超过 32 MB 上限");
  }

  let isJson = false;
  const trimmed = text.trim();
  if (trimmed) {
    try {
      JSON.parse(trimmed);
      isJson = true;
    } catch {
      /* 普通文本继续按 text 处理 */
    }
  }

  const available = new Set<QuickInputType>();
  if (text.trim()) available.add("text");
  if (isJson) available.add("json");
  if (files.length) available.add("files");
  if (files.some((file) => file.mime.startsWith("image/"))) available.add("images");
  const types = QUICK_INPUT_TYPES.filter((kind) => available.has(kind));
  if (!types.length) return null;

  return {
    text,
    files,
    types,
    textPreview: trimmed ? trimmed.replace(/[\r\n\t]+/g, " ").slice(0, 180) : null,
    totalBytes: textBytes + fileBytes,
  };
}

export function replaceQuickInputText(
  input: PendingQuickInput,
  text: string,
): PendingQuickInput | null {
  if (!text.trim()) return null;
  const textBytes = byteLength(text);
  if (textBytes > QUICK_INPUT_LIMITS.textBytes) {
    throw new QuickInputError("粘贴文本超过 1 MB 上限");
  }
  const trimmed = text.trim();
  let isJson = false;
  try {
    JSON.parse(trimmed);
    isJson = true;
  } catch {
    /* 普通文本继续按 text 处理 */
  }
  const available = new Set<QuickInputType>(["text"]);
  if (isJson) available.add("json");
  if (input.files.length) available.add("files");
  if (input.files.some((file) => file.mime.startsWith("image/"))) available.add("images");
  return {
    ...input,
    text,
    types: QUICK_INPUT_TYPES.filter((kind) => available.has(kind)),
    textPreview: trimmed.replace(/[\r\n\t]+/g, " ").slice(0, 180),
    totalBytes: textBytes + input.files.reduce((sum, file) => sum + file.size, 0),
  };
}

function readFileBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? new Error(`读取「${file.name}」失败`));
    reader.onload = () => {
      const value = typeof reader.result === "string" ? reader.result : "";
      const comma = value.indexOf(",");
      if (comma < 0) {
        reject(new Error(`读取「${file.name}」失败`));
        return;
      }
      resolve(value.slice(comma + 1));
    };
    reader.readAsDataURL(file);
  });
}

export async function toQuickInputStageInput(
  input: PendingQuickInput,
): Promise<QuickInputStageInput> {
  const files = await Promise.all(
    input.files.map(async (file) => ({
      name: file.name,
      mime: file.mime,
      data: await readFileBase64(file.file),
    })),
  );
  return { text: input.text, files };
}

export function quickInputTypeLabel(kind: QuickInputType) {
  return {
    text: "文本",
    json: "JSON",
    files: "文件",
    images: "图片",
  }[kind];
}

export function quickInputSummary(input: PendingQuickInput) {
  const parts = input.types.map(quickInputTypeLabel);
  if (input.files.length) {
    parts.push(`${input.files.length} 个文件`);
  }
  if (input.textPreview) {
    parts.push(`“${input.textPreview.slice(0, 42)}${input.textPreview.length > 42 ? "…" : ""}”`);
  }
  return parts.join(" · ");
}

export function quickInputChipLabel(input: PendingQuickInput) {
  const imageCount = input.files.filter((file) => file.mime.startsWith("image/")).length;
  const fileLabel = input.files.length
    ? imageCount === input.files.length
      ? `${imageCount} 个图片`
      : imageCount
        ? `${input.files.length} 个文件（${imageCount} 图片）`
        : `${input.files.length} 个文件`
    : "";
  if (input.textPreview) {
    const preview =
      input.textPreview.length > 34 ? `${input.textPreview.slice(0, 34)}…` : input.textPreview;
    const kind = input.types.includes("json") ? "JSON" : "文本";
    return [kind, preview, fileLabel].filter(Boolean).join(" · ");
  }
  return fileLabel || input.types.map(quickInputTypeLabel).join(" · ");
}

export function acceptsQuickInput(
  accepted: readonly QuickInputType[],
  available: readonly QuickInputType[],
) {
  return accepted.some((kind) => available.includes(kind));
}
