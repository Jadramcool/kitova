import { catalogNotice, isCatalogRunnable } from "./featureLauncher";
import { acceptsQuickInput } from "./quickInput";
import type { RecentTool } from "../composables/useRecentTools";
import type {
  AppLauncherItem,
  FeatureLauncherItem,
  LauncherApp,
  LauncherItem,
} from "../types/launcher";
import type { CatalogEntry } from "../types/toolbox";
import type { QuickInputType } from "../types/quickInput";

type PinyinFn = (
  text: string,
  options?: {
    toneType?: "none";
    nonZh?: "consecutive";
    v?: boolean;
    type?: "array";
  },
) => string[];

let pinyinFn: PinyinFn | null = null;
let pinyinLoadPromise: Promise<boolean> | null = null;

export function isPinyinLoaded(): boolean {
  return pinyinFn !== null;
}

export function ensurePinyinLoaded(): Promise<boolean> {
  if (pinyinFn !== null) return Promise.resolve(true);
  if (pinyinLoadPromise) return pinyinLoadPromise;
  pinyinLoadPromise = import("pinyin-pro")
    .then((mod) => {
      pinyinFn = mod.pinyin as PinyinFn;
      return true;
    })
    .catch(() => {
      pinyinLoadPromise = null;
      return false;
    });
  return pinyinLoadPromise;
}

const pinyinCache = new Map<string, { full: string; initials: string }>();
const zhCollator = new Intl.Collator("zh-CN");
const CJK_RE = /[\u3400-\u9fff]/;

function compact(value: string) {
  return value.toLocaleLowerCase().replace(/[\s\-_.·]+/g, "");
}

function searchablePinyin(value: string) {
  if (!CJK_RE.test(value) || !pinyinFn) {
    return { full: "", initials: "" };
  }
  const cached = pinyinCache.get(value);
  if (cached) return cached;

  const parts = pinyinFn(value, {
    toneType: "none",
    nonZh: "consecutive",
    v: true,
    type: "array",
  });
  const full = parts.join("").toLocaleLowerCase();
  const initials = parts
    .map((part) => part.trim()[0] ?? "")
    .join("")
    .toLocaleLowerCase();
  const result = { full, initials };
  pinyinCache.set(value, result);
  return result;
}

function appOrigin(app: LauncherApp) {
  switch (app.source) {
    case "common":
      return "所有用户开始菜单";
    case "apps-folder":
      return "Windows 应用";
    case "manual":
      return "手动添加";
    default:
      return "当前用户开始菜单";
  }
}

export function buildLauncherItems(
  apps: LauncherApp[],
  features: CatalogEntry[],
  recentTools: RecentTool[],
  pinnedIds: string[] = [],
): LauncherItem[] {
  const recentByKey = new Map(recentTools.map((entry) => [entry.key, entry.at]));
  const pinned = new Set(pinnedIds);
  const appItems: LauncherItem[] = apps.map((app) => ({
    kind: "app",
    key: app.id,
    name: app.name,
    description: "",
    icon: "\ue7c4",
    iconUrl: app.icon,
    origin: appOrigin(app),
    badge: "应用",
    runnable: true,
    notice: null,
    pinned: app.pinned || pinned.has(app.id),
    recentAt: app.lastUsedAt ?? 0,
    useCount: app.useCount,
    app,
  }));
  const featureItems: LauncherItem[] = features.map((feature) => ({
    kind: "feature",
    key: feature.key,
    name: feature.name,
    description: feature.description || feature.origin,
    icon: feature.icon || "\ue8fd",
    iconUrl: null,
    origin: feature.origin,
    badge: feature.kind === "module" ? "窗口" : "工具",
    runnable: isCatalogRunnable(feature),
    notice: catalogNotice(feature),
    pinned: pinned.has(feature.key),
    recentAt: recentByKey.get(feature.key) ?? 0,
    useCount: 0,
    feature,
  }));
  return [...appItems, ...featureItems];
}

/** 空查询时的浏览布局：应用、工具和固定入口各自占用独立区域。 */
export function browseLauncherItems(items: LauncherItem[]) {
  const apps = rankLauncherItems(
    items.filter((item): item is AppLauncherItem => item.kind === "app" && !item.pinned),
    "",
  ).slice(0, 12);
  const tools = rankLauncherItems(
    items.filter((item): item is FeatureLauncherItem => item.kind === "feature" && !item.pinned),
    "",
  ).slice(0, 8);
  const pinned = rankLauncherItems(
    items.filter((item) => item.pinned),
    "",
  );
  return { apps, tools, pinned, flat: [...apps, ...tools, ...pinned] };
}

export type LauncherMoveDirection = "left" | "right" | "up" | "down";

/** 一个可键盘导航的网格区域，`start` 是该区域在扁平条目中的起点。 */
export interface LauncherNavigationSection {
  start: number;
  count: number;
  columns: number;
}

/**
 * 按当前网格区域移动键盘选择。
 *
 * 左右在当前区域内循环；上下优先在同一区域换行，
 * 到区域边缘时进入下一块或上一块，保证应用、工具和固定入口都能连续导航。
 */
