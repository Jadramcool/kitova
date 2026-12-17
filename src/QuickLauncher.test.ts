import { createApp, nextTick, type App } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import QuickLauncher from "./QuickLauncher.vue";
import type { LauncherAppsResponse, LauncherQueryResponse, LauncherResult } from "./types/launcher";

const host = vi.hoisted(() => ({
  listeners: new Map<string, () => void>(),
  listen: vi.fn(),
  hide: vi.fn(),
  onFocusChanged: vi.fn(),
  focusHandler: null as ((event: { payload: boolean }) => void) | null,
}));

vi.mock("@tauri-apps/api/event", () => ({ listen: host.listen }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    hide: host.hide,
    onFocusChanged: host.onFocusChanged,
  }),
}));
vi.mock("./api", () => ({
  api: {
    launcherApps: vi.fn(),
    toolboxCatalog: vi.fn(),
    launcherQuery: vi.fn(),
    launcherClear: vi.fn(),
    launcherActivateResult: vi.fn(),
    launcherLaunchApp: vi.fn(),
    openMainPage: vi.fn(),
  },
}));

const snapshot: LauncherAppsResponse = {
  revision: 1,
  apps: [
    {
      id: "app:calculator",
      name: "计算器",
      path: "calc.exe",
      source: "user",
      keywords: [],
      icon: null,
      pinned: false,
      lastUsedAt: null,
      useCount: 0,
    },
  ],
  pinned: [],
  scannedAt: 1,
  fromCache: true,
  warning: null,
};

const result: LauncherResult = {
  key: "weather:beijing",
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  title: "北京天气",
  subtitle: "晴，18°C",
};

