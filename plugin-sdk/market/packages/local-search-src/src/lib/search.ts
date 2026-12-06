import type {
  SearchCategory,
  SearchItem,
  SearchKind,
  SearchSort,
} from "../types";

export interface CategoryDefinition {
  id: SearchCategory;
  label: string;
  kind: SearchKind;
  extensions: string[];
}

export const SEARCH_CATEGORIES: CategoryDefinition[] = [
  { id: "all", label: "全部", kind: "all", extensions: [] },
  { id: "folder", label: "文件夹", kind: "folder", extensions: [] },
  { id: "excel", label: "EXCEL", kind: "file", extensions: ["xls", "xlsx", "csv"] },
  { id: "word", label: "WORD", kind: "file", extensions: ["doc", "docx", "rtf"] },
  { id: "ppt", label: "PPT", kind: "file", extensions: ["ppt", "pptx"] },
  { id: "pdf", label: "PDF", kind: "file", extensions: ["pdf"] },
  {
    id: "image",
    label: "图片",
    kind: "file",
    extensions: ["png", "jpg", "jpeg", "bmp", "gif", "webp", "ico", "psd", "ai", "svg"],
  },
  {
    id: "video",
    label: "视频",
    kind: "file",
    extensions: ["mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "ogv"],
  },
  {
    id: "audio",
    label: "音频",
    kind: "file",
    extensions: ["mp3", "wav", "flac", "aac", "ogg", "m4a", "opus", "wma"],
  },
  {
    id: "archive",
    label: "压缩文件",
    kind: "file",
    extensions: ["zip", "rar", "7z", "gz", "tar", "bz2", "xz"],
  },
];

export function categoryDefinition(category: SearchCategory): CategoryDefinition {
  return SEARCH_CATEGORIES.find((item) => item.id === category) ?? SEARCH_CATEGORIES[0]!;
}

export function isSearchCategory(value: unknown): value is SearchCategory {
  return typeof value === "string" && SEARCH_CATEGORIES.some((item) => item.id === value);
}

export function isSearchSort(value: unknown): value is SearchSort {
  return value === "relevance" || value === "modified_desc" || value === "name_asc" || value === "size_desc";
}

export function sortSearchItems(items: SearchItem[], mode: SearchSort): SearchItem[] {
  const next = [...items];
  if (mode === "relevance") return next;
  next.sort((left, right) => {
    if (mode === "modified_desc") {
      return right.modifiedAt - left.modifiedAt || left.name.localeCompare(right.name, "zh-CN");
    }
    if (mode === "size_desc") {
      return right.size - left.size || left.name.localeCompare(right.name, "zh-CN");
    }
    return left.name.localeCompare(right.name, "zh-CN");
  });
  return next;
}

export function nextSortMode(mode: SearchSort): SearchSort {
  if (mode === "modified_desc") return "name_asc";
  if (mode === "name_asc") return "size_desc";
  if (mode === "size_desc") return "relevance";
  return "modified_desc";
}

export function sortLabel(mode: SearchSort): string {
  if (mode === "modified_desc") return "按修改时间降序";
  if (mode === "name_asc") return "按名称升序";
  if (mode === "size_desc") return "按大小降序";
  return "按相关度";
}

export interface HighlightPart {
  text: string;
  match: boolean;
}

export function highlightParts(text: string, query: string): HighlightPart[] {
  const needle = query.trim().toLocaleLowerCase();
  if (!needle) return [{ text, match: false }];
  const lower = text.toLocaleLowerCase();
  const parts: HighlightPart[] = [];
  let cursor = 0;
  let index = lower.indexOf(needle);
  while (index >= 0) {
    if (index > cursor) parts.push({ text: text.slice(cursor, index), match: false });
    parts.push({ text: text.slice(index, index + needle.length), match: true });
    cursor = index + needle.length;
    index = lower.indexOf(needle, cursor);
  }
  if (cursor < text.length) parts.push({ text: text.slice(cursor), match: false });
  return parts.length ? parts : [{ text, match: false }];
}