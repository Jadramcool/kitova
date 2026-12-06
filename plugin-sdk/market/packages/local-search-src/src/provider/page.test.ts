import { afterEach, describe, expect, it, vi } from "vitest";
import type { SearchItem, SearchParams, SearchResponse } from "../types";
import { startProviderPage, type ProviderPageHandle } from "./page";

function item(
  id: string,
  name: string,
  overrides: Partial<SearchItem> = {},
): SearchItem {
  return {
    id,
    name,
    path: `D:\\results\\${name}`,
    parentPath: "D:\\results",
    kind: "file",
    extension: name.includes(".") ? (name.split(".").pop() ?? "") : "",
    size: 10,
    modifiedAt: 1,
    available: true,
    ...overrides,
  };
}

function response(items: SearchItem[]): SearchResponse {
  return { items, total: items.length, truncated: false, elapsedMs: 3 };
}

function bridgeMock() {
  let provider: KitovaLauncherProvider | null = null;
  let activate: ((id: string) => void) | null = null;
  const providerCleanup = vi.fn();
  const activateCleanup = vi.fn();
  const registerProvider = vi.fn(async (next: KitovaLauncherProvider) => {
    provider = next;
    return async () => {
      providerCleanup();
      if (provider === next) provider = null;
    };
  });
  const onActivate = vi.fn((handler: (id: string) => void) => {
    activate = handler;
    return () => {
      activateCleanup();
      if (activate === handler) activate = null;
    };
  });

  return {
    bridge: { registerProvider, onActivate } satisfies KitovaLauncherApi,
    registerProvider,
    providerCleanup,
    activateCleanup,
    getProvider() {
      expect(provider).not.toBeNull();
      return provider!;
    },
    activate(id: string) {
      expect(activate).not.toBeNull();
      activate?.(id);
    },
  };
}

function apiMock(launcherSearch: (params: SearchParams) => Promise<SearchResponse>) {
  return {
    loadStorage: vi.fn(async () => ({
      category: "all",
      matchPath: false,
      sortMode: "modified_desc" as const,
    })),
    launcherSearch: vi.fn(launcherSearch),
    launcherOpenEntry: vi.fn(async () => undefined),
    launcherClear: vi.fn(async () => undefined),
  };
}

const pages: ProviderPageHandle[] = [];

function start(options: Parameters<typeof startProviderPage>[0]) {
  const page = startProviderPage(options);
  pages.push(page);
  return page;
}

async function flush() {
  await new Promise<void>((resolve) => setTimeout(resolve, 0));
}

afterEach(() => {
  for (const page of pages.splice(0)) page.stop();
  delete window.KitovaLauncher;
});

describe("local search provider page", () => {
  it("registers without rendering and opens only the current safe result", async () => {
    const bridge = bridgeMock();
    const api = apiMock(async () =>
      response([item("safe-id", "report.pdf"), item("exe-id", "installer.exe")]),
    );
    const page = start({ bridge: bridge.bridge, api, createId: () => "opaque-safe" });
    await page.settle();

    expect(document.querySelector("#app")).toBeNull();
    expect(bridge.registerProvider).toHaveBeenCalledWith(
      expect.objectContaining({ name: "本地搜索" }),
    );

    const results = await bridge.getProvider().search("report", {
      signal: new AbortController().signal,
    });
    expect(results).toEqual([{ id: "opaque-safe", title: "report.pdf", subtitle: "D:\\results" }]);

    bridge.activate(results[0]!.id);
    await flush();
    expect(api.launcherOpenEntry).toHaveBeenCalledWith("safe-id");
  });

  it("returns no results and clears transient state for empty or aborted queries", async () => {
    const bridge = bridgeMock();
    const api = apiMock(async () => response([item("safe-id", "report.pdf")]));
    const page = start({ bridge: bridge.bridge, api });
    await page.settle();

    await expect(
      bridge.getProvider().search("   ", { signal: new AbortController().signal }),
    ).resolves.toEqual([]);
    expect(api.launcherClear).toHaveBeenCalled();

    const controller = new AbortController();
    controller.abort();
    await expect(
      bridge.getProvider().search("report", { signal: controller.signal }),
    ).resolves.toEqual([]);
    expect(api.launcherSearch).not.toHaveBeenCalled();
  });

  it("rejects unknown and stale activation ids", async () => {
    const bridge = bridgeMock();
    const api = apiMock(async (params) =>
      response([
        params.query === "first"
          ? item("first-id", "first.pdf")
          : item("second-id", "second.pdf"),
      ]),
    );
    const page = start({ bridge: bridge.bridge, api, createId: () => crypto.randomUUID() });
    await page.settle();

    const first = await bridge.getProvider().search("first", {
      signal: new AbortController().signal,
    });
    await bridge.getProvider().search("second", { signal: new AbortController().signal });

    bridge.activate(first[0]!.id);
    bridge.activate("unknown-id");
    await flush();
    expect(api.launcherOpenEntry).not.toHaveBeenCalled();
  });

  it("does not let an aborted old query replace a newer one", async () => {
    const bridge = bridgeMock();
    let resolveFirst!: (value: SearchResponse) => void;
    const api = apiMock(
      (params) =>
        new Promise<SearchResponse>((resolve) => {
          if (params.query === "first") resolveFirst = resolve;
          else resolve(response([item("second-id", "second.pdf")]));
        }),
    );
    const page = start({
      bridge: bridge.bridge,
      api,
      createId: (() => {
        let index = 0;
        return () => `opaque-${++index}`;
      })(),
    });
    await page.settle();

    const oldQuery = bridge.getProvider().search("first", {
      signal: new AbortController().signal,
    });
    await Promise.resolve();
    const current = await bridge.getProvider().search("second", {
      signal: new AbortController().signal,
    });
    resolveFirst(response([item("first-id", "first.pdf")]));

    await expect(oldQuery).resolves.toEqual([]);
    expect(current[0]?.title).toBe("second.pdf");
  });

  it("unregisters and clears transient launcher results on pagehide", async () => {
    const bridge = bridgeMock();
    const api = apiMock(async () => response([]));
    const page = start({ bridge: bridge.bridge, api });
    await page.settle();

    window.dispatchEvent(new Event("pagehide"));
    await flush();
    await Promise.resolve();

    expect(bridge.providerCleanup).toHaveBeenCalled();
    expect(bridge.activateCleanup).toHaveBeenCalled();
    expect(api.launcherClear).toHaveBeenCalled();
  });
});
