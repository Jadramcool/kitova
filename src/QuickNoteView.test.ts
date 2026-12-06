import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import type { App } from "vue";

const apiMocks = vi.hoisted(() => ({
  quickNoteLoad: vi.fn(),
  quickNoteSave: vi.fn(),
}));

const windowMocks = vi.hoisted(() => ({
  onCloseRequested: vi.fn(),
  onFocusChanged: vi.fn(),
  onResized: vi.fn(),
  isMaximized: vi.fn(),
  close: vi.fn(),
  destroy: vi.fn(),
  minimize: vi.fn(),
  toggleMaximize: vi.fn(),
}));

vi.mock("./api", () => ({ api: apiMocks }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => windowMocks,
}));

import QuickNoteView from "./QuickNoteView.vue";

const mounted: App[] = [];

function mountQuickNote() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({ render: () => h(QuickNoteView) });
  app.mount(host);
  mounted.push(app);
  return host;
}

async function settle() {
  await new Promise((resolve) => window.setTimeout(resolve, 0));
  await nextTick();
}

beforeEach(() => {
  apiMocks.quickNoteLoad.mockReset();
  apiMocks.quickNoteSave.mockReset();
  apiMocks.quickNoteSave.mockResolvedValue(Date.now());
  for (const mock of Object.values(windowMocks)) mock.mockReset();
  windowMocks.onCloseRequested.mockResolvedValue(() => {});
  windowMocks.onFocusChanged.mockResolvedValue(() => {});
  windowMocks.onResized.mockResolvedValue(() => {});
  windowMocks.isMaximized.mockResolvedValue(false);
  windowMocks.close.mockResolvedValue(undefined);
  windowMocks.destroy.mockResolvedValue(undefined);
  windowMocks.minimize.mockResolvedValue(undefined);
  windowMocks.toggleMaximize.mockResolvedValue(undefined);
});

afterEach(() => {
  for (const app of mounted) app.unmount();
  mounted.length = 0;
  document.body.innerHTML = "";
});

describe("QuickNoteView", () => {
  it("加载失败时不会创建空白速记并覆盖磁盘数据", async () => {
    apiMocks.quickNoteLoad.mockRejectedValueOnce(new Error("读取失败"));
    apiMocks.quickNoteLoad.mockResolvedValueOnce({ version: 3, selectedId: null, notes: [] });

    const host = mountQuickNote();
    await settle();
    await settle();

    expect(apiMocks.quickNoteLoad).toHaveBeenCalledOnce();
    expect(apiMocks.quickNoteSave).not.toHaveBeenCalled();
    expect(host.textContent).toContain("速记加载失败");
    expect(host.textContent).toContain("读取失败");

    const retry = Array.from(host.querySelectorAll("button")).find((button) =>
      button.textContent?.includes("重试加载"),
    );
    expect(retry).toBeDefined();
    retry?.click();
    await settle();
    await settle();

    expect(apiMocks.quickNoteLoad).toHaveBeenCalledTimes(2);
    expect(apiMocks.quickNoteSave).toHaveBeenCalledOnce();
    expect(apiMocks.quickNoteSave.mock.calls[0]?.[0]).toMatchObject({
      version: 3,
      notes: [{ title: "", text: "", images: [] }],
    });
  });
});
