import type { PluginMeta } from "../types";

/**
 * 插件列表页的纯逻辑：草稿/授权判定、搜索分类、排序、计数。
 *
 * 这些规则原先都写在 `PluginsView.vue` 的 computed 与几个小函数里 ——
 * 是组件内部状态，测试够不着。而它们其实与组件无关：给一串 `PluginMeta`，算出结果。
 *
 * 「谁算可用」这件事在**几处**都要用（列表过滤、左栏计数、排序、授权按钮），
 * 口径收在这里才不会各处悄悄漂移。
 */

/** 权限名 → 中文标签（认不出的权限原样显示，见 `permLabel`） */
export const PERM_LABELS: Readonly<Record<string, string>> = {
  storage: "本地存储",
  "clipboard:read": "读取剪贴板",
  "clipboard:write": "写入剪贴板",
  clipboard: "剪贴板",
  "clipboard:watch": "剪贴板监控",
  "quick-input:read": "读取快捷面板输入",
  notification: "系统通知",
  hotkey: "全局热键",
  native: "原生进程",
  process: "运行脚本",
  window: "窗口控制",
  "launcher:provide": "提供快捷面板结果",
};

/** 权限名 → 中文标签；未知权限原样返回（不隐藏宿主新加的权限） */
export function permLabel(perm: string): string {
  return PERM_LABELS[perm] || perm;
}

/**
 * 草稿项 = 清单加载失败。宿主会为它生成一条带 `loadError` 的记录，
 * 这样「插件没出现」的原因能显示在界面上，而不是只打在宿主 stderr 里。
 *
 * 草稿项**不是插件**：不能授权、不能打开、不参与统计。
 */
export function isDraft(p: PluginMeta): boolean {
  return !!p.loadError;
}

/**
 * 插件是否可用（已授权）。
 *
 * 系统插件是宿主自带的（免授权、不可撤销），因此永远算「可用」；
 * 其余插件要求 `granted ⊇ permissions` —— 是**超集**而不是有交集：
 * 插件声明了 5 项权限，用户只授权 3 项，就不该让它跑起来。
 */
export function isAuthorized(p: PluginMeta): boolean {
  return p.system || p.permissions.every((x) => p.granted.includes(x));
}

/** 插件是否真正处于可用状态：既已授权，也没有被用户停用。 */
export function isPluginActive(p: PluginMeta): boolean {
  return !isDraft(p) && !p.disabled && isAuthorized(p);
}

/**
 * 功能是否放在工具箱里。
 *
 * 缺省全部启用，`disabledFeatures` 里记的才是被关掉的 ——
 * 与宿主 `toolbox.json` 的语义一致（opt-out，这样插件升级新增的功能会自动出现）。
 */
export function isFeatureOn(p: PluginMeta, featureId: string): boolean {
  return !p.disabledFeatures.includes(featureId);
}

/** 启用的功能数（「功能」浮层的汇总行） */
export function enabledFeatureCount(p: PluginMeta | undefined): number {
  if (!p) return 0;
  return p.features.filter((f) => isFeatureOn(p, f.id)).length;
}

/** 参与「授权 / 待授权」统计与操作的插件（草稿项不算） */
function validOnly(plugins: PluginMeta[]): PluginMeta[] {
  return plugins.filter((p) => !isDraft(p));
}

/**
 * 搜索 + 分类过滤。
 *
 * 搜索范围包括 `dir` —— 用户排查「为什么这个插件没加载」时常拿路径当线索。
 * 分类里的四个判定都**先排除草稿项**（草稿单独一类）：一个加载失败的插件
 * 谈不上「待授权」或「已授权」。
 */
export function filterPlugins(plugins: PluginMeta[], keyword: string, cat: string): PluginMeta[] {
  const q = keyword.trim().toLowerCase();
  let list = plugins;
  if (q) {
    list = list.filter((p) =>
      [p.name, p.id, p.description, p.dir].some((s) => (s || "").toLowerCase().includes(q)),
    );
  }

  switch (cat) {
    case "draft":
      return list.filter(isDraft);
    case "dev":
      return list.filter((p) => p.dev && !isDraft(p));
    case "pending":
      return list.filter((p) => !isDraft(p) && !isAuthorized(p));
    case "authorized":
      return list.filter((p) => !isDraft(p) && isAuthorized(p));
    default:
      return list;
  }
}

/**
 * 排序：**加载失败的排最前**（最需要处理），其次是待授权。
 *
 * 用两个稳定比较器串联而不是给每项算一个权重分 —— 前面的类别优先，
 * 同类内保持注册表给的原始顺序（`Array.sort` 是稳定的）。
 */
export function sortPlugins(list: PluginMeta[]): PluginMeta[] {
  return [...list].sort(
    (a, b) =>
      Number(isDraft(b)) - Number(isDraft(a)) || Number(isAuthorized(a)) - Number(isAuthorized(b)),
  );
}

/** 左栏分类角标的计数 */
export interface PluginCounts {
  all: number;
  pending: number;
  authorized: number;
  dev: number;
  draft: number;
}

/**
 * 各分类的数量。
 *
 * `pending` 用「可用总数 − 已授权」而不是单独数一遍 —— 保证两个角标
 * 加起来恰好等于可用总数，不会因为判定口径不同而出现"少一个"的错觉。
 */
export function countPlugins(plugins: PluginMeta[]): PluginCounts {
  const valid = validOnly(plugins);
  const authorized = valid.filter(isAuthorized).length;
  return {
    all: plugins.length,
    pending: valid.length - authorized,
    authorized,
    dev: valid.filter((p) => p.dev).length,
    draft: plugins.length - valid.length,
  };
}
