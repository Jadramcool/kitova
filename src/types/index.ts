import type { Feature } from "./features";

/**
 * 前后端共享数据类型。
 *
 * 这些接口一一对应 Rust 侧的 serde 结构体，修改任一字段时两侧必须同步：
 * - `PluginMeta`   ↔ `src-tauri/src/core/plugin.rs::PluginMeta`
 * - `MarketEntry`  ↔ `src-tauri/src/market.rs::MarketEntry`
 * - `HotkeyStatus` ↔ `src-tauri/src/service/hotkey.rs::HotkeyStatus`
 * - `HostConfig`   ↔ `src-tauri/src/store/config.rs::HostConfig`
 * - `CatalogEntry` ↔ `src-tauri/src/toolbox/catalog.rs::CatalogEntry`（见 ./toolbox）
 * - 事件名与载荷  ↔ `src-tauri/src/bus.rs`（见 ./events）
 */

/** 插件元信息 */
export interface PluginMeta {
  id: string;
  name: string;
  version: string;
  description: string;
  /** 插件面向的宿主插件 API 版本 */
  apiVersion: number;
  /** 最低宿主版本；null/缺省表示没有额外下限 */
  minHostVersion: string | null;
  entry: string;
  hotkey: string | null;
  /** 插件目录绝对路径 */
  dir: string;
  /** 清单声明的权限 */
  permissions: string[];
  /** 已授权的权限（来自 plugin-auth.json） */
  granted: string[];
  /** 插件暴露的功能（Action / Widget / Module） */
  features: Feature[];
  /**
   * 被用户移出工具箱的功能 ID（`toolbox.json`；缺省 = 全部启用）。
   * 声明 `features` 只说明插件**能**提供什么，放进工具箱由用户在插件页决定。
   */
  disabledFeatures: string[];
  /** 来自开发目录（环境变量 KITOVA_PLUGIN_DIR）而非已安装目录 */
  dev: boolean;
  /**
   * 系统级插件（宿主自带的「系统工具」）：免授权、不可撤销、不可卸载。
   * 它的功能声明 `host: true`，由宿主执行，详见 `src-tauri/src/system_plugin.rs`。
   */
  system: boolean;
  /** 用户是否停用了整个插件；停用会保留授权与功能开关 */
  disabled: boolean;
  /**
   * 清单加载失败的原因。非空即表示这是一条「草稿项」——
   * 只用于在界面上说明为什么插件没出现，不可授权 / 打开。
   */
  loadError?: string | null;
}

/** 开发环境资源采样里的单个进程（↔ `src-tauri/src/dev_metrics.rs::ProcUsage`） */
export interface ProcUsage {
  pid: number;
  name: string;
  /** 工作集（常驻内存）字节 */
  rss: number;
  /** 自上次采样以来的 CPU 占用（单核 = 100%） */
  cpu: number;
}

/** 一次资源采样（↔ `dev_metrics.rs::DevMetrics`）；只在开发构建里可用 */
export interface DevMetrics {
  procs: ProcUsage[];
  /** 合计常驻内存字节 */
  rss: number;
  /** 合计 CPU（单核 = 100%） */
  cpu: number;
  threads: number;
  handles: number;
  uptimeSecs: number;
  sampledAtMs: number;
}

/** 插件市场源；顺序即同名插件条目的优先级。 */
export interface MarketSource {
  id: string;
  name: string;
  /** 本地 index.json 路径或 https URL */
  location: string;
  enabled: boolean;
}

/** 每个市场源的拉取结果。 */
export interface MarketSourceStatus {
  id: string;
  name: string;
  location: string;
  ok: boolean;
  entryCount: number;
  duplicateCount: number;
  /** 本次展示的是最近一次成功清单的缓存 */
  stale: boolean;
  /** 缓存写入时间（Unix 毫秒） */
  fetchedAt: number | null;
  error: string | null;
}

/** 插件市场条目 */
export interface MarketEntry {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  /** 已由宿主解析成绝对本地路径或绝对 URL */
  download: string;
  /** 可选；提供时安装前强制校验 */
  sha256?: string | null;
  /** 条目来自哪个市场源 */
  sourceId: string;
  sourceName: string;
  sourceLocation: string;
}

/** 多源市场聚合结果。 */
export interface MarketFetchResult {
  entries: MarketEntry[];
  sources: MarketSourceStatus[];
}

