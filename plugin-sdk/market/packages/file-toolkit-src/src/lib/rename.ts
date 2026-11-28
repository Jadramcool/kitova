import type { FileEntry, RenamePlanItem, RenameSettings } from "../types";

const RESERVED_WINDOWS_NAMES = new Set([
  "CON",
  "PRN",
  "AUX",
  "NUL",
  "CONIN$",
  "CONOUT$",
  ...Array.from({ length: 9 }, (_, index) => `COM${index + 1}`),
  ...Array.from({ length: 9 }, (_, index) => `LPT${index + 1}`),
]);

export function fileStem(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
}

export function fileExtension(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot) : "";
}

export function compactDate(timestamp: number): string {
  const date = new Date(timestamp || Date.now());
  if (Number.isNaN(date.getTime())) return "0000-00-00";
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function applyCase(value: string, mode: RenameSettings["caseMode"]): string {
  if (mode === "lower") return value.toLocaleLowerCase();
  if (mode === "upper") return value.toLocaleUpperCase();
  return value;
}

export function replaceStem(stem: string, settings: RenameSettings): string {
  if (!settings.find) return stem;
  if (settings.useRegex) {
    try {
      return stem.replace(new RegExp(settings.find, "g"), settings.replace);
    } catch {
      return stem;
    }
  }
  return stem.split(settings.find).join(settings.replace);
}

export function sanitizeStem(value: string): string {
  const cleaned = value
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "-")
    .replace(/\s+/g, " ")
    .replace(/[. ]+$/g, "")
    .trim();
  return cleaned || "file";
}

export function validateNewFileName(name: string): string | null {
  if (!name.trim()) return "文件名为空";
  if (/[<>:"/\\|?*\u0000-\u001f]/.test(name)) return "文件名包含 Windows 非法字符";
  if (name.endsWith(".") || name.endsWith(" ")) return "文件名不能以点或空格结尾";
  const stem = name.split(".", 1)[0]?.trim().toLocaleUpperCase() ?? "";
  if (RESERVED_WINDOWS_NAMES.has(stem)) return "Windows 保留名";
  return null;
}

export function renameRuleError(settings: RenameSettings): string | null {
  if (!settings.useRegex || !settings.find) return null;
  try {
    new RegExp(settings.find);
    return null;
  } catch {
    return "正则表达式无效";
  }
}

function integerSetting(
  value: number,
  fallback: number,
  minimum: number,
  maximum: number,
): number {
  const numeric = Number(value);
  if ((value as number | string) === "" || !Number.isFinite(numeric)) return fallback;
  return Math.min(maximum, Math.max(minimum, Math.trunc(numeric)));
}

export function makeNewName(
  file: FileEntry,
  index: number,
  settings: RenameSettings,
): string {
  const originalStem = fileStem(file.name);
  const replacement = applyCase(replaceStem(originalStem, settings), settings.caseMode);
  const startIndex = integerSetting(settings.startIndex, 1, 0, 999_999);
  const padding = integerSetting(settings.padding, 2, 1, 12);
  const sequence = String(startIndex + index).padStart(padding, "0");
  const tokens: Record<string, string> = {
    name: replacement,
    index: sequence,
    date: compactDate(file.modifiedMs),
    bytes: String(file.size),
    ext: file.extension,
  };
  // 单次展开，避免文件名里的 "{index}"、"$&" 等文本被当成模板或替换指令。
  const stem = settings.template.replace(
    /\{(name|index|date|bytes|ext)\}/g,
    (token) => tokens[token.slice(1, -1)] ?? token,
  );
  return `${sanitizeStem(stem)}${fileExtension(file.name)}`;
}

function directoryKey(path: string): string {
  const normalized = path.replaceAll("/", "\\");
  const separator = normalized.lastIndexOf("\\");
  return (separator >= 0 ? normalized.slice(0, separator) : "").toLocaleLowerCase();
}

function targetKey(path: string, name: string): string {
  return `${directoryKey(path)}\u0000${name.toLocaleLowerCase()}`;
}

export function buildRenamePlan(
  files: FileEntry[],
  selectedPaths: Set<string>,
  settings: RenameSettings,
): RenamePlanItem[] {
  const selected = files.filter((file) => selectedPaths.has(file.path));
  const selectedSet = new Set(selected.map((file) => file.path.toLocaleLowerCase()));
  const planned = selected.map((file, index) => ({
    sourcePath: file.path,
    oldName: file.name,
    newName: makeNewName(file, index, settings),
    conflict: "",
    unchanged: false,
  }));
  const targetCounts = new Map<string, number>();
  for (const item of planned) {
    const key = targetKey(item.sourcePath, item.newName);
    targetCounts.set(key, (targetCounts.get(key) ?? 0) + 1);
  }
  const existingTargets = new Set(
    files
      .filter((file) => !selectedSet.has(file.path.toLocaleLowerCase()))
      .map((file) => targetKey(file.path, file.name)),
  );
  const selectedSources = new Set(
    selected.map((file) => targetKey(file.path, file.name)),
  );
  for (const item of planned) {
    const key = targetKey(item.sourcePath, item.newName);
    const currentKey = targetKey(item.sourcePath, item.oldName);
    item.unchanged = item.oldName === item.newName;
    const invalidName = validateNewFileName(item.newName);
    if (invalidName) item.conflict = invalidName;
    else if (targetCounts.get(key)! > 1) item.conflict = "同目录批次内重名";
    else if (key !== currentKey && selectedSources.has(key)) {
      item.conflict = "目标仍是批次内待改名文件";
    }
    else if (existingTargets.has(key)) item.conflict = "目录中已有同名文件";
  }
  return planned;
}
