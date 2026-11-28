import { ref } from "vue";

export interface RecentTool {
  key: string;
  at: number;
}

const STORAGE_KEY = "kitova.workbench.recent";
const MAX_RECENT = 4;

function isRecentTool(value: unknown): value is RecentTool {
  if (typeof value !== "object" || value === null) return false;
  const item = value as Partial<RecentTool>;
  return typeof item.key === "string" && typeof item.at === "number";
}

function load(): RecentTool[] {
  try {
    const raw = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]") as unknown;
    return Array.isArray(raw) ? raw.filter(isRecentTool).slice(0, MAX_RECENT) : [];
  } catch {
    return [];
  }
}

const recentTools = ref<RecentTool[]>(load());

export function useRecentTools() {
  function rememberTool(key: string) {
    recentTools.value = [
      { key, at: Date.now() },
      ...recentTools.value.filter((item) => item.key !== key),
    ].slice(0, MAX_RECENT);
    localStorage.setItem(STORAGE_KEY, JSON.stringify(recentTools.value));
  }

  return { recentTools, rememberTool };
}
