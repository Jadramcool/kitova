import type { PluginRuntimeStatus, PluginRuntimeWindow } from "../types";

/** 资源监控页的筛选口径：三类状态互斥，便于计数与筛选保持一致。 */
export type RuntimeFilter = "all" | "visible" | "background" | "idle";
export type RuntimeState = "visible" | "background" | "idle";

const WINDOW_LABELS: Record<PluginRuntimeWindow["kind"], string> = {
  visible: "可见窗口",
  provider: "快捷 provider",
  dynamic: "动态后台页",
  action: "无头动作",
  background: "后台窗口",
};

export function runtimeState(status: PluginRuntimeStatus): RuntimeState {
  if (!status.running) return "idle";
  return status.visible ? "visible" : "background";
}

export function runtimeStateLabel(state: RuntimeState): string {
  if (state === "visible") return "运行中";
  if (state === "background") return "后台运行";
  return "未运行";
}

export function runtimeStateTag(state: RuntimeState): string {
  if (state === "visible") return "ok";
  if (state === "background") return "on";
  return "";
}

export function runtimeWindowLabel(kind: PluginRuntimeWindow["kind"]): string {
  return WINDOW_LABELS[kind] ?? kind;
}

export function runtimeFilterCounts(
  list: readonly PluginRuntimeStatus[],
): Record<RuntimeFilter, number> {
  const counts: Record<RuntimeFilter, number> = {
    all: list.length,
    visible: 0,
    background: 0,
    idle: 0,
  };
  for (const item of list) {
    counts[runtimeState(item)] += 1;
  }
  return counts;
}

export function filterRuntimeStatuses(
  list: readonly PluginRuntimeStatus[],
  filter: RuntimeFilter,
): PluginRuntimeStatus[] {
  if (filter === "all") return [...list];
  return list.filter((item) => runtimeState(item) === filter);
}

/** 活动插件按内存降序，未运行插件排在后面并按名称排序。 */
export function sortRuntimeStatuses(list: readonly PluginRuntimeStatus[]): PluginRuntimeStatus[] {
  return [...list].sort((a, b) => {
    const aIdle = runtimeState(a) === "idle" ? 1 : 0;
    const bIdle = runtimeState(b) === "idle" ? 1 : 0;
    if (aIdle !== bIdle) return aIdle - bIdle;
    if (a.memoryBytes !== b.memoryBytes) return b.memoryBytes - a.memoryBytes;
    return a.name.localeCompare(b.name, "zh-CN");
  });
}

export interface RuntimeSummary {
  visible: number;
  background: number;
  active: number;
  memoryBytes: number;
  cpuPercent: number;
  processCount: number;
}

export function summarizeRuntime(list: readonly PluginRuntimeStatus[]): RuntimeSummary {
  const summary: RuntimeSummary = {
    visible: 0,
    background: 0,
    active: 0,
    memoryBytes: 0,
    cpuPercent: 0,
    processCount: 0,
  };
  for (const item of list) {
    const state = runtimeState(item);
    if (state === "visible") summary.visible += 1;
    if (state === "background") summary.background += 1;
    if (!item.running) continue;
    summary.active += 1;
    summary.memoryBytes += item.memoryBytes;
    summary.cpuPercent += item.cpuPercent;
    summary.processCount += item.processCount;
  }
  return summary;
}

/** 每个运行行相对当前最高内存的条形比例（最小 2% 保证非零可读）。 */
export function runtimeMemoryShare(status: PluginRuntimeStatus, maxMemory: number): number {
  if (!status.running || status.memoryBytes <= 0 || maxMemory <= 0) return 0;
  return Math.max(2, Math.min(100, Math.round((status.memoryBytes / maxMemory) * 100)));
}
