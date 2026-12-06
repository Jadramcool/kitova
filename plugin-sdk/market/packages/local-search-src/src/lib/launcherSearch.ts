import { api } from "../api";
import type {
  SearchCategory,
  SearchItem,
  SearchParams,
  SearchResponse,
  SearchSort,
} from "../types";
import { isSensitiveExtension } from "./format";
import { MAX_LAUNCHER_RESULTS, selectLauncherItems } from "./launcher";
import {
  categoryDefinition,
  isSearchCategory,
  isSearchSort,
  sortSearchItems,
} from "./search";

export const LAUNCHER_CANDIDATE_LIMIT = 120;

export interface LauncherSearchPreferences {
  category: SearchCategory;
  matchPath: boolean;
  sortMode: SearchSort;
}

export interface LauncherSearchDependencies {
  loadStorage: () => Promise<Record<string, unknown>>;
  launcherSearch: (params: SearchParams) => Promise<SearchResponse>;
}

export const DEFAULT_LAUNCHER_SEARCH_PREFERENCES: LauncherSearchPreferences = {
  category: "all",
  matchPath: false,
  sortMode: "modified_desc",
};

export function normalizeLauncherSearchPreferences(
  value: unknown,
): LauncherSearchPreferences {
  if (!value || typeof value !== "object") {
    return { ...DEFAULT_LAUNCHER_SEARCH_PREFERENCES };
  }
  const candidate = value as Partial<LauncherSearchPreferences>;
  return {
    category: isSearchCategory(candidate.category)
      ? candidate.category
      : DEFAULT_LAUNCHER_SEARCH_PREFERENCES.category,
    matchPath: candidate.matchPath === true,
    sortMode: isSearchSort(candidate.sortMode)
      ? candidate.sortMode
      : DEFAULT_LAUNCHER_SEARCH_PREFERENCES.sortMode,
  };
}

export function isSensitiveLauncherItem(item: SearchItem): boolean {
  return item.kind === "file" && isSensitiveExtension(item.extension);
}

export function prepareLauncherSearchItems(
  items: readonly SearchItem[],
  sortMode: SearchSort,
): SearchItem[] {
  const sorted = sortSearchItems([...items], sortMode);
  return selectLauncherItems(
    sorted.filter((item) => !isSensitiveLauncherItem(item)),
    MAX_LAUNCHER_RESULTS,
  );
}

export async function searchLauncherWithPreferences(
  query: string,
  signal: AbortSignal,
  dependencies: LauncherSearchDependencies = api,
): Promise<SearchItem[]> {
  const text = query.trim();
  if (!text || signal.aborted) return [];

  let stored: unknown;
  try {
    stored = await dependencies.loadStorage();
  } catch {
    stored = null;
  }
  if (signal.aborted) return [];

  const preferences = normalizeLauncherSearchPreferences(stored);
  const category = categoryDefinition(preferences.category);
  const response = await dependencies.launcherSearch({
    query: text,
    matchPath: preferences.matchPath,
    kind: category.kind,
    extensions: category.extensions,
    limit: LAUNCHER_CANDIDATE_LIMIT,
  });
  if (signal.aborted) return [];

  return prepareLauncherSearchItems(response.items, preferences.sortMode);
}
