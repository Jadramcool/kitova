/**
 * 宿主 → 前端事件声明。
 *
 * 与 `src-tauri/src/bus.rs` 一一对应，两侧必须同步修改。
 */

import type { HostPage } from "./navigation";

export type { TimerFinishedPayload } from "./timer";

/** 事件名常量 */
export const EVENTS = {
  /** 插件列表发生变化（目录增删改 / 授权变更） */
  PLUGINS_CHANGED: "plugins-changed",
  /** 任务（脚本 / 子进程）输出了一行 */
  TASK_OUTPUT: "task-output",
  /** 工具箱开关变化（某个功能被放进 / 移出工具箱） */
  TOOLBOX_CHANGED: "toolbox-changed",
  /** 宿主计时器到点 */
  TIMER_FINISHED: "timer://finished",
  /** 开机自启状态变化（托盘菜单或设置页修改） */
  AUTOSTART_CHANGED: "autostart-changed",
  /** 快捷面板请求主窗口切换到指定一级页面 */
  MAIN_PAGE_REQUESTED: "main-page-requested",
} as const;

/** `plugins-changed` 载荷 */
export interface PluginsChangedPayload {
  /** 当前已加载的插件数量 */
  count: number;
}

/** `toolbox-changed` 载荷 */
export interface ToolboxChangedPayload {
  /** 当前被移出工具箱的功能总数 */
  disabled: number;
}

/** `task-output` 载荷 */
export interface TaskOutputPayload {
  /** 任务名 */
  task: string;
  /** 输出流 */
  stream: "stdout" | "stderr";
  /** 一行输出（不含换行符） */
  line: string;
}

/** `autostart-changed` 载荷 */
export interface AutostartChangedPayload {
  enabled: boolean;
}

/** `main-page-requested` 载荷 */
export interface MainPageRequestedPayload {
  page: HostPage;
}
