import { createApp } from "vue";
import { initDisplayScale } from "@host/lib/displayScale";
import "@host/styles/tokens.css";
import "@host/styles/base.css";
import LocalSearchView from "../src/LocalSearchView.vue";
import type { EverythingHealth, FilePreview, SearchResponse } from "../src/types";

const params = new URLSearchParams(location.search);
const mode = params.get("mode") ?? "results";
const theme = params.get("theme") === "dark" ? "dark" : "light";
const health: EverythingHealth = {
  state: "ready",
  installed: true,
  clientPath: "C:\\Program Files\\Everything\\Everything.exe",
  sdkLoaded: true,
  sdkApiVersion: 2,
  clientVersion: "1.5.0.1418",
  dbLoaded: true,
  ipcReady: true,
  isAdmin: false,
  errorCode: 0,
  message: "Everything 索引已就绪",
};

const samples: SearchResponse = {
  total: 284,
  truncated: true,
  elapsedMs: 18,
  items: [
    {
      id: "mock-1",
      name: "Kitova-local-search-plan.md",
      path: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\docs\\Kitova-local-search-plan.md",
      parentPath: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\docs",
      kind: "file",
      extension: "md",
      size: 18642,
      modifiedAt: Date.now() - 36 * 60 * 1000,
      available: true,
    },
    {
      id: "mock-2",
      name: "local-search-sidecar.exe",
      path: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src\\native\\local-search-sidecar.exe",
      parentPath: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src\\native",
      kind: "file",
      extension: "exe",
      size: 442880,
      modifiedAt: Date.now() - 2 * 60 * 60 * 1000,
      available: true,
    },
    {
      id: "mock-3",
      name: "local-search-0.1.0.zip",
      path: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-0.1.0.zip",
      parentPath: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages",
      kind: "file",
      extension: "zip",
      size: 300191,
      modifiedAt: Date.now() - 24 * 60 * 60 * 1000,
      available: true,
    },
    {
      id: "mock-4",
      name: "local-search",
      path: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src",
      parentPath: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages",
      kind: "folder",
      extension: "",
      size: 0,
      modifiedAt: Date.now() - 3 * 24 * 60 * 60 * 1000,
      available: true,
    },
    {
      id: "mock-5",
      name: "LocalSearchView.vue",
      path: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src\\src\\LocalSearchView.vue",
      parentPath: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src\\src",
      kind: "file",
      extension: "vue",
      size: 7740,
      modifiedAt: Date.now() - 5 * 60 * 1000,
      available: true,
    },
    {
      id: "mock-6",
      name: "Everything-License.txt",
      path: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src\\native\\Everything-License.txt",
      parentPath: "D:\\00Development\\01MyProject\\02projects\\tools\\Kitova\\plugin-sdk\\market\\packages\\local-search-src\\native",
      kind: "file",
      extension: "txt",
      size: 2609,
      modifiedAt: Date.now() - 7 * 24 * 60 * 60 * 1000,
      available: true,
    },
  ],
};

const preview: FilePreview = {
  kind: "text",
  mime: "text/markdown",
  text: "# Local Search\n\nEverything SDK adapter for Kitova.\n\n- compact command bar\n- category rail\n- result list\n- optional preview\n\nThe preview pane now follows the selected result and only reads the visible file.\n",
  dataUrl: null,
  size: 286,
  truncated: false,
  message: null,
};

async function invokeMock<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (command === "storage_load") return {} as T;
  if (command === "storage_save" || command === "clipboard_write") return undefined as T;
  if (command === "native_call") {
    const method = args?.method;
    if (method === "health") return health as T;
    if (method === "search") return samples as T;
    if (method === "preview_entry") return preview as T;
    if (method === "open_entry" || method === "reveal_entry" || method === "launch_client" || method === "open_client") {
      return undefined as T;
    }
  }
  throw new Error(`unexpected command ${command}`);
}

window.__TAURI__ = { core: { invoke: invokeMock } };
window.KitovaChrome = {
  setState: () => undefined,
  onTab: () => undefined,
  onBeforeClose: () => () => undefined,
  requestClose: () => undefined,
};
window.KitovaWindow = {
  close: async () => undefined,
  requestClose: async () => undefined,
  destroy: async () => undefined,
  minimize: async () => undefined,
  toggleMaximize: async () => undefined,
  setAlwaysOnTop: async () => undefined,
  toggleAlwaysOnTop: async () => undefined,
  isMaximized: async () => false,
  isAlwaysOnTop: async () => false,
};
window.KitovaAction = { onRun: () => undefined };
window.KitovaFeature = { onOpen: () => undefined };
document.documentElement.dataset.theme = theme;
document.documentElement.style.colorScheme = theme;

initDisplayScale();
createApp(LocalSearchView).mount("#app");

if (mode === "status") {
  window.setTimeout(() => document.querySelector<HTMLButtonElement>(".bar-button")?.click(), 500);
} else if (mode !== "empty") {
  window.setTimeout(() => {
    const input = document.querySelector<HTMLInputElement>(".search-line input");
    if (!input) return;
    input.value = "local-search";
    input.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "local-search" }));
  }, 450);
}