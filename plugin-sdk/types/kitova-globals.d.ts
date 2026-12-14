interface KitovaChromeTab {
  id: string;
  label: string;
}

interface KitovaChromeState {
  title?: string;
  badge?: string;
  tabs?: KitovaChromeTab[];
  activeTab?: string;
  footerItems?: { keys?: string[]; label: string }[];
  footerStatus?: string;
  footerTone?: "ok" | "err" | "muted";
}

interface KitovaChromeApi {
  setState(state: KitovaChromeState): void;
  onTab(handler: (id: string) => void): void;
  /**
   * 注册关闭前检查。返回 `false` 会阻止窗口关闭；抛错时宿主会记录错误并继续关闭。
   */
  onBeforeClose(handler: () => boolean | Promise<boolean>): () => void;
  requestClose(): void;
}

interface KitovaWindowApi {
  /** 统一关闭：Host Chrome 走宿主握手，Custom Chrome 直接销毁顶层窗口。 */
  close(): Promise<void>;
  /** close() 的兼容别名。 */
  requestClose(): Promise<void>;
  /** close() 的兼容别名。 */
  destroy(): Promise<void>;
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  setAlwaysOnTop(enabled: boolean): Promise<void>;
  toggleAlwaysOnTop(): Promise<void>;
  isMaximized(): Promise<boolean>;
  isAlwaysOnTop(): Promise<boolean>;
}

interface KitovaContextMenuItem {
  label: string;
  icon?: string;
  shortcut?: string;
  disabled?: boolean;
  danger?: boolean;
  checked?: boolean;
  action?: () => void | Promise<void>;
  run?: () => void | Promise<void>;
  onSelect?: () => void | Promise<void>;
}

interface KitovaContextMenuSeparator {
  separator: true;
}

interface KitovaContextMenuContext {
  x: number;
  y: number;
  target: HTMLElement | null;
  editable: boolean;
  selectionText: string;
  range: Range | null;
  inputStart: number | null;
  inputEnd: number | null;
}

type KitovaContextMenuEntry =
  | KitovaContextMenuItem
  | KitovaContextMenuSeparator
  | "-";

type KitovaQuickInputType = "text" | "json" | "files" | "images";

interface KitovaQuickInputFile {
  name: string;
  mime: string;
  size: number;
  /** 标准 Base64 文件内容。 */
  data: string;
}

interface KitovaQuickInputPayload {
  id: string;
  types: KitovaQuickInputType[];
  text: string | null;
  json: unknown;
  files: KitovaQuickInputFile[];
}

interface KitovaContextMenuApi {
  use(
    provider: (
      context: KitovaContextMenuContext,
    ) =>
      | KitovaContextMenuEntry[]
      | null
      | undefined
      | Promise<KitovaContextMenuEntry[] | null | undefined>,
  ): () => void;
  show(
    items: KitovaContextMenuEntry[],
    options?: {
      x?: number;
      y?: number;
    },
  ): void;
  close(restoreFocus?: boolean): void;
}

interface KitovaQuickInputApi {
  /** 注册快捷面板输入处理；注册前到达的输入会补发。 */
  onAvailable(handler: (input: { id: string }) => void | Promise<void>): void;
}

interface KitovaActionResult {
  /** 缺省按 true 处理；显式 false 会让宿主把本次动作视为失败。 */
  ok?: boolean;
  message?: string | null;
}

interface KitovaActionContext {
  /** 无头动作的请求 ID；可见窗口动作里为空字符串。 */
  requestId: string;
  /** 由动态入口触发时的动态条目 ID；普通静态动作里为空字符串。 */
  entryId: string;
  /** 手动回传结果；返回 Promise 时桥脚本也会自动回传。 */
  respond(result?: KitovaActionResult | string): void;
}

interface KitovaActionApi {
  onRun(
    handler: (
      featureId: string,
      context: KitovaActionContext,
    ) => void | KitovaActionResult | string | Promise<void | KitovaActionResult | string>,
  ): void;
  /** 原始 kitova:action 事件处理函数可手动回传无头动作结果。 */
  respond(requestId: string, result?: KitovaActionResult | string): void;
}

interface KitovaFeatureApi {
  onOpen(handler: (featureId: string) => void | Promise<void>): void;
}

interface KitovaLauncherItem {
  /** 插件内部结果 ID；不会暴露给快捷面板，激活时回传给当前页面。 */
  id: string;
  title: string;
  subtitle?: string | null;
}

interface KitovaLauncherSearchOptions {
  /** 宿主取消本次查询时触发；provider 必须在返回前检查。 */
  signal: AbortSignal;
}

interface KitovaLauncherProvider {
  /** 显示在快捷面板中的 provider 名称。 */
  name: string;
  /** 宿主查询入口；空 query 必须返回空数组。 */
  search(
    query: string,
    options: KitovaLauncherSearchOptions,
  ): KitovaLauncherItem[] | Promise<KitovaLauncherItem[]>;
}

/** 快捷面板可见的一条 provider 结果；key 由宿主生成，插件不应缓存。 */
interface KitovaLauncherResultView {
  key: string;
  pluginId: string;
  pluginName: string;
  providerName: string;
  title: string;
  subtitle?: string | null;
}

interface KitovaLauncherProviderError {
  pluginId: string;
  pluginName: string;
  providerName: string;
  message: string;
}

interface KitovaLauncherQueryResponse {
  results: KitovaLauncherResultView[];
  errors: KitovaLauncherProviderError[];
}

interface KitovaLauncherApi {
  /** 注册当前插件窗口/Feature 生命周期内的实时结果 provider。 */
  registerProvider(provider: KitovaLauncherProvider): Promise<() => Promise<void>>;
  /** 注册结果激活回调；返回取消订阅函数。 */
  onActivate(handler: (id: string) => void): () => void;
}

interface KitovaDynamicFeature {
  id: string;
  name: string;
  description?: string;
  icon?: string | null;
  /** 指向本插件静态 features 中可执行的功能。 */
  featureId: string;
}

interface KitovaDynamicFeaturesApi {
  /** 用本次列表整体替换本插件的动态入口；传空数组即清空。 */
  register(entries: KitovaDynamicFeature[]): Promise<number>;
  /** 清空本插件已注册的动态入口。 */
  clear(): Promise<number>;
}

interface Window {
  KitovaAction?: KitovaActionApi;
  KitovaDynamicFeatures?: KitovaDynamicFeaturesApi;
  KitovaChrome?: KitovaChromeApi;
  KitovaWindow?: KitovaWindowApi;
  KitovaContextMenu?: KitovaContextMenuApi;
  KitovaFeature?: KitovaFeatureApi;
  KitovaQuickInput?: KitovaQuickInputApi;
  KitovaLauncher?: KitovaLauncherApi;
}
