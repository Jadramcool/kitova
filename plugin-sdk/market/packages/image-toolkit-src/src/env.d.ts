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
  KitovaChrome?: {
    setState(state: KitovaChromeState): void;
    onTab(handler: (id: string) => void): void;
    requestClose(): void;
  };
  KitovaTheme?: {
    get(): KitovaThemeSnapshot | null;
    onChange(handler: (snapshot: KitovaThemeSnapshot) => void): () => void;
    apply(target?: HTMLElement): void;
    clear(target?: HTMLElement): void;
  };
  KitovaAction?: {
    onRun(handler: (featureId: string) => void | Promise<void>): void;
  };
  KitovaFeature?: {
    onOpen(handler: (featureId: string) => void | Promise<void>): void;
  };
  KitovaQuickInput?: {
    onAvailable(handler: (input: { id: string }) => void | Promise<void>): void;
  };
}
