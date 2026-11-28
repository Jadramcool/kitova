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
