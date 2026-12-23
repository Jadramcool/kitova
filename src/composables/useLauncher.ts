import { computed, shallowRef } from "vue";
import { api } from "../api";
import { buildLauncherItems, rankLauncherItems } from "../lib/launcher";
import { toQuickInputStageInput, type PendingQuickInput } from "../lib/quickInput";
import type { LauncherApp, LauncherItem } from "../types/launcher";
import type { CatalogEntry } from "../types/toolbox";
import { useRecentTools } from "./useRecentTools";

export interface LauncherActionResult {
  ok: boolean;
  message: string;
}

const CACHE_KEY = "kitova.launcher.cache.v1";

interface LauncherCache {
  version: 1;
  apps: LauncherApp[];
  features: CatalogEntry[];
  pinnedIds: string[];
  revision: number | null;
  scannedAt: number;
  warning: string;
}

function readLauncherCache(): LauncherCache | null {
  try {
    const raw = window.localStorage.getItem(CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<LauncherCache>;
    if (
      !parsed ||
      parsed.version !== 1 ||
      !Array.isArray(parsed.apps) ||
      !Array.isArray(parsed.features)
    ) {
      return null;
    }
    return {
      version: 1,
      apps: parsed.apps as LauncherApp[],
      features: parsed.features as CatalogEntry[],
      pinnedIds: Array.isArray(parsed.pinnedIds) ? parsed.pinnedIds.map(String) : [],
      revision: typeof parsed.revision === "number" ? parsed.revision : null,
      scannedAt: typeof parsed.scannedAt === "number" ? parsed.scannedAt : 0,
      warning: typeof parsed.warning === "string" ? parsed.warning : "",
    };
  } catch {
    return null;
  }
}

function writeLauncherCache(cache: LauncherCache): void {
  try {
    window.localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
  } catch {
    /* 隐私模式或配额不足时忽略：缓存只是首帧优化 */
  }
}

export function useLauncher() {
  const cached = readLauncherCache();
  const apps = shallowRef<LauncherApp[]>(cached?.apps ?? []);
  const features = shallowRef<CatalogEntry[]>(cached?.features ?? []);
  const loading = shallowRef(false);
  const scanning = shallowRef(false);
  const warning = shallowRef(cached?.warning ?? "");
  const appError = shallowRef("");
  const featureError = shallowRef("");
  const error = computed(() => appError.value || featureError.value);
  const runningKey = shallowRef("");
  const scannedAt = shallowRef(cached?.scannedAt ?? 0);
  const pinnedIds = shallowRef<string[]>(cached?.pinnedIds ?? []);
  const { recentTools, rememberTool } = useRecentTools();
  let requestSequence = 0;
  let featureRequest = 0;
  let revision: number | null = null;
  let featuresLoaded = false;
  const iconEpoch = shallowRef(0);

  function persistCache() {
    writeLauncherCache({
      version: 1,
      apps: apps.value.map((app) => (app.icon?.startsWith("data:") ? { ...app, icon: null } : app)),
      features: features.value,
      pinnedIds: pinnedIds.value,
      revision,
      scannedAt: scannedAt.value,
      warning: warning.value,
    });
  }

  const items = computed(() =>
    buildLauncherItems(apps.value, features.value, recentTools.value, pinnedIds.value),
  );
  const appCount = computed(() => apps.value.length);
  const featureCount = computed(() => features.value.length);

  async function refreshFeatures() {
    const sequence = ++featureRequest;
    try {
      const catalog = await api.toolboxCatalog();
      if (sequence !== featureRequest) return;
      features.value = catalog;
      featuresLoaded = true;
      featureError.value = "";
    } catch (cause) {
      if (sequence !== featureRequest) return;
      featuresLoaded = false;
      featureError.value = String(cause);
    }
  }

  async function refresh(forceApps = false) {
    const sequence = ++requestSequence;
    loading.value = revision === null && apps.value.length === 0;
    scanning.value = forceApps;
    const catalog = forceApps || !featuresLoaded ? refreshFeatures() : undefined;
    try {
      const result = await api.launcherApps(forceApps, revision);
      if (sequence !== requestSequence) return;
      appError.value = "";
      if (result) {
        apps.value = result.apps;
        pinnedIds.value =
          result.pinned ?? result.apps.filter((app) => app.pinned).map((app) => app.id);
        revision = result.revision;
        scannedAt.value = result.scannedAt;
        warning.value = result.warning ?? "";
        iconEpoch.value += 1;
        persistCache();
      } else if (catalog) {
        await catalog;
        if (sequence === requestSequence) persistCache();
      }
    } catch (cause) {
      if (sequence === requestSequence) appError.value = String(cause);
    } finally {
      await catalog;
      if (sequence === requestSequence) {
        loading.value = false;
        scanning.value = false;
      }
    }
  }

  async function launch(
    item: LauncherItem,
    quickInput: PendingQuickInput | null = null,
  ): Promise<LauncherActionResult> {
    if (!item.runnable) {
      return { ok: false, message: item.notice ?? "这个条目当前不可执行" };
    }
    if (quickInput && item.kind !== "feature") {
      return { ok: false, message: "普通应用不能接收快捷面板粘贴内容" };
    }
    if (runningKey.value) return { ok: false, message: "正在启动，请稍候" };

    runningKey.value = item.key;
    try {
      const quickInputId = quickInput
        ? (await api.quickInputStage(await toQuickInputStageInput(quickInput))).id
        : null;
      const message =
        item.kind === "app"
          ? await api.launcherLaunchApp(item.app.id)
          : await api.runFeature(item.feature.source, quickInputId);

      if (item.kind === "app") {
        const now = Date.now();
        apps.value = apps.value.map((app) =>
          app.id === item.app.id ? { ...app, lastUsedAt: now, useCount: app.useCount + 1 } : app,
        );
        persistCache();
      } else {
        rememberTool(item.key);
      }
      return { ok: true, message: message || `已打开：${item.name}` };
    } catch (cause) {
      return { ok: false, message: String(cause) };
    } finally {
      runningKey.value = "";
    }
  }

  async function togglePin(item: LauncherItem): Promise<LauncherActionResult> {
    const pinned = !item.pinned;
    try {
      await api.launcherSetPinned(item.key, pinned);
      pinnedIds.value = pinned
        ? [...new Set([...pinnedIds.value, item.key])]
        : pinnedIds.value.filter((id) => id !== item.key);
      if (item.kind === "app") {
        apps.value = apps.value.map((app) => (app.id === item.app.id ? { ...app, pinned } : app));
      }
      persistCache();
      return { ok: true, message: pinned ? `已固定：${item.name}` : `已取消固定：${item.name}` };
    } catch (cause) {
      return { ok: false, message: String(cause) };
    }
  }

  return {
    apps,
    features,
    items,
    loading,
    scanning,
    warning,
    error,
    runningKey,
    scannedAt,
    appCount,
    featureCount,
    pinnedIds,
    iconEpoch,
    recentTools,
    rank: rankLauncherItems,
    refresh,
    refreshFeatures,
    launch,
    togglePin,
  };
}
