import { invoke } from "@tauri-apps/api/core";
import type {
  AutostartStatus,
  DevMetrics,
  HostConfig,
  HotkeyStatus,
  MarketEntry,
  MarketFetchResult,
  MarketInstallStatus,
  MarketSource,
  PluginMeta,
  PluginRuntimeStatus,
  WebViewCacheClearResult,
  WebViewCacheStats,
} from "../types";
import type { CatalogEntry, FeatureRef, HiddenWindow } from "../types/toolbox";
import type { ClipboardHistory } from "../types/clipboard";
import type { QuickInputDescriptor, QuickInputStageInput } from "../types/quickInput";
import type { QuickNoteSaveResult, QuickNoteStore } from "../types/quickNote";
import type { TimerSchedule } from "../types/timer";
import type {
  ScriptLanguage,
  ScriptRunResult,
  ScriptSession,
  RuntimeInfo,
} from "../types/scriptRunner";
import type { LauncherApp, LauncherAppsResponse, LauncherQueryResponse } from "../types/launcher";
import type {
  NetworkSpeedProvider,
  NetworkSpeedTestResult,
  SystemInfoSnapshot,
} from "../types/systemInfo";
import type { UpdateStatus } from "../types/updater";

/** 没有已知版本时总是返回完整列表；版本命中时返回 null。 */
function launcherApps(forceRefresh?: boolean): Promise<LauncherAppsResponse>;
function launcherApps(
  forceRefresh: boolean,
  knownRevision: number | null,
): Promise<LauncherAppsResponse | null>;
function launcherApps(forceRefresh = false, knownRevision: number | null = null) {
  return invoke<LauncherAppsResponse | null>("launcher_apps", { forceRefresh, knownRevision });
}

/**
 * Tauri 的 invoke 本身不接受 AbortSignal；这里只负责让调用方能在换 query 时
 * 立刻丢弃旧 Promise。底层命令仍会跑完，但旧结果不会再进入组合式状态。
 */
function invokeLauncherQuery(query: string, signal?: AbortSignal): Promise<LauncherQueryResponse> {
  const request = invoke<LauncherQueryResponse>("launcher_query", { query });
  if (!signal) return request;

  return new Promise<LauncherQueryResponse>((resolve, reject) => {
    const abort = () => {
      cleanup();
      reject(new DOMException("插件结果查询已取消", "AbortError"));
    };
    const cleanup = () => signal.removeEventListener("abort", abort);

    if (signal.aborted) {
      abort();
      return;
    }

    signal.addEventListener("abort", abort, { once: true });
    request.then(
      (value) => {
        cleanup();
        resolve(value);
      },
      (cause) => {
        cleanup();
        reject(cause);
      },
    );
  });
}

/**
 * 宿主命令的统一封装。
 *
 * 组件中不要直接写 `invoke("命令名")` 的裸字符串 ——
 * 命令改名时只需改这里，类型也会在编译期校验。
 */
