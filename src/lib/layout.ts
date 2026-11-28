/** 主窗口在这个宽度及以下时，侧栏首次打开默认折叠。 */
export const SIDEBAR_AUTO_COLLAPSE_WIDTH = 1080;

/**
 * 计算启动时的侧栏状态。
 *
 * 小窗口优先折叠，避免 224px 导航挤压工具卡；大窗口再恢复用户上次手动
 * 选择的折叠状态。自动折叠本身不覆写 localStorage。
 */
export function initialSidebarCollapsed(savedState: string | null, viewportWidth: number): boolean {
  return viewportWidth <= SIDEBAR_AUTO_COLLAPSE_WIDTH || savedState === "1";
}
