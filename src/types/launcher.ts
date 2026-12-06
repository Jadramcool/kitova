import type { CatalogEntry } from "./toolbox";

export type LauncherAppSource = "user" | "common" | "apps-folder" | "manual";

/** Windows 应用列表中的一个可启动应用（`launcher_apps` 的返回元素）。 */
export interface LauncherApp {
  id: string;
  name: string;
  path: string;
  /** 开始菜单快捷方式、Windows Shell AppsFolder 或用户手动添加 */
  source: LauncherAppSource;
  keywords: string[];
  /** 宿主提供的 PNG 图标 URL；提取失败时为 null */
  icon: string | null;
  pinned: boolean;
  lastUsedAt: number | null;
  useCount: number;
}

/** 应用索引快照。 */
export interface LauncherAppsResponse {
  revision: number;
  apps: LauncherApp[];
  /** 应用与 Kitova 功能统一保存的固定项 ID */
  pinned?: string[];
  scannedAt: number;
  fromCache: boolean;
  warning: string | null;
}

/**
 * 插件 provider 为一次实时查询返回的一条结果。
 *
 * 结果不是 Windows 应用，也不是工具箱里的 Kitova 功能：不参与固定、最近使用
 * 或 quick input 匹配。`providerName` 用于区分同一插件内的多个 provider。
 */
export interface LauncherResult {
  key: string;
  pluginId: string;
  pluginName: string;
  providerName?: string | null;
  title: string;
  subtitle?: string | null;
}

/** 某个插件 provider 在本次实时查询中返回的错误。 */
export interface LauncherQueryError {
  pluginId: string;
  pluginName: string;
  providerName?: string | null;
  message: string;
}

/** `launcher_query` 的返回契约。 */
export interface LauncherQueryResponse {
  results: LauncherResult[];
  errors: LauncherQueryError[];
}

interface LauncherItemBase {
  key: string;
  name: string;
  description: string;
  icon: string;
  iconUrl: string | null;
  origin: string;
  badge: string;
  runnable: boolean;
  notice: string | null;
  pinned: boolean;
  recentAt: number;
  useCount: number;
}

export interface AppLauncherItem extends LauncherItemBase {
  kind: "app";
  app: LauncherApp;
}

export interface FeatureLauncherItem extends LauncherItemBase {
  kind: "feature";
  feature: CatalogEntry;
}

/** 应用与 Kitova 功能合并后的统一启动项。 */
export type LauncherItem = AppLauncherItem | FeatureLauncherItem;
