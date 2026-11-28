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
