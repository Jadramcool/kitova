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
  KitovaChrome?: {
    setState(state: KitovaChromeState): void;
    onTab(handler: (id: string) => void): void;
    requestClose(): void;
  };
}
