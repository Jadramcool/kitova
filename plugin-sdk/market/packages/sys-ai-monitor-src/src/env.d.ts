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

interface KitovaChromeApi {
  setState(state: KitovaChromeState): void;
  onTab(handler: (id: string) => void): void;
  onBeforeClose(handler: () => boolean | Promise<boolean>): () => void;
  requestClose(): void;
}

interface TauriBridge {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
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
  __TAURI__?: TauriBridge;
  KitovaChrome?: KitovaChromeApi;
  KitovaTheme?: {
    get(): KitovaThemeSnapshot | null;
    onChange(handler: (snapshot: KitovaThemeSnapshot) => void): () => void;
    apply(target?: HTMLElement): void;
    clear(target?: HTMLElement): void;
  };
}
