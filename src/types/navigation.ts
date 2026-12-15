/** 主窗口的一级页面；跨窗口导航事件复用这一契约。 */
export type HostPage = "workbench" | "plugins" | "toolbox" | "market" | "monitor" | "settings";

/** 工具箱 → 插件页的定向管理目标。 */
export interface PluginPageTarget {
  /** 稳定的插件 ID，不使用可能重名的展示名称。 */
  pluginId: string;
  /** 从某个功能进入时，定位并展开该功能所属的管理项。 */
  featureId?: string;
}

/** 带上请求序号，让同一目标可以被重复定位。 */
export interface PluginPageFocus extends PluginPageTarget {
  requestId: number;
}
