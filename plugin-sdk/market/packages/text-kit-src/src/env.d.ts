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

type KitovaQuickInputType = "text" | "json" | "files" | "images";

interface KitovaQuickInputFile {
  name: string;
  mime: string;
  size: number;
  data: string;
}

interface KitovaQuickInputPayload {
  id: string;
  types: KitovaQuickInputType[];
  text: string | null;
  json: unknown;
  files: KitovaQuickInputFile[];
}

interface KitovaQuickInputApi {
  onAvailable(handler: (input: { id: string }) => void | Promise<void>): void;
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
  KitovaQuickInput?: KitovaQuickInputApi;
}
