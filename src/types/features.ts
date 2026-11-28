/**
 * 功能（Feature）模型 —— 与 `src-tauri/src/core/feature.rs` 一一对应。
 *
 * 三层粒度：
 * - `action`：一次性执行，无界面
 * - `widget`：常驻卡片（当前版本还没有看板承载它，执行只回一句提示）
 * - `module`：完整界面，点开是独立窗口
 */

export type FeatureKind = "action" | "widget" | "module";
import type { QuickInputType } from "./quickInput";

/** Widget 声明尺寸（清单兼容字段，当前版本不渲染） */
export interface FeatureSize {
  w: number;
  h: number;
}

/** 插件声明的一个功能 */
export interface Feature {
  /** 插件内唯一 ID */
  id: string;
  kind: FeatureKind;
  name: string;
  icon?: string | null;
  description: string;
  /** module 的界面入口（相对插件目录）；宿主按功能打开对应页面 */
  entry?: string | null;
  /** 该功能启动后的能力范围（插件声明权限的子集；由宿主运行时校验） */
  permissions: string[];
  /** 可从快捷面板接收的粘贴类型 */
  quickInput: QuickInputType[];
  size?: FeatureSize | null;
  /**
   * 由**宿主**实现的功能（系统插件的内置能力）：逻辑不在插件页面里，
   * 因此不需要 `entry`。只有系统插件可以声明它。
   */
  host: boolean;
}
