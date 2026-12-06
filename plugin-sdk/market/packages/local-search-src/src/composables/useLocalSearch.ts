import { computed, onBeforeUnmount, onMounted, shallowRef, watch } from "vue";
import { api } from "../api";
import {
  categoryDefinition,
  isSearchCategory,
  isSearchSort,
  nextSortMode,
  sortLabel,
  sortSearchItems,
} from "../lib/search";
import type {
  EverythingHealth,
  FilePreview,
  SearchCategory,
  SearchItem,
  SearchPreferences,
  SearchSort,
} from "../types";

const DEFAULT_PREFERENCES: SearchPreferences = {
  version: 2,
  category: "all",
  sortMode: "modified_desc",
  previewEnabled: true,
  matchPath: false,
  recentQueries: [],
};

export function useLocalSearch() {
  const query = shallowRef("");
  const category = shallowRef<SearchCategory>("all");
  const matchPath = shallowRef(false);
  const previewEnabled = shallowRef(true);
  const sortMode = shallowRef<SearchSort>("modified_desc");
  const items = shallowRef<SearchItem[]>([]);
  const total = shallowRef(0);
  const elapsedMs = shallowRef(0);
  const truncated = shallowRef(false);
  const loading = shallowRef(false);
  const error = shallowRef("");
  const selectedId = shallowRef<string | null>(null);
  const recentQueries = shallowRef<string[]>([]);
  const health = shallowRef<EverythingHealth | null>(null);
  const healthLoading = shallowRef(true);
  const clientStarting = shallowRef(false);
  const preferencesReady = shallowRef(false);
  const preview = shallowRef<FilePreview | null>(null);
  const previewLoading = shallowRef(false);
  const previewError = shallowRef("");

  const currentCategory = computed(() => categoryDefinition(category.value));
  const sortedItems = computed(() => sortSearchItems(items.value, sortMode.value));
  const selectedItem = computed(
    () => sortedItems.value.find((item) => item.id === selectedId.value) ?? null,
  );
  const selectedIndex = computed(() =>
    sortedItems.value.findIndex((item) => item.id === selectedId.value),
  );
  const canSearch = computed(() => Boolean(query.value.trim()) && health.value?.state === "ready");
  const hasQuery = computed(() => Boolean(query.value.trim()));
  const sortLabelText = computed(() => sortLabel(sortMode.value));

  const searchTimer = shallowRef<number | undefined>(undefined);
  let saveTimer: number | undefined;
  let healthPollTimer: number | undefined;
  let searchToken = 0;
  let previewToken = 0;
  let disposed = false;
  const previewCache = new Map<string, FilePreview>();

  function scheduleSearch(delay = 90) {
    window.clearTimeout(searchTimer.value);
    searchTimer.value = window.setTimeout(() => void runSearch(), delay);
  }

  async function runSearch() {
    window.clearTimeout(searchTimer.value);
    const token = ++searchToken;
    const text = query.value.trim();
    if (!text) {
      items.value = [];
      total.value = 0;
      elapsedMs.value = 0;
      truncated.value = false;
      selectedId.value = null;
      error.value = "";
      loading.value = false;
      clearPreviewState();
      return;
    }
    if (health.value?.state !== "ready") {
      items.value = [];
      total.value = 0;
      selectedId.value = null;
      error.value = health.value?.message ?? "Everything 尚未就绪";
      loading.value = false;
      clearPreviewState();
      return;
    }

    loading.value = true;
    error.value = "";
    try {
      const definition = currentCategory.value;
      const response = await api.search({
        query: text,
        matchPath: matchPath.value,
        kind: definition.kind,
        extensions: definition.extensions,
      });
      if (token !== searchToken || disposed) return;
      previewCache.clear();
      items.value = response.items;
      total.value = response.total;
      elapsedMs.value = response.elapsedMs;
      truncated.value = response.truncated;
      selectedId.value = sortSearchItems(response.items, sortMode.value)[0]?.id ?? null;
      rememberQuery(text);
    } catch (cause) {
      if (token !== searchToken || disposed) return;
      items.value = [];
      total.value = 0;
      elapsedMs.value = 0;
      truncated.value = false;
      selectedId.value = null;
      error.value = String(cause);
      clearPreviewState();
    } finally {
      if (token === searchToken && !disposed) loading.value = false;
    }
  }

  async function refreshHealth() {
    healthLoading.value = true;
    try {
      const next = await api.health();
      if (disposed) return;
      health.value = next;
      if (next.state === "ready" && query.value.trim()) scheduleSearch(30);
    } catch (cause) {
      if (!disposed) {
        health.value = {
          state: "clientUnavailable",
          installed: false,
          clientPath: null,
          sdkLoaded: false,
          sdkApiVersion: 0,
          clientVersion: null,
          dbLoaded: false,
          ipcReady: false,
          isAdmin: null,
          errorCode: 0,
          message: String(cause),
        };
      }
    } finally {
      if (!disposed) healthLoading.value = false;
    }
  }

  async function startClient() {
    if (clientStarting.value) return;
    clientStarting.value = true;
    error.value = "";
    try {
      await api.launchClient();
      let attempts = 0;
      const poll = async () => {
        if (disposed) return;
        attempts += 1;
        await refreshHealth();
        if (health.value?.state === "ready" || health.value?.state === "databaseLoading") {
          clientStarting.value = false;
          return;
        }
        if (attempts >= 18) {
          clientStarting.value = false;
          error.value = health.value?.message ?? "Everything 启动超时";
          return;
        }
        healthPollTimer = window.setTimeout(() => void poll(), 600);
      };
      healthPollTimer = window.setTimeout(() => void poll(), 500);
    } catch (cause) {
      clientStarting.value = false;
      error.value = String(cause);
    }
  }

  async function openClient() {
    try {
      await api.openClient();
    } catch (cause) {
      error.value = String(cause);
    }
  }

  async function openItem(item: SearchItem) {
    try {
      await api.openEntry(item.id);
    } catch (cause) {
      error.value = String(cause);
    }
  }

  async function searchLauncher(query: string, signal: AbortSignal): Promise<SearchItem[]> {
    if (signal.aborted) return [];
    const definition = currentCategory.value;
    const response = await api.launcherSearch({
      query,
      matchPath: matchPath.value,
      kind: definition.kind,
      extensions: definition.extensions,
      limit: 80,
    });
    if (signal.aborted) return [];
    return sortSearchItems(response.items, sortMode.value);
  }

  async function openLauncherItem(item: SearchItem) {
    try {
      await api.launcherOpenEntry(item.id);
    } catch (cause) {
      error.value = String(cause);
    }
  }

  async function clearLauncher() {
    try {
      await api.launcherClear();
    } catch {
      /* 无 sidecar 桥时安全降级 */
    }
  }

  async function revealItem(item: SearchItem) {
    try {
      await api.revealEntry(item.id);
    } catch (cause) {
      error.value = String(cause);
    }
  }

  async function copyItemPath(item: SearchItem) {
    try {
      await api.copyText(item.path);
    } catch (cause) {
      error.value = String(cause);
    }
  }

  function clearPreviewState() {
    previewToken += 1;
    preview.value = null;
    previewLoading.value = false;
    previewError.value = "";
  }

  async function loadPreview(item: SearchItem | null) {
    const token = ++previewToken;
    if (!previewEnabled.value || !item) {
      preview.value = null;
      previewLoading.value = false;
      previewError.value = "";
      return;
    }
    const cached = previewCache.get(item.id);
    if (cached) {
      preview.value = cached;
      previewLoading.value = false;
      previewError.value = "";
      return;
    }
    previewLoading.value = true;
    previewError.value = "";
    preview.value = null;
    try {
      const next = await api.previewEntry(item.id);
      if (token !== previewToken || disposed) return;
      previewCache.set(item.id, next);
      preview.value = next;
    } catch (cause) {
      if (token !== previewToken || disposed) return;
      previewError.value = String(cause);
    } finally {
      if (token === previewToken && !disposed) previewLoading.value = false;
    }
  }

  function togglePreview() {
    previewEnabled.value = !previewEnabled.value;
    if (previewEnabled.value) void loadPreview(selectedItem.value);
    else clearPreviewState();
  }

  function cycleSort() {
    sortMode.value = nextSortMode(sortMode.value);
  }

  function moveSelection(delta: number) {
    if (!sortedItems.value.length) return;
    const current = selectedIndex.value;
    const next =
      current < 0
        ? 0
        : Math.min(sortedItems.value.length - 1, Math.max(0, current + delta));
    selectedId.value = sortedItems.value[next]?.id ?? null;
  }

  function selectItem(item: SearchItem) {
    selectedId.value = item.id;
  }

  function cycleCategory(delta: number) {
    const definitions = [
      "all",
      "folder",
      "excel",
      "word",
      "ppt",
      "pdf",
      "image",
      "video",
      "audio",
      "archive",
    ] as const;
    const current = definitions.indexOf(category.value);
    const next = (Math.max(0, current) + delta + definitions.length) % definitions.length;
    category.value = definitions[next] ?? "all";
  }

  function clearQuery() {
    query.value = "";
    window.clearTimeout(searchTimer.value);
    searchToken += 1;
    items.value = [];
    total.value = 0;
    elapsedMs.value = 0;
    truncated.value = false;
    selectedId.value = null;
    loading.value = false;
    clearPreviewState();
  }

  function useRecentQuery(value: string) {
    query.value = value;
  }

  function rememberQuery(value: string) {
    const normalized = value.trim();
    if (!normalized) return;
    recentQueries.value = [
      normalized,
      ...recentQueries.value.filter((item) => item !== normalized),
    ].slice(0, 8);
  }

  function inferLegacyCategory(value: Partial<SearchPreferences> & { kind?: string; extensions?: string }): SearchCategory {
    if (isSearchCategory(value.category)) return value.category;
    if (value.kind === "folder") return "folder";
    const extensions = typeof value.extensions === "string" ? value.extensions : "";
    if (/pdf/i.test(extensions)) return "pdf";
    if (/xlsx?|csv/i.test(extensions)) return "excel";
    if (/docx?|rtf/i.test(extensions)) return "word";
    if (/pptx?/i.test(extensions)) return "ppt";
    if (/png|jpe?g|gif|webp|psd|ai|svg/i.test(extensions)) return "image";
    if (/mp4|mkv|mov|webm/i.test(extensions)) return "video";
    if (/mp3|wav|flac|ogg|m4a/i.test(extensions)) return "audio";
    if (/zip|rar|7z|tar|gz/i.test(extensions)) return "archive";
    return "all";
  }

  function applyPreferences(value: object) {
    const candidate = value as Partial<SearchPreferences> & {
      kind?: string;
      extensions?: string;
    };
    category.value = inferLegacyCategory(candidate);
    matchPath.value = candidate.matchPath === true;
    previewEnabled.value = candidate.previewEnabled !== false;
    sortMode.value = isSearchSort(candidate.sortMode) ? candidate.sortMode : "modified_desc";
    recentQueries.value = Array.isArray(candidate.recentQueries)
      ? candidate.recentQueries.filter((item): item is string => typeof item === "string").slice(0, 8)
      : [];
  }

  function savePreferences() {
    if (!preferencesReady.value) return;
    window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(() => {
      const value: SearchPreferences = {
        version: 2,
        category: category.value,
        sortMode: sortMode.value,
        previewEnabled: previewEnabled.value,
        matchPath: matchPath.value,
        recentQueries: recentQueries.value,
      };
      void api.saveStorage({ ...value }).catch(() => undefined);
    }, 300);
  }

  watch([query, category, matchPath], () => {
    selectedId.value = null;
    clearPreviewState();
    scheduleSearch();
  }, { flush: "post" });
  watch([category, sortMode, previewEnabled, matchPath, recentQueries], savePreferences, {
    flush: "post",
  });
  watch([selectedId, previewEnabled], () => void loadPreview(selectedItem.value), {
    flush: "post",
  });

  onMounted(async () => {
    try {
      const stored = await api.loadStorage();
      if (!disposed) applyPreferences(stored);
    } catch {
      if (!disposed) applyPreferences(DEFAULT_PREFERENCES);
    } finally {
      if (!disposed) preferencesReady.value = true;
    }
    await refreshHealth();
  });

  onBeforeUnmount(() => {
    disposed = true;
    window.clearTimeout(searchTimer.value);
    window.clearTimeout(saveTimer);
    window.clearTimeout(healthPollTimer);
  });

  return {
    query,
    category,
    matchPath,
    previewEnabled,
    sortMode,
    items: sortedItems,
    total,
    elapsedMs,
    truncated,
    loading,
    error,
    selectedId,
    selectedItem,
    selectedIndex,
    recentQueries,
    health,
    healthLoading,
    clientStarting,
    preview,
    previewLoading,
    previewError,
    currentCategory,
    canSearch,
    hasQuery,
    sortLabelText,
    runSearch,
    refreshHealth,
    startClient,
    openClient,
    openItem,
    searchLauncher,
    openLauncherItem,
    clearLauncher,
    revealItem,
    copyItemPath,
    togglePreview,
    cycleSort,
    moveSelection,
    selectItem,
    cycleCategory,
    clearQuery,
    useRecentQuery,
  };
}