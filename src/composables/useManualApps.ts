import { shallowRef } from "vue";
import { api } from "../api";
import type { LauncherApp } from "../types/launcher";

export interface ManualAppsActionResult {
  ok: boolean;
  message: string;
}

export interface ManualAppsPickResult {
  ok: boolean;
  path: string | null;
  message: string;
}

/** 设置页的手动应用管理：系统应用只取统计，列表仅保留 source=manual。 */
export function useManualApps() {
  const apps = shallowRef<LauncherApp[]>([]);
  const totalCount = shallowRef(0);
  const appsFolderCount = shallowRef(0);
  const loading = shallowRef(false);
  const scanning = shallowRef(false);
  const error = shallowRef("");
  const warning = shallowRef("");
  let requestSequence = 0;

  async function refresh(force = false) {
    const sequence = ++requestSequence;
    if (force) scanning.value = true;
    else if (apps.value.length === 0) loading.value = true;
    error.value = "";
    warning.value = "";
    try {
      const result = await api.launcherApps(force);
      if (sequence !== requestSequence) return;
      totalCount.value = result.apps.length;
      appsFolderCount.value = result.apps.filter((app) => app.source === "apps-folder").length;
      apps.value = result.apps.filter((app) => app.source === "manual");
      warning.value = result.warning ?? "";
    } catch (cause) {
      if (sequence === requestSequence) error.value = String(cause);
    } finally {
      if (sequence === requestSequence) {
        loading.value = false;
        scanning.value = false;
      }
    }
  }

  async function pickManualApp(): Promise<ManualAppsPickResult> {
    try {
      return { ok: true, path: await api.launcherPickApp(), message: "" };
    } catch (cause) {
      return { ok: false, path: null, message: String(cause) };
    }
  }

  async function addManualApp(name: string, path: string): Promise<ManualAppsActionResult> {
    try {
      const app = await api.launcherAddApp(name, path);
      apps.value = [...apps.value.filter((entry) => entry.id !== app.id), app].sort((a, b) =>
        a.name.localeCompare(b.name, "zh-CN"),
      );
      totalCount.value += 1;
      return { ok: true, message: `已添加：${app.name}` };
    } catch (cause) {
      return { ok: false, message: String(cause) };
    }
  }

  async function removeManualApp(id: string): Promise<ManualAppsActionResult> {
    const target = apps.value.find((app) => app.id === id);
    if (!target) return { ok: false, message: "手动应用不存在或已被移除" };
    try {
      await api.launcherRemoveManualApp(id);
      apps.value = apps.value.filter((app) => app.id !== id);
      totalCount.value = Math.max(0, totalCount.value - 1);
      return { ok: true, message: `已从快捷面板移除：${target.name}` };
    } catch (cause) {
      return { ok: false, message: String(cause) };
    }
  }

  return {
    apps,
    totalCount,
    appsFolderCount,
    loading,
    scanning,
    error,
    warning,
    refresh,
    pickManualApp,
    addManualApp,
    removeManualApp,
  };
}