const providerError = {
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  message: "provider 超时",
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

async function flushMicrotasks() {
  for (let index = 0; index < 4; index += 1) await Promise.resolve();
  await nextTick();
}

async function advanceDebounce() {
  await vi.advanceTimersByTimeAsync(150);
  await flushMicrotasks();
}

async function typeQuery(root: HTMLElement, value: string) {
  const input = root.querySelector<HTMLInputElement>(".search-input");
  expect(input).not.toBeNull();
  if (!input) return;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

function pasteText(root: HTMLElement, text: string) {
  const event = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
  Object.defineProperty(event, "clipboardData", {
    value: {
      items: [],
      files: [],
      getData: (format: string) => (format === "text/plain" ? text : ""),
    },
  });
  root.querySelector(".launcher-panel")?.dispatchEvent(event);
  return event;
}

let app: App | null = null;

beforeEach(() => {
  vi.useFakeTimers();
  host.listeners.clear();
  host.focusHandler = null;
  vi.resetAllMocks();
  host.listen.mockImplementation(async (event: string, handler: () => void) => {
    host.listeners.set(event, handler);
    return () => {};
  });
  host.hide.mockResolvedValue(undefined);
  host.onFocusChanged.mockImplementation(async (handler: (event: { payload: boolean }) => void) => {
    host.focusHandler = handler;
    return () => {};
  });
  vi.mocked(api.launcherApps).mockResolvedValue(snapshot);
  vi.mocked(api.toolboxCatalog).mockResolvedValue([]);
  vi.mocked(api.launcherQuery).mockResolvedValue({ results: [], errors: [] });
  vi.mocked(api.launcherClear).mockResolvedValue(undefined);
  vi.mocked(api.launcherActivateResult).mockResolvedValue(undefined);
  vi.mocked(api.launcherLaunchApp).mockResolvedValue("已打开计算器");
  vi.mocked(api.openMainPage).mockResolvedValue("已打开主页面");
});

afterEach(() => {
  app?.unmount();
  app = null;
  document.body.innerHTML = "";
  vi.useRealTimers();
});

async function mountLauncher() {
  const root = document.createElement("div");
  document.body.append(root);
  app = createApp(QuickLauncher);
  app.mount(root);
  await flushMicrotasks();
  return root;
}

describe("QuickLauncher 实时插件查询", () => {
  it("输入 query 后 debounce 150ms 查询，并展示 provider 来源", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [result], errors: [] });
    const root = await mountLauncher();

    await typeQuery(root, " 微信 ");
    expect(api.launcherQuery).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(149);
    expect(api.launcherQuery).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    await flushMicrotasks();

    expect(api.launcherQuery).toHaveBeenCalledWith(" 微信 ", expect.any(AbortSignal));
    expect(root.textContent).toContain("北京天气");
    expect(root.textContent).toContain("天气 provider");
    expect(root.textContent).toContain("插件结果");
  });

  it("空 query 不请求 provider，并清空结果", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [result], errors: [] });
    const root = await mountLauncher();
    await typeQuery(root, "微信");
    await advanceDebounce();
    expect(root.textContent).toContain("北京天气");

    await typeQuery(root, "");

    expect(api.launcherQuery).toHaveBeenCalledTimes(1);
    expect(root.textContent).not.toContain("北京天气");
    expect(api.launcherClear).toHaveBeenCalled();
  });

  it("新 query 会中止旧请求，旧响应不能覆盖新结果", async () => {
    const firstRequest = deferred<LauncherQueryResponse>();
    const secondRequest = deferred<LauncherQueryResponse>();
    let firstSignal: AbortSignal | undefined;
    vi.mocked(api.launcherQuery).mockImplementation((query, signal) => {
      if (query === "first") {
        firstSignal = signal;
        return firstRequest.promise;
      }
      return secondRequest.promise;
    });
    const root = await mountLauncher();

    await typeQuery(root, "first");
    await advanceDebounce();
    await typeQuery(root, "second");
    expect(firstSignal?.aborted).toBe(true);
    await advanceDebounce();

    secondRequest.resolve({ results: [result], errors: [] });
    await flushMicrotasks();
    firstRequest.resolve({ results: [], errors: [] });
    await flushMicrotasks();

    expect(root.textContent).toContain("北京天气");
    expect(api.launcherQuery).toHaveBeenCalledTimes(2);
  });

  it("provider 错误显示但不阻断应用搜索", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [], errors: [providerError] });
    const root = await mountLauncher();
    await typeQuery(root, "计算器");
    await advanceDebounce();

    expect(root.querySelector(".result-errors")?.textContent).toContain("天气 provider · 天气插件");
    expect(root.querySelector(".result-errors")?.textContent).toContain("provider 超时");
    expect(root.querySelector(".launcher-card")?.textContent).toContain("计算器");

    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;
    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    await flushMicrotasks();

    expect(api.launcherLaunchApp).toHaveBeenCalledWith("app:calculator");
  });

  it("点击结果只把 key 交回插件，成功后关闭面板", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [result], errors: [] });
    const root = await mountLauncher();
    await typeQuery(root, "天气");
    await advanceDebounce();

    root.querySelector<HTMLButtonElement>(".launcher-result-row")?.click();
    await flushMicrotasks();

    expect(api.launcherActivateResult).toHaveBeenCalledWith("weather:beijing");
    expect(host.hide).toHaveBeenCalled();
    expect(root.querySelector(".launcher-toast")).toBeNull();
  });

  it("quick input 粘贴模式隔离插件结果", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [result], errors: [] });
    const root = await mountLauncher();
    await typeQuery(root, "天气");
    await advanceDebounce();
    expect(root.querySelector(".launcher-result-row")).not.toBeNull();

    pasteText(root, "hello");
    await nextTick();

    expect(root.querySelector(".launcher-result-row")).toBeNull();
    expect(root.querySelector(".launcher-results-section")).toBeNull();
    expect(api.launcherQuery).toHaveBeenCalledTimes(1);
  });

  it("关闭 / 隐藏时 clear 当前结果", async () => {
    const root = await mountLauncher();
    await typeQuery(root, "天气");

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await flushMicrotasks();

    expect(api.launcherClear).toHaveBeenCalled();
    expect(host.hide).toHaveBeenCalled();
  });

  it("IME 组字期间按 Escape 不会隐藏快捷面板", async () => {
    await mountLauncher();
    window.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", isComposing: true, bubbles: true }),
    );
    await flushMicrotasks();

    expect(host.hide).not.toHaveBeenCalled();
  });
});
