import { defineAsyncComponent, type Component } from "vue";

/**
 * 宿主内建工具窗口注册表。
 *
 * 这些不是主应用导航页，而是独立窗口按 hash 启动的完整工具视图。
 * 用动态 import 分块，避免 `App.vue` 把所有内建工具静态打进同一入口 chunk；
 * 新增工具时只改本文件与对应视图，不再修改主入口的 import / v-if 链。
 */
const HOST_TOOL_VIEWS: Record<string, Component> = {
  clipboard: defineAsyncComponent(() => import("../ClipboardView.vue")),
  "quick-note": defineAsyncComponent(() => import("../QuickNoteView.vue")),
  timer: defineAsyncComponent(() => import("../TimerView.vue")),
  "script-runner": defineAsyncComponent(() => import("../ScriptRunnerView.vue")),
  "system-info": defineAsyncComponent(() => import("../SystemInfoView.vue")),
};

/** 从 `#/timer?...` 这类 hash 中取窗口路由 key。 */
export function hostToolRoute(hash: string): string {
  return hash.replace(/^#\/?/, "").split(/[?&#]/, 1)[0] ?? "";
}

export function hostToolViewForHash(hash: string): Component | null {
  return HOST_TOOL_VIEWS[hostToolRoute(hash)] ?? null;
}
