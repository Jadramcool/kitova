import type { CatalogEntry } from "../types/toolbox";

/**
 * 工具箱目录的纯计算：显示筛选、搜索、分组、计数。
 *
 * 这些规则原先写在 `ToolboxView.vue` 的 computed 里 —— 而 computed 是**组件内部状态**，
 * 测试碰不到。可实际上它们跟组件没关系：给一串 `CatalogEntry`，算出一个子集或一个分组。
 *
 * 宿主返回的是**全部已声明功能**（未启用 / 待授权的项也要能说明为什么没出现），
 * 而工具箱只该显示其中一部分 —— 过滤口径收在这里，别散回视图层。
 */

/** 功能粒度的中文标签（`kind` 是宿主给的自由字符串，认不出来时原样显示） */
export const KIND_LABEL: Record<string, string> = {
  action: "动作",
  widget: "组件",
  module: "模块",
};

/**
 * 目录里在工具箱中**显示**的部分，两个条件都得满足：
 * - `authorized`：插件已授权并启用（未授权的插件功能点了也打不开）
 * - `enabled`：用户在插件页把它留在了工具箱里
 */
export function visibleEntries(entries: CatalogEntry[]): CatalogEntry[] {
  return entries.filter((e) => e.enabled && e.authorized);
}

/** 被移出工具箱的功能数量（页脚据此给出「还有 N 个未启用」的线索） */
export function countHidden(entries: CatalogEntry[]): number {
  return entries.filter((e) => !e.enabled).length;
}

/** 来自未授权插件的功能数量（授权后会自动出现） */
export function countPending(entries: CatalogEntry[]): number {
  return entries.filter((e) => !e.authorized).length;
}

/**
 * 搜索 + 分类过滤。
 *
 * 搜索支持空格分词、**逐词 AND**：「剪贴 历史」这类多词查询才符合直觉
 * （按整串匹配的话，用户得记住功能的完整名字才能搜到）。
 * 匹配范围包括中文标签 —— 用户搜「组件」时想看的是 widget，不是名字里带"组件"两个字的功能。
 *
 * 分类计数**不影响**这里：计数始终基于全量（见 `countByKind`），否则数字会随搜索跳动。
 *
 * @param visible 已经过 `visibleEntries` 的列表
 */
export function filterEntries(
  visible: CatalogEntry[],
  keyword: string,
  cat: string,
): CatalogEntry[] {
  const terms = keyword.trim().toLowerCase().split(/\s+/).filter(Boolean);

  let list = visible;
  if (terms.length) {
    list = list.filter((e) => {
      const hay = [e.name, e.description, e.origin, KIND_LABEL[e.kind] || e.kind]
        .join(" ")
        .toLowerCase();
      return terms.every((t) => hay.includes(t));
    });
  }

  if (cat === "all") return list;
  if (cat === "system") return list.filter((e) => e.system);
  return list.filter((e) => e.kind === cat);
}

/** 分类计数（左侧栏的角标） */
export interface KindCounts {
  all: number;
  action: number;
  widget: number;
  module: number;
}

/**
 * 各分类的数量。
 *
 * 始终基于**全量** visible 列表，不随搜索变化 —— 否则一边打字一边数字变小，
 * 用户会以为功能被删了。
 */
export function countByKind(visible: CatalogEntry[]): KindCounts {
  return {
    all: visible.length,
    action: visible.filter((e) => e.kind === "action").length,
    widget: visible.filter((e) => e.kind === "widget").length,
    module: visible.filter((e) => e.kind === "module").length,
  };
}

/** 一个来源分组 */
export interface OriginGroup {
  origin: string;
  items: CatalogEntry[];
  /** 组内是否有系统插件（决定它排前面） */
  system: boolean;
}

/** 按来源分组：**系统插件（宿主自带）排最前**，其余保持传入顺序。
 *
 * 排序只比 `system` 这一位，不按名字排 —— 插件顺序由注册表决定（用户在插件页看到的次序），
 * 这里再按字母排一次会让两个页面的顺序对不上。
 */
export function groupByOrigin(entries: CatalogEntry[]): OriginGroup[] {
  const map = new Map<string, CatalogEntry[]>();
  for (const e of entries) {
    const list = map.get(e.origin) ?? [];
    list.push(e);
    map.set(e.origin, list);
  }
  return [...map.entries()]
    .map(([origin, items]) => ({ origin, items, system: items.some((e) => e.system) }))
    .sort((a, b) => Number(b.system) - Number(a.system));
}