export const api = {
  // ---------- 插件 ----------

  /** 列出已安装插件 */
  listPlugins: () => invoke<PluginMeta[]>("list_plugins"),
  pluginRuntimeStatus: () => invoke<PluginRuntimeStatus[]>("plugin_runtime_status"),

  /** 关闭插件当前所有窗口与原生进程；保留授权与启用状态，provider 下次查询时按需重建 */
  pluginRuntimeClose: (id: string) => invoke<number>("plugin_runtime_close", { id }),

  /** 打开插件窗口，返回宿主提示信息 */
  openPlugin: (id: string) => invoke<string>("open_plugin", { id }),

  /** 把主窗口当前解析后的主题同步给全部插件窗口 */
  setHostTheme: (dark: boolean) => invoke<void>("set_host_theme", { dark }),

  /** 把主窗口当前完整外观快照（深浅色、皮肤、背景参数与全量 --kt-* 令牌）同步给宿主与插件 */
  setHostAppearance: (appearance: {
    theme: "light" | "dark";
    skin: string;
    skinId?: string;
    tokens: Record<string, string>;
    backdrop: boolean;
    opacity: number;
  }) => invoke<void>("set_host_appearance", { appearance }),

  /** 打开插件目录（宿主侧限制仅主窗口可调用） */
  openPluginsDir: () => invoke<void>("open_plugins_dir"),

  /** 授权并启用插件，返回已授权的权限列表 */
  grantPlugin: (id: string) => invoke<string[]>("grant_plugin", { id }),

  /** 停用 / 启用整个插件；停用会关闭窗口并注销其热键，但保留授权 */
  setPluginEnabled: (id: string, enabled: boolean) =>
    invoke<void>("set_plugin_enabled", { id, enabled }),

  /** 撤销授权（同时关闭插件窗口并注销其热键） */
  revokePlugin: (id: string) => invoke<void>("revoke_plugin", { id }),

  /** 卸载已安装插件；可选择保留插件存储与工具箱配置。 */
  removePlugin: (id: string, keepData: boolean) =>
    invoke<string>("remove_plugin", { id, keepData }),

  /**
   * 把一个功能放进 / 移出工具箱，返回该插件新的「已移出」列表。
   * 缺省全部启用，所以关掉的功能才需要记录（落盘在 toolbox.json）。
   */
  setFeatureEnabled: (pluginId: string, featureId: string, enabled: boolean) =>
    invoke<string[]>("set_feature_enabled", { pluginId, featureId, enabled }),

  // ---------- 配置 / 热键 ----------

  /** 读取宿主配置 */
  getConfig: () => invoke<HostConfig>("get_config"),

  /**
   * 写入宿主配置 —— **部分更新**：只传需要改的字段，其余保持原值。
   * 后端按补丁合并并校验（空热键会被拒绝），返回合并后的完整配置。
   *
   * 注意：必须是真·部分更新。此前后端收整份 HostConfig 且缺省走 serde 默认值，
   * 于是「保存热键」会清空市场源、「记住市场源」会把热键重置成默认值。
   */
  setConfig: (config: Partial<HostConfig>) => invoke<HostConfig>("set_config", { config }),

  /** 重新注册全部热键，返回逐项注册状态 */
  reloadHotkeys: () => invoke<HotkeyStatus[]>("reload_hotkeys"),

  /** 查询当前用户的开机自启状态 */
  getAutostart: () => invoke<AutostartStatus>("get_autostart"),

  /** 开启 / 关闭开机自启，返回本次操作后的实际状态 */
  setAutostart: (enabled: boolean) => invoke<AutostartStatus>("set_autostart", { enabled }),

  /** 从快捷面板显示主窗口并切回工作台首页 */
  openMainPage: () => invoke<string>("open_main_page"),

  /** 统计主界面与各插件的 WebView2 配置占用 */
  getWebViewCacheStats: () => invoke<WebViewCacheStats>("webview_cache_stats"),

  /** 清理可再生缓存；target 为 all、main 或 plugin:<插件 ID> */
  clearWebViewCache: (target: string) =>
    invoke<WebViewCacheClearResult>("clear_webview_cache", { target }),

  /**
   * 设置 / 清除某个功能的全局快捷键，返回重新注册后的全部状态。
   * `hotkey` 传 null 或空串表示清除。冲突（含内置的两条热键与插件热键）会被拒绝，
   * 错误信息里直接写明被谁占用。
   */
  setFeatureHotkey: (source: FeatureRef, hotkey: string | null) =>
    invoke<HotkeyStatus[]>("set_feature_hotkey", { source, hotkey }),

  // ---------- 插件市场 ----------

  /** 拉取并聚合市场清单；`sources` 为 null 时使用配置中的源 */
  marketFetch: (sources: MarketSource[] | null) =>
    invoke<MarketFetchResult>("market_fetch", { sources }),

  /** 安装市场插件，返回结果信息 */
  marketInstall: (entry: MarketEntry) => invoke<MarketInstallStatus>("market_install", { entry }),
  marketInstallStatus: () => invoke<MarketInstallStatus>("market_install_status"),
  marketInstallCancel: () => invoke<MarketInstallStatus>("market_install_cancel"),

  // ---------- 开发环境 ----------

  /**
   * 当前项目进程树的资源占用（宿主 + WebView2 子进程）。
   * **只在开发构建里可用**：release 下命令返回「仅开发构建可用」。
   */
  devMetrics: () => invoke<DevMetrics>("dev_metrics"),

  // ---------- 工具箱 ----------

  /** 工具箱目录：全部**已声明**功能（含 action / widget / module，带 `enabled` 标记） */
  toolboxCatalog: () => invoke<CatalogEntry[]>("toolbox_catalog"),

  /**
   * 执行一个功能，返回给用户看的结果文案。
   * - action：一次性执行（内置 action 由宿主直接实现）
   * - module：打开独立窗口
   * - widget：常驻组件，当前版本还没有看板可以承载它（执行只返回提示）
   */
  runFeature: (source: FeatureRef, quickInputId: string | null = null) =>
    invoke<string>("run_feature", { source, quickInputId }),

  /** 宿主内存暂存用户主动粘贴的内容，返回可交给功能的一次性令牌。 */
  quickInputStage: (input: QuickInputStageInput) =>
    invoke<QuickInputDescriptor>("quick_input_stage", { input }),

  // ---------- 启动器 ----------

  /** Windows 应用索引；默认优先读取十分钟内缓存 */
  launcherApps,

  /** 通过 Windows Shell 打开一个已索引的应用 */
  launcherLaunchApp: (id: string) => invoke<string>("launcher_launch_app", { id }),

  /** 打开原生文件选择器，返回 .exe / .lnk 的完整路径 */
  launcherPickApp: () => invoke<string | null>("launcher_pick_app"),

  /** 手动添加 .exe / .lnk，返回带固定状态和图标的新条目 */
  launcherAddApp: (name: string, path: string) =>
    invoke<LauncherApp>("launcher_add_app", { name: name || null, path }),

  /** 从启动器移除手动添加项，不会卸载程序或删除原文件 */
  launcherRemoveManualApp: (id: string) => invoke<boolean>("launcher_remove_manual_app", { id }),

  /** 固定 / 取消固定一个应用或 Kitova 功能 */
  launcherSetPinned: (id: string, pinned: boolean) =>
    invoke<boolean>("launcher_set_pinned", { id, pinned }),

  /** 按原始输入实时查询所有插件 provider；空 query 由调用方负责跳过。 */
  launcherQuery: (query: string, signal?: AbortSignal) => invokeLauncherQuery(query, signal),

  /** 把结果 key 交回发布它的插件页面；成功只代表已投递。 */
  launcherActivateResult: (key: string) => invoke<void>("launcher_activate_result", { key }),

  /** 清空宿主侧当前查询结果。 */
  launcherClear: () => invoke<void>("launcher_clear"),

  /**
   * 当前还活着的「已隐藏窗口」。
   * 失效记录（窗口已关闭 / 句柄被系统回收）由宿主就地清掉，不会返回。
   */
  hiddenWindows: () => invoke<HiddenWindow[]>("hidden_windows"),

  /** 按句柄唤回指定窗口（列表里挑，比「唤回最近一个」能救回更早隐藏的） */
  restoreHiddenWindow: (hwnd: number) => invoke<string>("restore_hidden_window", { hwnd }),

  // ---------- 速记（独立窗口 #/quick-note） ----------

  /** 读取速记全集（文本 + 位图 data URL） */
  quickNoteLoad: () => invoke<QuickNoteStore>("quick_note_load"),

  /** 原子保存速记全集，返回保存时刻（Unix 毫秒） */
  quickNoteSave: (store: QuickNoteStore) =>
    invoke<QuickNoteSaveResult>("quick_note_save", { store }),

  /** 调用 Windows 本机语音识别一次；最长等待 15 秒 */
  quickNoteDictate: () => invoke<string>("quick_note_dictate"),

  // ---------- 计时器（独立窗口 #/timer） ----------

  /** 登记一个宿主侧倒计时；到点由后台线程发通知并广播事件 */
  timerSchedule: (
    kind: TimerSchedule["kind"],
    durationMs: number,
    totalDurationMs: number,
    title: string,
    body: string,
    notify: boolean,
    cycle: TimerSchedule["cycle"] = null,
  ) =>
    invoke<TimerSchedule>("timer_schedule", {
      kind,
      durationMs,
      totalDurationMs,
      title,
      body,
      notify,
      cycle,
    }),

  /** 取消当前宿主倒计时；返回此前是否有活动计划 */
  timerCancel: () => invoke<boolean>("timer_cancel"),

  /** 打开窗口 / 宿主重启后恢复当前计划 */
  timerGetSchedule: () => invoke<TimerSchedule | null>("timer_get_schedule"),

  // ---------- 脚本执行（独立窗口 #/script-runner） ----------

  /** 探测 Python / Node.js / PowerShell 是否在 PATH 中 */
  scriptRuntimeStatus: () => invoke<RuntimeInfo[]>("script_runtime_status"),

  /** 运行脚本；输出上限各 256 KiB，timeoutMs 会被宿主夹到 5 秒–5 分钟 */
  scriptRun: (language: ScriptLanguage, code: string, timeoutMs: number) =>
    invoke<ScriptRunResult>("script_run", { language, code, timeoutMs }),

  scriptSession: () => invoke<ScriptSession>("script_session"),

  /** 停止当前脚本及其派生进程；没有运行中的脚本时返回 false */
  scriptStop: () => invoke<boolean>("script_stop"),

  // ---------- 剪贴板历史（独立窗口 #/clipboard） ----------

  /** 读取历史快照；`revision` 每次变更 +1（`version` 只是落盘格式版本） */
  clipboardHistoryList: () => invoke<ClipboardHistory>("clipboard_history_list"),

  /**
   * 按需读取某一条的全文。
   * 列表只带 240 字预览：全文只在选中项上拉，避免把整份历史塞进 WebView。
   * 条目已被淘汰时宿主返回错误（前端原样提示并提供重试）。
   */
  clipboardHistoryText: (id: number) => invoke<string>("clipboard_history_text", { id }),

  /**
   * 把某一条写回系统剪贴板。
   * **宿主写成功后自己关窗**，前端不要再调 closeClipboardWindow。
   * `stripWhitespace = true` 时先删掉全文里的空格 / 换行 / 全角空格再写回。
   */
  clipboardHistoryCopy: (id: number, stripWhitespace = false) =>
    invoke<void>("clipboard_history_copy", { id, stripWhitespace }),

  /** 固定 / 取消固定；超过 100 条固定时宿主返回错误（前端原样提示） */
  clipboardHistorySetPinned: (id: number, pinned: boolean) =>
    invoke<void>("clipboard_history_set_pinned", { id, pinned }),

  /** 删除一条；已不存在时宿主静默成功（本地列表可能已过期） */
  clipboardHistoryRemove: (id: number) => invoke<void>("clipboard_history_remove", { id }),

  /** 清空历史，返回删除条数；`includePinned=false` 时保留固定项 */
  clipboardHistoryClear: (includePinned: boolean) =>
    invoke<number>("clipboard_history_clear", { includePinned }),

  /** 隐藏剪贴板历史窗口（关窗 = 隐藏，不退出宿主） */
  closeClipboardWindow: () => invoke<void>("close_clipboard_window"),

  // ---------- 应用更新 ----------

  /** 检查当前 Beta 更新通道。 */
  updaterCheck: () => invoke<UpdateStatus>("updater_check"),

  /** 下载已发现的更新包；完成后由 updater_status 返回 downloaded。 */
  updaterDownload: () => invoke<UpdateStatus>("updater_download"),

  /** 获取后台下载进度与当前更新状态。 */
  updaterStatus: () => invoke<UpdateStatus>("updater_status"),

  /** 中止正在下载的更新，并保留可重试的更新信息。 */
  updaterCancel: () => invoke<UpdateStatus>("updater_cancel"),

  /** 安装已下载更新；Windows 下成功后宿主会退出并由安装器重启。 */
  updaterInstall: () => invoke<UpdateStatus>("updater_install"),

  // ---------- 系统信息（独立窗口 #/system-info） ----------

  /** 本机 CPU / 内存 / 磁盘快照；窗口打开期间每 3 秒刷新 */
  systemInfoSnapshot: () => invoke<SystemInfoSnapshot>("system_info_snapshot"),

  /** 通过目标站点执行一次有界单连接下载测速 */
  networkSpeedTest: (provider: NetworkSpeedProvider, url: string | null = null) =>
    invoke<NetworkSpeedTestResult>("network_speed_test", { provider, url }),
} as const;
