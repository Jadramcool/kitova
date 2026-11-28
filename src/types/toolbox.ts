/**
 * 工具箱的数据形状 —— 与 Rust 侧一一对应，改字段时两边一起改。
 *
 * - `FeatureRef` ↔ `src-tauri/src/toolbox/mod.rs` 的同名结构
 * - `CatalogEntry` ↔ `src-tauri/src/toolbox/catalog.rs` 的同名结构
 *
 * 两边都走 serde camelCase，所以 TS 里直接用小驼峰。
 */

import type { QuickInputType } from "./quickInput";

/** 一个功能在宿主里的稳定身份（列表 UI 的 key 也由它拼出来） */
export interface FeatureRef {
  pluginId: string;
  featureId: string;
}

/** 工具箱里的一项（目录命令 `toolbox_catalog` 的返回元素） */
export interface CatalogEntry {
  /** 稳定标识：`plugin:<插件ID>:<功能ID>` */
  key: string;
  source: FeatureRef;
  name: string;
  /** 图标字体码位；宿主保证非 null（缺省给工具箱图标） */
  icon: string | null;
  description: string;
  /** `action` | `widget` | `module`（宿主给的自由字符串） */
  kind: string;
  /** 来源名 —— 系统插件显示为「系统工具」 */
  origin: string;
  /** 是否由系统插件提供（宿主自带、免授权） */
  system: boolean;
  /** 用户是否把它留在工具箱里 */
  enabled: boolean;
  /** 提供它的插件是否已授权并启用（系统插件恒为 true） */
  authorized: boolean;
  /** widget / module 的界面入口，action 恒为 null */
  entry: string | null;
  /** 这个功能本身申请的能力（如 `clipboard:read`），与插件级权限分开 */
  permissions: string[];
  /** 可从快捷面板接收的粘贴类型；空数组表示不参与内容匹配 */
  quickInput: QuickInputType[];
  /** 是否由宿主实现（系统插件的 host 动作）；false = 插件页面自己实现 */
  host: boolean;
  /** 提供它的插件版本，卡片上标在来源后面 */
  pluginVersion: string;
  /**
   * 卡片上是否显示「执行 / 打开」按钮。
   *
   * action / module 恒为 true；widget 只有宿主已经实现的组件（目前是剪贴板历史）
   * 才为 true —— 其余组件还没有看板可放，宿主会如实拒绝，不给按钮更诚实。
   */
  runnable: boolean;
}

/**
 * 一条「被隐藏窗口」的记录（命令 `hidden_windows` 的返回元素）。
 *
 * - 落盘在 hidden-windows.json：`SW_HIDE` 会把窗口从任务栏和 Alt-Tab 一起收走，
 *   记录只放内存的话，重启宿主就等于把用户的窗口永久弄丢；
 * - 除了句柄还带 pid / tid：Windows 会回收复用 `HWND`，只凭句柄唤回可能
 *   把无关窗口显示出来。
 */
export interface HiddenWindow {
  /** 原生窗口句柄（Windows 上是 isize，JS 里用 number 足够） */
  hwnd: number;
  pid: number;
  tid: number;
  /** 隐藏时的标题；窗口可能本来就没有标题 */
  title: string;
  /** 隐藏时刻（Unix 毫秒），用于排序 */
  at: number;
}
