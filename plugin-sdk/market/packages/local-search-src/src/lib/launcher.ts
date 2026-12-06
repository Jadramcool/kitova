import { shortPath } from "./format";
import type { SearchItem } from "../types";

export const MAX_LAUNCHER_RESULTS = 20;
export const MAX_LAUNCHER_TITLE_BYTES = 512;

export interface LauncherProviderBinding {
  item: SearchItem;
  request: number;
}

export interface LauncherProviderPayload {
  items: KitovaLauncherItem[];
  bindings: Map<string, LauncherProviderBinding>;
}

export function launcherPathKey(path: string): string {
  return path.trim().replace(/\//g, "\\").replace(/\\+/g, "\\").toLowerCase();
}

export function selectLauncherItems(
  items: readonly SearchItem[],
  limit = MAX_LAUNCHER_RESULTS,
): SearchItem[] {
  const boundedLimit = Math.max(0, Math.min(limit, MAX_LAUNCHER_RESULTS));
  if (!boundedLimit) return [];

  const selected: SearchItem[] = [];
  const seenPaths = new Set<string>();
  for (const item of items) {
    if (!item.available || !item.id || !item.name) continue;
    const key = launcherPathKey(item.path);
    if (!key || seenPaths.has(key)) continue;
    seenPaths.add(key);
    selected.push(item);
    if (selected.length >= boundedLimit) break;
  }
  return selected;
}

export function truncateUtf8(value: string, maxBytes = MAX_LAUNCHER_TITLE_BYTES): string {
  if (maxBytes <= 0) return "";
  const encoder = new TextEncoder();
  if (encoder.encode(value).length <= maxBytes) return value;

  const ellipsis = "…";
  const ellipsisBytes = encoder.encode(ellipsis).length;
  if (ellipsisBytes >= maxBytes) return "";

  const budget = maxBytes - ellipsisBytes;
  let result = "";
  let used = 0;
  for (const character of value) {
    const bytes = encoder.encode(character).length;
    if (used + bytes > budget) break;
    result += character;
    used += bytes;
  }
  return `${result}${ellipsis}`;
}

export function createOpaqueLauncherId(): string {
  const cryptoApi = globalThis.crypto;
  if (typeof cryptoApi?.randomUUID === "function") {
    return `local-search:${cryptoApi.randomUUID()}`;
  }
  if (typeof cryptoApi?.getRandomValues === "function") {
    const bytes = new Uint8Array(16);
    cryptoApi.getRandomValues(bytes);
    return `local-search:${Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("")}`;
  }
  return `local-search:${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

export function buildLauncherProviderPayload(
  items: readonly SearchItem[],
  request: number,
  createId: () => string = createOpaqueLauncherId,
): LauncherProviderPayload {
  const selected = selectLauncherItems(items);
  const usedIds = new Set<string>();
  const payload: LauncherProviderPayload = {
    items: [],
    bindings: new Map(),
  };

  selected.forEach((item, index) => {
    const generated = createId().trim();
    let id = generated || `local-search:${request}:${index + 1}`;
    if (usedIds.has(id)) id = `${id}:${index + 1}`;
    usedIds.add(id);

    const subtitle = item.parentPath.trim() ? shortPath(item.parentPath, 88) : undefined;
    payload.items.push({
      id,
      title: truncateUtf8(item.name),
      ...(subtitle ? { subtitle } : {}),
    });
    payload.bindings.set(id, { item, request });
  });

  return payload;
}