/** 市场安装任务阶段（↔ `src-tauri/src/market.rs::MarketInstallStage`）。 */
export type MarketInstallStage =
  "idle" | "downloading" | "verifying" | "installing" | "done" | "error" | "cancelled";

/** 市场安装任务状态（↔ `src-tauri/src/market.rs::MarketInstallStatus`）。 */
export interface MarketInstallStatus {
  stage: MarketInstallStage;
  pluginId: string;
  pluginName: string;
  version: string;
  downloadedBytes: number;
  contentLength: number | null;
  error: string | null;
}

/** 插件运行时窗口（↔ `src-tauri/src/runtime_stats.rs::RuntimeWindow`）。 */
export interface PluginRuntimeWindow {
  label: string;
  kind: "visible" | "provider" | "dynamic" | "action" | "background";
  visible: boolean;
}

/** 插件运行状态与资源占用（↔ `runtime_stats.rs::PluginRuntimeStatus`）。 */
export interface PluginRuntimeStatus {
  id: string;
  name: string;
  visible: boolean;
  background: boolean;
  running: boolean;
  windows: PluginRuntimeWindow[];
  sidecarPid: number | null;
  memoryBytes: number;
  cpuPercent: number;
  processCount: number;
}

/** 全局热键注册状态 */
export interface HotkeyStatus {
  /** 动作名，如「主窗口显隐」 */
  name: string;
  /** 热键字符串，如 `ctrl+alt+shift+space` */
  hotkey: string;
  ok: boolean;
  /** 注册失败原因（成功时为空串） */
  reason: string;
}

/** 开机自启状态（↔ `src-tauri/src/tray.rs::AutostartStatus`） */
export interface AutostartStatus {
  enabled: boolean;
}

/** WebView2 配置类型：主界面或插件窗口。 */
export type WebViewCacheKind = "main" | "plugin";

/** 单个 WebView2 配置的占用（↔ `webview_cache.rs::WebViewCacheProfile`）。 */
export interface WebViewCacheProfile {
  /** 稳定标识：`main` 或 `plugin:<插件 ID>`。 */
  key: string;
  kind: WebViewCacheKind;
  name: string;
  pluginId: string | null;
  /** 整个 WebView2 profile 的文件占用。 */
  totalBytes: number;
  /** 其中可再生缓存占用；不包含 localStorage / IndexedDB。 */
  cacheBytes: number;
  inUse: boolean;
  installed: boolean;
}

/** 全部 WebView2 配置的占用汇总（↔ `webview_cache.rs::WebViewCacheStats`）。 */
export interface WebViewCacheStats {
  totalBytes: number;
  cacheBytes: number;
  profiles: WebViewCacheProfile[];
  pendingCleanup: boolean;
  scannedAtMs: number;
}

/** 缓存清理结果（↔ `webview_cache.rs::WebViewCacheClearResult`）。 */
export interface WebViewCacheClearResult {
  freedBytes: number;
  failedFiles: number;
  failedProfiles: string[];
  pending: boolean;
  warning: string | null;
  stats: WebViewCacheStats;
}

/** 宿主配置 */
export interface HostConfig {
  /** 旧版单市场源；仅用于迁移兼容 */
  marketSource: string;
  /** 有序市场源列表 */
  marketSources: MarketSource[];
  /** 主窗口显隐热键 */
  mainToggleHotkey: string;
  /** 输入面板热键 */
  quickToggleHotkey: string;
  /**
   * 每个功能的快捷键：键是 `FeatureRef` 的稳定标识（`plugin:<插件>:<功能>`），
   * 值是小写热键串。只记用户真的设过的条目 —— 功能被删掉后会留孤儿键，
   * 宿主注册时忽略。
   */
  featureHotkeys: Record<string, string>;
  /** 默认功能热键迁移版本（宿主内部使用，前端只原样透传配置） */
  featureHotkeyDefaultsVersion: number;
  /**
   * 剪贴板历史的来源进程黑名单：命中这些进程的复制不入库。
   *
   * 存进程名（`keepass.exe` / `keepass` 都行，大小写不敏感），空数组 = 不过滤。
   * 与 Rust 侧 `HostConfig::clipboard_blacklist` 一一对应。
   */
  clipboardBlacklist: string[];
}