export function moveLauncherSelection(
  current: number,
  direction: LauncherMoveDirection,
  sections: LauncherNavigationSection[],
) {
  const sectionIndex = sections.findIndex(
    (section) =>
      section.count > 0 && current >= section.start && current < section.start + section.count,
  );
  if (sectionIndex === -1) return 0;

  const section = sections[sectionIndex];
  const offset = current - section.start;

  if (direction === "right") return section.start + ((offset + 1) % section.count);
  if (direction === "left") return section.start + ((offset - 1 + section.count) % section.count);

  const verticalTarget = direction === "down" ? offset + section.columns : offset - section.columns;
  if (verticalTarget >= 0 && verticalTarget < section.count) {
    return section.start + verticalTarget;
  }

  const adjacent =
    direction === "down"
      ? sections.slice(sectionIndex + 1).find((entry) => entry.count > 0)
      : [...sections]
          .slice(0, sectionIndex)
          .reverse()
          .find((entry) => entry.count > 0);
  if (!adjacent) return current;

  return direction === "down" ? adjacent.start : adjacent.start + adjacent.count - 1;
}

function relevance(item: LauncherItem, query: string, queryCompact: string) {
  const name = item.name.toLocaleLowerCase();
  const nameCompact = compact(item.name);
  if (name === query || nameCompact === queryCompact) return 1000;
  if (name.startsWith(query) || nameCompact.startsWith(queryCompact)) return 900;

  const { full, initials } = searchablePinyin(item.name);
  if (full === queryCompact || initials === queryCompact) return 880;
  if (full.startsWith(queryCompact) || initials.startsWith(queryCompact)) return 820;
  if (name.includes(query) || nameCompact.includes(queryCompact)) return 720;
  if (full.includes(queryCompact) || initials.includes(queryCompact)) return 650;

  const extra = [
    item.description,
    item.origin,
    item.kind === "feature" ? item.feature.origin : "",
    item.kind === "app" ? item.app.keywords.join(" ") : "",
  ]
    .join(" ")
    .toLocaleLowerCase();
  const extraCompact = compact(extra);
  if (extra.includes(query) || extraCompact.includes(queryCompact)) return 480;
  return 0;
}

function recentWeight(at: number, now: number) {
  if (!at) return 0;
  const ageMinutes = Math.max(0, now - at) / 60_000;
  return Math.max(0, 24 - Math.min(24, Math.floor(ageMinutes / 60)));
}

function defaultOrder(a: LauncherItem, b: LauncherItem) {
  if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
  if (a.recentAt !== b.recentAt) return b.recentAt - a.recentAt;
  if (a.kind !== b.kind) return a.kind === "app" ? -1 : 1;
  if (a.useCount !== b.useCount) return b.useCount - a.useCount;
  return zhCollator.compare(a.name, b.name);
}

export function rankLauncherItems<T extends LauncherItem>(items: T[], rawQuery: string): T[] {
  const query = rawQuery.trim().toLocaleLowerCase();
  const queryCompact = compact(query);
  if (!queryCompact) {
    const ordered = [...items].sort(defaultOrder);
    const preferred = ordered.filter((item) => item.pinned || item.recentAt > 0);
    const preferredKeys = new Set(preferred.map((item) => item.key));
    return [...preferred, ...ordered.filter((item) => !preferredKeys.has(item.key))];
  }

  const now = Date.now();
  return items
    .map((item) => ({ item, score: relevance(item, query, queryCompact) }))
    .filter((entry) => entry.score > 0)
    .sort((a, b) => {
      if (a.score !== b.score) return b.score - a.score;
      const recent = recentWeight(b.item.recentAt, now) - recentWeight(a.item.recentAt, now);
      if (recent !== 0) return recent;
      if (a.item.pinned !== b.item.pinned) return a.item.pinned ? -1 : 1;
      return zhCollator.compare(a.item.name, b.item.name);
    })
    .map((entry) => entry.item);
}

function quickInputScore(item: FeatureLauncherItem, types: readonly QuickInputType[]) {
  const accepted = item.feature.quickInput;
  let score = accepted.filter((kind) => types.includes(kind)).length * 10;
  if (types.includes("json") && accepted.includes("json")) score += 40;
  if (types.includes("images") && accepted.includes("images")) score += 30;
  if (types.includes("files") && accepted.includes("files")) score += 10;
  if (types.includes("text") && accepted.includes("text")) score += 5;
  return score;
}

/**
 * 粘贴内容模式下只保留兼容的 Kitova 功能，不展示普通应用。
 * 搜索词仍优先于内容类型加成，避免用户明确搜索某个工具时被自动排序挤走。
 */
export function rankLauncherItemsForInput(
  items: LauncherItem[],
  rawQuery: string,
  types: readonly QuickInputType[],
) {
  const query = rawQuery.trim().toLocaleLowerCase();
  const queryCompact = compact(query);
  return items
    .filter(
      (item): item is FeatureLauncherItem =>
        item.kind === "feature" && acceptsQuickInput(item.feature.quickInput, types),
    )
    .map((item) => ({
      item,
      inputScore: quickInputScore(item, types),
      textScore: queryCompact ? relevance(item, query, queryCompact) : 0,
    }))
    .filter((entry) => !queryCompact || entry.textScore > 0)
    .sort((a, b) => {
      if (a.textScore !== b.textScore) return b.textScore - a.textScore;
      if (a.inputScore !== b.inputScore) return b.inputScore - a.inputScore;
      return defaultOrder(a.item, b.item);
    })
    .map((entry) => entry.item);
}
