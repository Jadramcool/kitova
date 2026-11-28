import type { CatalogEntry } from "../types/toolbox";

/** 旧版单功能搜索的基础过滤；统一启动器会继续复用可执行判定与状态说明。 */
export function filterCatalogEntries(entries: CatalogEntry[], query: string) {
  const q = query.trim().toLowerCase();
  if (!q) return entries;
  return entries.filter(
    (entry) =>
      entry.name.toLowerCase().includes(q) ||
      entry.description.toLowerCase().includes(q) ||
      entry.origin.toLowerCase().includes(q),
  );
}

/** 可执行 = 已启用 + 已授权 + 有执行路径。 */
export function isCatalogRunnable(entry: CatalogEntry) {
  return entry.enabled && entry.authorized && entry.runnable;
}

/** 不可执行时说明原因与去处。 */
export function catalogNotice(entry: CatalogEntry): string | null {
  if (entry.kind === "widget" && !entry.runnable) return "常驻组件 —— 当前版本没有看板可以承载它";
  if (!entry.authorized) return "插件待授权 —— 到「插件」页授权后可执行";
  if (!entry.enabled) return "已停用 —— 到「插件」页开启后可执行";
  return null;
}

/** 单级功能列表的循环导航。 */
export function stepCatalogIndex(current: number, delta: number, count: number) {
  if (count <= 0) return 0;
  return (current + delta + count) % count;
}
