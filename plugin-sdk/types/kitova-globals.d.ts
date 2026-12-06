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

interface KitovaActionApi {
  onRun(handler: (featureId: string) => void | Promise<void>): void;
}

interface KitovaFeatureApi {
  onOpen(handler: (featureId: string) => void | Promise<void>): void;
}

interface Window {
  KitovaAction?: KitovaActionApi;
  KitovaChrome?: KitovaChromeApi;
  KitovaContextMenu?: KitovaContextMenuApi;
  KitovaFeature?: KitovaFeatureApi;
  KitovaQuickInput?: KitovaQuickInputApi;
}
