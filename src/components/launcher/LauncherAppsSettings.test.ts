import { createApp, nextTick, type App } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LauncherApp, LauncherAppsResponse } from "../../types/launcher";
import LauncherAppsSettings from "./LauncherAppsSettings.vue";

const apiMocks = vi.hoisted(() => ({
  launcherApps: vi.fn(),
  launcherPickApp: vi.fn(),
  launcherAddApp: vi.fn(),
  launcherRemoveManualApp: vi.fn(),
}));

type TestDragPayload =
  | { type: "enter"; paths: string[]; position: { x: number; y: number } }
  | { type: "over"; position: { x: number; y: number } }
  | { type: "drop"; paths: string[]; position: { x: number; y: number } }
  | { type: "leave" };

type TestDragHandler = (event: { payload: TestDragPayload }) => void;

const dragDropMocks = vi.hoisted(() => ({
  handler: null as TestDragHandler | null,
  unlisten: vi.fn(),
  onDragDropEvent: vi.fn(),
}));

vi.mock("../../api", () => ({ api: apiMocks }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ onDragDropEvent: dragDropMocks.onDragDropEvent }),
}));

let app: App | null = null;

function manualApp(overrides: Partial<LauncherApp> = {}): LauncherApp {
  return {
    id: "app:trae",
    name: "Trae CN",
    path: String.raw`C:\Users\jdm\AppData\Local\Programs\Trae CN\Trae CN.exe`,
    source: "manual",
    keywords: ["手动添加"],
    icon: null,
    pinned: false,
    lastUsedAt: null,
    useCount: 0,
    ...overrides,
  };
}

function response(apps: LauncherApp[]): LauncherAppsResponse {
  return {
    revision: 1,
    apps,
    pinned: [],
    scannedAt: 1,
    fromCache: false,
    warning: null,
  };
}

function mountSettings() {
  const root = document.createElement("div");
  document.body.append(root);
  app = createApp(LauncherAppsSettings, {
    onNotify: vi.fn(),
  });
  app.mount(root);
  return root;
}

async function waitFor(selector: string) {
  await vi.waitFor(() => {
    expect(document.querySelector(selector)).not.toBeNull();
  });
}

function dispatchDragDrop(payload: TestDragPayload) {
  dragDropMocks.handler?.({ payload });
}

beforeEach(() => {
  vi.clearAllMocks();
  apiMocks.launcherApps.mockResolvedValue(response([]));
  apiMocks.launcherPickApp.mockResolvedValue(null);
  apiMocks.launcherRemoveManualApp.mockResolvedValue(true);
  dragDropMocks.handler = null;
  dragDropMocks.onDragDropEvent.mockImplementation(async (handler: unknown) => {
    dragDropMocks.handler = handler as TestDragHandler;
    return dragDropMocks.unlisten;
  });
});

afterEach(() => {
  app?.unmount();
  app = null;
  document.body.innerHTML = "";
});

describe("LauncherAppsSettings", () => {
  it("shows only manually added apps and index metrics", async () => {
    apiMocks.launcherApps.mockResolvedValue(
      response([
        manualApp(),
        manualApp({ id: "app:chatgpt", name: "ChatGPT", source: "apps-folder" }),
        manualApp({ id: "app:code", name: "Code", source: "user" }),
      ]),
    );
    mountSettings();

    await waitFor(".manual-row");

    expect(document.querySelectorAll(".manual-row")).toHaveLength(1);
    expect(document.querySelector(".manual-row strong")?.textContent).toBe("Trae CN");
    expect(document.querySelector(".launcher-metrics")?.textContent).toContain("3");
    expect(document.querySelector(".launcher-metrics")?.textContent).toContain("1");
    expect(apiMocks.launcherApps).toHaveBeenCalledWith(false);
  });

  it("adds an application from the settings dialog", async () => {
    const added = manualApp();
    apiMocks.launcherAddApp.mockResolvedValue(added);
    mountSettings();
    await waitFor(".manual-empty");

    document.querySelector<HTMLButtonElement>(".launcher-actions .btn:not(.ghost)")?.click();
    await nextTick();
    const path = document.querySelector<HTMLInputElement>(".add-app-path");
    const name = document.querySelector<HTMLInputElement>(".add-app-name");
    expect(path).not.toBeNull();
    expect(name).not.toBeNull();
    if (!path || !name) return;
    name.value = "Trae CN";
    name.dispatchEvent(new Event("input", { bubbles: true }));
    path.value = added.path;
    path.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();

    document.querySelector<HTMLButtonElement>(".add-app-submit")?.click();

    await vi.waitFor(() => {
      expect(apiMocks.launcherAddApp).toHaveBeenCalledWith("Trae CN", added.path);
      expect(document.querySelector(".manual-row")).not.toBeNull();
    });
  });

  it("removes a manual application", async () => {
    const target = manualApp();
    apiMocks.launcherApps.mockResolvedValue(response([target]));
    mountSettings();
    await waitFor(".manual-row");

    document.querySelector<HTMLButtonElement>(".remove-button")?.click();

    await vi.waitFor(() => {
      expect(apiMocks.launcherRemoveManualApp).toHaveBeenCalledWith(target.id);
      expect(document.querySelector(".manual-row")).toBeNull();
      expect(document.querySelector(".manual-empty")).not.toBeNull();
    });
  });

  it("adds an application dropped into the manual app area", async () => {
    const added = manualApp();
    apiMocks.launcherAddApp.mockResolvedValue(added);
    mountSettings();
    await waitFor(".manual-empty");
    const position = { x: 0, y: 0 };

    dispatchDragDrop({ type: "enter", paths: [added.path], position });
    await nextTick();
    expect(document.querySelector(".manual-section")?.classList.contains("drag-over")).toBe(true);

    dispatchDragDrop({ type: "drop", paths: [added.path], position });

    await vi.waitFor(() => {
      expect(apiMocks.launcherAddApp).toHaveBeenCalledWith("Trae CN", added.path);
      expect(document.querySelector(".manual-row")).not.toBeNull();
    });
  });

  it("rejects dropped files that are not executables or shortcuts", async () => {
    mountSettings();
    await waitFor(".manual-empty");

    dispatchDragDrop({
      type: "drop",
      paths: [String.raw`C:\Users\jdm\Desktop\notes.txt`],
      position: { x: 0, y: 0 },
    });
    await nextTick();

    expect(apiMocks.launcherAddApp).not.toHaveBeenCalled();
  });
});
