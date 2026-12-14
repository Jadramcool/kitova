import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import type { App } from "vue";

const apiMocks = vi.hoisted(() => ({
  getConfig: vi.fn(),
  setConfig: vi.fn(),
  listPlugins: vi.fn(),
  marketFetch: vi.fn(),
  marketInstall: vi.fn(),
  marketInstallStatus: vi.fn(),
  marketInstallCancel: vi.fn(),
}));

vi.mock("./api", () => ({ api: apiMocks }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import MarketView from "./MarketView.vue";

const mounted: App[] = [];

const localSource = {
  id: "source-local",
  name: "本地主市场",
  location: "D:/market/index.json",
  enabled: true,
};
const remoteSource = {
  id: "source-remote",
  name: "远程镜像",
  location: "https://example.com/index.json",
  enabled: true,
};
const baseConfig = {
  marketSource: "",
  marketSources: [],
  mainToggleHotkey: "ctrl+alt+shift+space",
  quickToggleHotkey: "alt+space",
  featureHotkeys: {},
  featureHotkeyDefaultsVersion: 1,
  clipboardBlacklist: [],
};

function installStatus(overrides: Record<string, unknown> = {}) {
  return {
    stage: "downloading",
    pluginId: "demo-plugin",
    pluginName: "示例插件",
    version: "2.0.0",
    downloadedBytes: 0,
    contentLength: null,
    error: null,
    ...overrides,
  };
}

function mountMarket() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({ render: () => h(MarketView) });
  app.mount(host);
  mounted.push(app);
  return host;
}

async function settle() {
  await new Promise((resolve) => window.setTimeout(resolve, 0));
  await nextTick();
}

afterEach(() => {
  for (const app of mounted) app.unmount();
  mounted.length = 0;
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

describe("MarketView", () => {
  it("进入页面时按已保存的多源列表自动刷新一次", async () => {
    const sources = [localSource];
    apiMocks.getConfig.mockResolvedValue({ ...baseConfig, marketSources: sources });
    apiMocks.setConfig.mockResolvedValue({ ...baseConfig, marketSources: sources });
    apiMocks.listPlugins.mockResolvedValue([]);
    apiMocks.marketFetch.mockResolvedValue({
      entries: [
        {
          id: "demo-plugin",
          name: "示例插件",
          version: "1.0.0",
          description: "测试市场自动刷新",
          author: "Kitova",
          download: "D:/market/packages/demo.zip",
          sha256: "0".repeat(64),
          sourceId: localSource.id,
          sourceName: localSource.name,
          sourceLocation: localSource.location,
        },
      ],
      sources: [
        {
          id: localSource.id,
          name: localSource.name,
          location: localSource.location,
          ok: true,
          entryCount: 1,
          duplicateCount: 0,
          error: null,
        },
      ],
    });

    const host = mountMarket();
    await settle();

    expect(apiMocks.getConfig).toHaveBeenCalledTimes(1);
    expect(apiMocks.setConfig).not.toHaveBeenCalled();
    expect(apiMocks.listPlugins).toHaveBeenCalledTimes(1);
    expect(apiMocks.marketFetch).toHaveBeenCalledTimes(1);
    expect(apiMocks.marketFetch).toHaveBeenCalledWith(sources);
    expect(host.textContent).toContain("示例插件");
    expect(host.textContent).toContain("本地主市场");
    expect(host.querySelector(".toast")).toBeNull();
  });

  it("一键更新只处理可更新插件并刷新安装状态", async () => {
    const installed = [
      {
        id: "demo-plugin",
        name: "示例插件",
        version: "1.0.0",
      },
    ];
    const updated = [
      {
        id: "demo-plugin",
        name: "示例插件",
        version: "2.0.0",
      },
    ];
    apiMocks.getConfig.mockResolvedValue(baseConfig);
    apiMocks.setConfig.mockResolvedValue(baseConfig);
    apiMocks.listPlugins.mockResolvedValueOnce(installed).mockResolvedValue(updated);
    apiMocks.marketFetch.mockResolvedValue({
      entries: [
        {
          id: "demo-plugin",
          name: "示例插件",
          version: "2.0.0",
          description: "可更新",
          author: "Kitova",
          download: "D:/market/packages/demo.zip",
          sha256: "1".repeat(64),
          sourceId: "builtin",
          sourceName: "内置市场",
          sourceLocation: "D:/market/index.json",
        },
        {
          id: "stable-plugin",
          name: "稳定插件",
          version: "1.0.0",
          description: "已是最新",
          author: "Kitova",
          download: "D:/market/packages/stable.zip",
          sha256: "2".repeat(64),
          sourceId: "builtin",
          sourceName: "内置市场",
          sourceLocation: "D:/market/index.json",
        },
      ],
      sources: [
        {
          id: "builtin",
          name: "内置市场",
          location: "D:/market/index.json",
          ok: true,
          entryCount: 2,
          duplicateCount: 0,
          error: null,
        },
      ],
    });
    apiMocks.marketInstall.mockResolvedValue(
      installStatus({ stage: "downloading", pluginId: "demo-plugin" }),
    );
    apiMocks.marketInstallStatus.mockResolvedValue(
      installStatus({ stage: "done", pluginId: "demo-plugin", pluginName: "示例插件" }),
    );

    const host = mountMarket();
    await settle();

    const updateAllButton = host.querySelector<HTMLButtonElement>(".update-all");
    expect(updateAllButton?.textContent).toContain("一键更新 (1)");
    updateAllButton?.click();
    await settle();

    expect(apiMocks.marketInstall).toHaveBeenCalledTimes(1);
    expect(apiMocks.marketInstall).toHaveBeenCalledWith(
      expect.objectContaining({ id: "demo-plugin", version: "2.0.0" }),
    );
    expect(host.textContent).toContain("已更新 1 个插件");
    expect(host.querySelector(".update-all")?.textContent).toContain("已是最新");
  });

  it("单个源失败时保留其它源条目，并可按来源筛选", async () => {
    const sources = [localSource, remoteSource];
    apiMocks.getConfig.mockResolvedValue({ ...baseConfig, marketSources: sources });
    apiMocks.setConfig.mockResolvedValue({ ...baseConfig, marketSources: sources });
    apiMocks.listPlugins.mockResolvedValue([]);
    apiMocks.marketFetch.mockResolvedValue({
      entries: [
        {
          id: "local-plugin",
          name: "本地插件",
          version: "1.0.0",
          description: "来自本地源",
          author: "Kitova",
          download: "D:/market/packages/local.zip",
          sha256: null,
          sourceId: localSource.id,
          sourceName: localSource.name,
          sourceLocation: localSource.location,
        },
      ],
      sources: [
        {
          id: localSource.id,
          name: localSource.name,
          location: localSource.location,
          ok: true,
          entryCount: 1,
          duplicateCount: 0,
          error: null,
        },
        {
          id: remoteSource.id,
          name: remoteSource.name,
          location: remoteSource.location,
          ok: false,
          entryCount: 0,
          duplicateCount: 0,
          error: "连接超时",
        },
      ],
    });

    const host = mountMarket();
    await settle();

    expect(host.textContent).toContain("1 个市场源加载失败");
    expect(host.textContent).toContain("远程镜像：连接超时");
    expect(host.textContent).toContain("本地插件");
    const sourceButtons = [...host.querySelectorAll<HTMLButtonElement>(".side-item")];
    const remoteButton = sourceButtons.find((button) => button.textContent?.includes("远程镜像"));
    expect(remoteButton).toBeDefined();
    remoteButton?.click();
    await settle();
    expect(host.textContent).toContain("当前筛选没有条目");
    expect(host.textContent).not.toContain("本地插件");
  });

  it("按 SemVer 判断可更新：0.10.0 大于 0.2.0", async () => {
    apiMocks.getConfig.mockResolvedValue(baseConfig);
    apiMocks.setConfig.mockResolvedValue(baseConfig);
    apiMocks.listPlugins.mockResolvedValue([
      { id: "demo-plugin", name: "示例插件", version: "0.2.0" },
    ]);
    apiMocks.marketFetch.mockResolvedValue({
      entries: [
        {
          id: "demo-plugin",
          name: "示例插件",
          version: "0.10.0",
          description: "",
          author: "Kitova",
          download: "D:/market/packages/demo.zip",
          sha256: null,
          sourceId: "builtin",
          sourceName: "内置市场",
          sourceLocation: "D:/market/index.json",
        },
      ],
      sources: [
        {
          id: "builtin",
          name: "内置市场",
          location: "D:/market/index.json",
          ok: true,
          entryCount: 1,
          duplicateCount: 0,
          error: null,
        },
      ],
    });

    const host = mountMarket();
    await settle();

    expect(host.querySelector(".update-all")?.textContent).toContain("一键更新 (1)");
  });

  it("本地版本较新时显示提示，不计入可更新", async () => {
    apiMocks.getConfig.mockResolvedValue(baseConfig);
    apiMocks.setConfig.mockResolvedValue(baseConfig);
    apiMocks.listPlugins.mockResolvedValue([
      { id: "demo-plugin", name: "示例插件", version: "2.0.0" },
    ]);
    apiMocks.marketFetch.mockResolvedValue({
      entries: [
        {
          id: "demo-plugin",
          name: "示例插件",
          version: "1.0.0",
          description: "",
          author: "Kitova",
          download: "D:/market/packages/demo.zip",
          sha256: null,
          sourceId: "builtin",
          sourceName: "内置市场",
          sourceLocation: "D:/market/index.json",
        },
      ],
      sources: [
        {
          id: "builtin",
          name: "内置市场",
          location: "D:/market/index.json",
          ok: true,
          entryCount: 1,
          duplicateCount: 0,
          error: null,
        },
      ],
    });

    const host = mountMarket();
    await settle();

    expect(host.textContent).toContain("本地较新");
    expect(host.querySelector(".update-all")?.textContent).toContain("已是最新");
    expect(apiMocks.marketInstall).not.toHaveBeenCalled();
  });

  it("源加载失败时展示缓存条目并标记缓存时间", async () => {
    apiMocks.getConfig.mockResolvedValue(baseConfig);
    apiMocks.setConfig.mockResolvedValue(baseConfig);
    apiMocks.listPlugins.mockResolvedValue([]);
    apiMocks.marketFetch.mockResolvedValue({
      entries: [
        {
          id: "cached-plugin",
          name: "缓存插件",
          version: "1.0.0",
          description: "",
          author: "Kitova",
          download: "D:/market/packages/cached.zip",
          sha256: null,
          sourceId: "builtin",
          sourceName: "内置市场",
          sourceLocation: "D:/market/index.json",
        },
      ],
      sources: [
        {
          id: "builtin",
          name: "内置市场",
          location: "D:/market/index.json",
          ok: true,
          entryCount: 1,
          duplicateCount: 0,
          stale: true,
          fetchedAt: 1_700_000_000_000,
          error: "读取市场清单失败: 连接超时",
        },
      ],
    });

    const host = mountMarket();
    await settle();

    expect(host.textContent).toContain("1 个市场源使用缓存");
    expect(host.textContent).toContain("缓存插件");
    expect(host.textContent).toContain("缓存于");
  });
});
