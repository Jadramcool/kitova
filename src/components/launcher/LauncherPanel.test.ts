import { createApp, nextTick, type App } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import type { LauncherItem, LauncherQueryError, LauncherResult } from "../../types/launcher";
import LauncherPanel from "./LauncherPanel.vue";

let app: App | null = null;

afterEach(() => {
  app?.unmount();
  app = null;
  document.body.innerHTML = "";
});

function mountPanel(onClose: () => void = () => {}, extra: Record<string, unknown> = {}) {
  const root = document.createElement("div");
  document.body.append(root);
  app = createApp(LauncherPanel, { items: [], onClose, ...extra });
  app.mount(root);
  return root;
}

const result: LauncherResult = {
  key: "weather:beijing",
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  title: "北京天气",
  subtitle: "晴，18°C",
};

const secondResult: LauncherResult = {
  key: "notes:recent",
  pluginId: "notes",
  pluginName: "笔记插件",
  title: "最近笔记",
};

const providerError: LauncherQueryError = {
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  message: "provider 超时",
};

const appItem: LauncherItem = {
  kind: "app",
  key: "app:calculator",
  name: "计算器",
  description: "",
  icon: "\ue7c4",
  iconUrl: null,
  origin: "当前用户开始菜单",
  badge: "应用",
  runnable: true,
  notice: null,
  pinned: false,
  recentAt: 0,
  useCount: 0,
  app: {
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
};

function pressEscape(target: HTMLElement, isComposing = false) {
  const event = new KeyboardEvent("keydown", {
    key: "Escape",
    bubbles: true,
    cancelable: true,
    isComposing,
  });
  target.dispatchEvent(event);
  return event;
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

async function typeQuery(root: HTMLElement, value: string) {
  const input = root.querySelector<HTMLInputElement>(".search-input");
  expect(input).not.toBeNull();
  if (!input) return;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

describe("LauncherPanel 实时插件结果", () => {
  it("把原始输入原样交给 queryChange", async () => {
    const queries: string[] = [];
    const root = mountPanel(undefined, {
      onQueryChange: (value: string) => queries.push(value),
    });

    await typeQuery(root, " 微信 ");

    expect(queries[queries.length - 1]).toBe(" 微信 ");
  });

  it("顶部操作使用扁平内联 SVG 图标", () => {
    const root = mountPanel();
    const icons = root.querySelectorAll(".launcher-search .launcher-icon");

    expect(icons).toHaveLength(3);
    expect([...icons].every((icon) => icon.tagName.toLowerCase() === "svg")).toBe(true);
  });

  it("渲染 provider 来源、副标题并支持点击激活", async () => {
    const activated: LauncherResult[] = [];
    const root = mountPanel(undefined, {
      results: [result],
      onActivateResult: (value: LauncherResult) => activated.push(value),
    });
    await typeQuery(root, "天气");

    const section = root.querySelector(".launcher-results-section");
    expect(section?.textContent).toContain("天气 provider");
    expect(section?.querySelector(".section-head")?.textContent).toContain("插件结果");
    expect(section?.querySelector(".section-head")?.textContent).not.toContain("实时结果");
    expect(section?.querySelector(".result-kind")).toBeNull();
    expect(root.querySelector(".result-title")?.textContent).toBe("北京天气");
    expect(root.querySelector(".result-subtitle")?.textContent).toBe("晴，18°C");

    root.querySelector<HTMLButtonElement>(".launcher-result-row")?.click();
    expect(activated).toEqual([result]);
  });

  it("最多展示 5 条插件结果，并固定排在最下方", async () => {
    const manyResults: LauncherResult[] = Array.from({ length: 6 }, (_, index) => ({
      ...result,
      key: `weather:${index}`,
      title: `天气 ${index + 1}`,
    }));
    const root = mountPanel(undefined, { items: [appItem], results: manyResults });
    await typeQuery(root, "计算器");

    const rows = root.querySelectorAll(".launcher-result-row");
    expect(rows).toHaveLength(5);
    expect(root.textContent).toContain("天气 5");
    expect(root.textContent).not.toContain("天气 6");

    const blocks = Array.from(
      root.querySelectorAll(".launcher-section, .launcher-results-section"),
    );
    expect(blocks[blocks.length - 1]?.classList.contains("launcher-results-section")).toBe(true);
  });

  it("应用/工具结果优先选择，方向键下移后才进入插件结果", async () => {
    const activated: LauncherResult[] = [];
    const root = mountPanel(undefined, {
      items: [appItem],
      results: [result],
      onActivateResult: (value: LauncherResult) => activated.push(value),
    });
    await typeQuery(root, "计算器");

    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;
    const row = root.querySelector<HTMLButtonElement>(".launcher-result-row");
    expect(row?.classList.contains("selected")).toBe(false);

    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }),
    );
    await nextTick();
    expect(row?.classList.contains("selected")).toBe(true);

    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    expect(activated).toEqual([result]);
  });

  it("查询中禁用旧结果，并展示 provider 与传输错误", async () => {
    const activated: LauncherResult[] = [];
    const root = mountPanel(undefined, {
      results: [result],
      resultLoading: true,
      resultStale: true,
      resultErrors: [providerError],
      resultError: "宿主暂不可用",
      onActivateResult: (value: LauncherResult) => activated.push(value),
    });
    await typeQuery(root, "天气");

    const row = root.querySelector<HTMLButtonElement>(".launcher-result-row");
    expect(row?.disabled).toBe(true);
    expect(root.querySelector(".result-errors")?.textContent).toContain("天气 provider · 天气插件");
    expect(root.querySelector(".result-errors")?.textContent).toContain("provider 超时");
    expect(root.querySelector(".result-errors")?.textContent).toContain("宿主暂不可用");
    row?.click();
    expect(activated).toEqual([]);
  });

  it("quick input 粘贴模式隔离插件结果和错误", async () => {
    const root = mountPanel(undefined, {
      results: [result],
      resultErrors: [providerError],
      resultError: "宿主暂不可用",
    });
    await typeQuery(root, "天气");

    pasteText(root, "hello");
    await nextTick();

    expect(root.querySelector(".launcher-result-row")).toBeNull();
    expect(root.querySelector(".launcher-results-section")).toBeNull();
    expect(root.querySelector(".result-errors")).toBeNull();
  });

  it("没有工具支持粘贴内容时只显示用户可执行的说明", async () => {
    const root = mountPanel();
    pasteText(root, "hello");
    await nextTick();

    const empty = root.querySelector(".launcher-empty");
    expect(empty?.textContent).toContain("没有工具支持这次粘贴的内容");
    expect(empty?.textContent).toContain("换个内容，或清除粘贴内容后重试");
    expect(empty?.textContent).not.toContain("quickInput");
  });

  it("普通浏览路径不显示重复的扫描、排序和数量标签", () => {
    const root = mountPanel(undefined, { items: [appItem] });

    expect(root.textContent).not.toContain("本机");
    expect(root.textContent).not.toContain("最近优先");
    expect(root.textContent).not.toContain("个固定");
  });

  it("Enter 激活当前结果，Ctrl+P 不会固定插件结果", async () => {
    const activated: LauncherResult[] = [];
    const pinned: LauncherItem[] = [];
    const root = mountPanel(undefined, {
      results: [result],
      onActivateResult: (value: LauncherResult) => activated.push(value),
      onPin: (value: LauncherItem) => pinned.push(value),
    });
    await typeQuery(root, "天气");

    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "p", ctrlKey: true, bubbles: true, cancelable: true }),
    );
    expect(pinned).toEqual([]);

    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    expect(activated).toEqual([result]);
  });

  it("结果存在时仍默认激活应用 / 工具搜索结果", async () => {
    const activatedItems: LauncherItem[] = [];
    const root = mountPanel(undefined, {
      items: [appItem],
      results: [result],
      onActivate: (item: LauncherItem) => activatedItems.push(item),
    });
    await typeQuery(root, "计算器");

    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    expect(activatedItems).toEqual([appItem]);
  });

  it("Escape 先清空 query，再关闭面板", async () => {
    let closeCount = 0;
    const queries: string[] = [];
    const root = mountPanel(
      () => {
        closeCount += 1;
      },
      { onQueryChange: (value: string) => queries.push(value) },
    );
    await typeQuery(root, "json");

    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    const first = pressEscape(input);
    await nextTick();
    expect(first.defaultPrevented).toBe(true);
    expect(queries[queries.length - 1]).toBe("");
    expect(closeCount).toBe(0);

    pressEscape(input);
    expect(closeCount).toBe(1);
  });

  it("查询完成且没有插件结果时不渲染实时结果区", async () => {
    const root = mountPanel(undefined, { results: [] });
    await typeQuery(root, "没有命中");

    expect(root.querySelector(".launcher-results-section")).toBeNull();
    expect(root.textContent).not.toContain("插件结果");
  });

  it("没有 query 时不渲染实时结果区", async () => {
    const root = mountPanel(undefined, { results: [result, secondResult] });
    await nextTick();

    expect(root.querySelector(".launcher-results-section")).toBeNull();
  });

  it("底栏不显示右侧条目数量统计", () => {
    const root = mountPanel(undefined, { items: [appItem] });
    const footer = root.querySelector(".kbd-bar");

    expect(footer).not.toBeNull();
    expect(footer?.textContent).not.toMatch(/\d+ 个(?:应用|工具|插件结果|固定)/);
  });

  it("does not handle Escape while an IME composition is active", () => {
    let closeCount = 0;
    const root = mountPanel(() => {
      closeCount += 1;
    });
    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    const event = pressEscape(input, true);

    expect(event.defaultPrevented).toBe(false);
    expect(closeCount).toBe(0);
  });

  it("异步插件结果到达时不重置用户已移动的选中项", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const { createApp, h, ref } = await import("vue");
    const resultsRef = ref<LauncherResult[]>([]);
    const activated: LauncherResult[] = [];
    const app = createApp({
      render: () =>
        h(LauncherPanel, {
          items: [appItem],
          results: resultsRef.value,
          onActivateResult: (value: LauncherResult) => activated.push(value),
        }),
    });
    app.mount(host);
    try {
      await typeQuery(host, "天气");
      const input = host.querySelector<HTMLInputElement>(".search-input")!;
      resultsRef.value = [result, secondResult];
      await nextTick();

      input.dispatchEvent(
        new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }),
      );
      await nextTick();
      // 模拟更晚到的第三条结果，不应把下标拉回 0
      resultsRef.value = [
        result,
        secondResult,
        { ...secondResult, key: "weather:shenzhen", title: "深圳天气" },
      ];
      await nextTick();

      input.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
      );
      expect(activated).toEqual([secondResult]);
    } finally {
      app.unmount();
    }
  });

  it("应用与固定图标加载失败时回退字形，并在 iconEpoch 递增后自动重试", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const { createApp, h, ref } = await import("vue");
    const epochRef = ref(0);
    const iconUrl = "http://launcher-icon.localhost/deadbeef";
    const normalApp: LauncherItem = {
      ...appItem,
      iconUrl,
      app: { ...appItem.app, icon: iconUrl },
    };
    const pinnedApp: LauncherItem = {
      ...appItem,
      key: "app:pinned",
      name: "记事本",
      pinned: true,
      iconUrl,
      app: { ...appItem.app, id: "app:pinned", name: "记事本", pinned: true, icon: iconUrl },
    };
    const app = createApp({
      render: () =>
        h(LauncherPanel, {
          items: [normalApp, pinnedApp],
          iconEpoch: epochRef.value,
        }),
    });
    app.mount(host);
    try {
      const cardImg = host.querySelector<HTMLImageElement>(".launcher-card img");
      const pinnedImg = host.querySelector<HTMLImageElement>(".launcher-pinned-item img");
      expect(cardImg?.getAttribute("src")).toBe(iconUrl);
      expect(pinnedImg?.getAttribute("src")).toBe(iconUrl);

      cardImg?.dispatchEvent(new Event("error"));
      pinnedImg?.dispatchEvent(new Event("error"));
      await nextTick();

      expect(host.querySelector(".launcher-card img")).toBeNull();
      expect(host.querySelector(".launcher-pinned-item img")).toBeNull();
      expect(host.querySelector(".launcher-card .card-glyph")).not.toBeNull();
      expect(host.querySelector(".launcher-pinned-item .pinned-glyph")).not.toBeNull();

      epochRef.value += 1;
      await nextTick();

      expect(host.querySelector(".launcher-card img")?.getAttribute("src")).toBe(iconUrl);
      expect(host.querySelector(".launcher-pinned-item img")?.getAttribute("src")).toBe(iconUrl);
    } finally {
      app.unmount();
    }
  });
});
