/// <reference types="vite/client" />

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

interface KitovaWindowApi {
  close(): Promise<void>;
  requestClose(): Promise<void>;
  destroy(): Promise<void>;
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  setAlwaysOnTop(enabled: boolean): Promise<void>;
  toggleAlwaysOnTop(): Promise<void>;
  isMaximized(): Promise<boolean>;
  isAlwaysOnTop(): Promise<boolean>;
}

interface KitovaLauncherItem {
  id: string;
  title: string;
  subtitle?: string;
}

interface KitovaLauncherSearchOptions {
  signal: AbortSignal;
}

interface KitovaLauncherProvider {
  name: string;
  search(
    query: string,
    options: KitovaLauncherSearchOptions,
  ): KitovaLauncherItem[] | Promise<KitovaLauncherItem[]>;
}

interface KitovaLauncherApi {
  registerProvider(provider: KitovaLauncherProvider): Promise<() => Promise<void>>;
  onActivate(handler: (id: string) => void): () => void;
}

interface KitovaThemeSnapshot {
  theme: "light" | "dark";
  policy: "mode-only" | "follow-host" | "custom";
  skin?: "default" | "acrylic" | "liquid-glass" | "custom";
  skinId?: string;
  tokens?: Record<string, string>;
  backdrop?: boolean;
  opacity?: number;
}

interface Window {
  __TAURI__?: {
    core: {
      invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
    };
  };
  KitovaWindow?: KitovaWindowApi;
  KitovaChrome?: {
    setState(state: KitovaChromeState): void;
    onTab(handler: (id: string) => void): void;
    onBeforeClose(handler: () => boolean | Promise<boolean>): () => void;
  };
  KitovaTheme?: {
    get(): KitovaThemeSnapshot | null;
    onChange(handler: (snapshot: KitovaThemeSnapshot) => void): () => void;
    apply(target?: HTMLElement): void;
    clear(target?: HTMLElement): void;
  };
  KitovaAction?: {
    onRun(handler: () => void): void;
  };
  KitovaFeature?: {
    onOpen(handler: () => void): void;
  };
  KitovaLauncher?: KitovaLauncherApi;
}