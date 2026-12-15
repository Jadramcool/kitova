import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import type { App } from "vue";

const apiMocks = vi.hoisted(() => ({ pluginRuntimeStatus: vi.fn(), pluginRuntimeClose: vi.fn() }));
vi.mock("./api", () => ({ api: apiMocks }));

import RuntimeMonitorView from "./RuntimeMonitorView.vue";
import type { PluginRuntimeStatus } from "./types";

const mounted: App[] = [];

function status(overrides: Partial<PluginRuntimeStatus>): PluginRuntimeStatus {
  return {
    id: "demo",
    name: "示例",
    visible: false,
    background: false,
    running: false,
    windows: [],
    sidecarPid: null,
    memoryBytes: 0,
    cpuPercent: 0,
    processCount: 0,
    ...overrides,
  };
}

const snapshot: PluginRuntimeStatus[] = [
  status({
    id: "visible",
    name: "可见插件",
    visible: true,
    running: true,
    memoryBytes: 100 * 1024 ** 2,
    cpuPercent: 1.5,
    processCount: 3,
    windows: [{ label: "plugin-visible", kind: "visible", visible: true }],
  }),
  status({
    id: "background",
    name: "后台插件",
    background: true,
    running: true,
    memoryBytes: 200 * 1024 ** 2,
    cpuPercent: 2.5,
    processCount: 4,
    sidecarPid: 4321,
    windows: [{ label: "plugin-background:dynamic", kind: "dynamic", visible: false }],
  }),
  status({ id: "idle", name: "空闲插件" }),
];

function mount() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({ render: () => h(RuntimeMonitorView) });
  app.mount(host);
  mounted.push(app);
  return host;
}

async function settle() {
  await new Promise((resolve) => window.setTimeout(resolve, 0));
  await nextTick();
}

function findFilter(host: HTMLElement, label: string): HTMLButtonElement {
  const button = Array.from(host.querySelectorAll<HTMLButtonElement>(".monitor-filter")).find(
    (item) => item.textContent?.includes(label),
  );
  if (!button) throw new Error(`missing filter: ${label}`);
  return button;
}

beforeEach(() => {
  vi.mocked(apiMocks.pluginRuntimeStatus).mockResolvedValue(snapshot);
  vi.mocked(apiMocks.pluginRuntimeClose).mockResolvedValue(1);
});

afterEach(() => {
  for (const app of mounted) app.unmount();
  mounted.length = 0;
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

describe("RuntimeMonitorView", () => {
  it("展示资源汇总与插件状态，并支持按状态筛选", async () => {
    const host = mount();
    await settle();
    await nextTick();

    const text = host.textContent || "";
    expect(text).toContain("300 MB");
    expect(text).toContain("4.0%");
    expect(text).toContain("7 个进程");
    expect(text).toContain("动态后台页");
    expect(text).toContain("PID 4321");
    expect(host.querySelectorAll(".monitor-row")).toHaveLength(3);

    findFilter(host, "后台运行").click();
    await nextTick();
    const backgroundRows = host.querySelectorAll(".monitor-row");
    expect(backgroundRows).toHaveLength(1);
    expect(backgroundRows[0].textContent).toContain("后台插件");

    findFilter(host, "未运行").click();
    await nextTick();
    const idleRows = host.querySelectorAll(".monitor-row");
    expect(idleRows).toHaveLength(1);
    expect(idleRows[0].textContent).toContain("空闲插件");
  });

  it("可以快捷关闭运行中的插件并刷新资源", async () => {
    const host = mount();
    await settle();
    await nextTick();

    const closeButtons = host.querySelectorAll<HTMLButtonElement>(".monitor-close");
    expect(closeButtons).toHaveLength(2);
    closeButtons[0].click();
    await settle();
    await nextTick();

    expect(apiMocks.pluginRuntimeClose).toHaveBeenCalledWith("background");
    expect(apiMocks.pluginRuntimeStatus).toHaveBeenCalledTimes(2);
    expect(host.querySelector(".toast")?.textContent).toContain("已关闭");
  });

  it("采样失败时显示错误并保留可重试入口", async () => {
    vi.mocked(apiMocks.pluginRuntimeStatus).mockRejectedValueOnce(new Error("采样失败"));
    const host = mount();
    await settle();
    await nextTick();

    const alert = host.querySelector(".monitor-error");
    expect(alert?.textContent).toContain("采样失败");
    expect(alert?.querySelector("button")).not.toBeNull();
  });
});
