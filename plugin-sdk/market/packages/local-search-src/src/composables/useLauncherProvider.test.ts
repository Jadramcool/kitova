import { effectScope, type EffectScope } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SearchItem } from "../types";
import { useLauncherProvider } from "./useLauncherProvider";

function item(
  id: string,
  name: string,
  path: string,
  overrides: Partial<SearchItem> = {},
): SearchItem {
  const separator = path.lastIndexOf("\\");
  return {
    id,
    name,
    path,
    parentPath: separator >= 0 ? path.slice(0, separator) : "",
    kind: "file",
    extension: name.includes(".") ? name.split(".").pop() ?? "" : "",
    size: 10,
    modifiedAt: 1,
    available: true,
    ...overrides,
  };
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
    onActivate,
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

const scopes: EffectScope[] = [];

function makeScope(): EffectScope {
  const scope = effectScope();
  scopes.push(scope);
  return scope;
}

afterEach(() => {
  for (const scope of scopes.splice(0)) scope.stop();
  delete window.KitovaLauncher;
});

describe("local search launcher provider", () => {
  it("registers a provider and opens only the current provider result", async () => {
    const source = item("source-1", "first.txt", "D:\\docs\\first.txt");
    const bridge = bridgeMock();
    const search = vi.fn(async () => [source]);
    const openItem = vi.fn();
    const scope = makeScope();
    const launcher = scope.run(() =>
      useLauncherProvider({
        name: "本地搜索",
        search,
        openItem,
        bridge: bridge.bridge,
      }),
    )!;
    await launcher.settle();

    expect(launcher.available.value).toBe(true);
    expect(bridge.registerProvider).toHaveBeenCalledWith(
      expect.objectContaining({ name: "本地搜索" }),
    );

    const results = await bridge.getProvider().search("first", {
      signal: new AbortController().signal,
    });
    expect(results).toHaveLength(1);
    expect(results[0]!.id).not.toContain(source.path);

    bridge.activate(results[0]!.id);
    await Promise.resolve();
    expect(openItem).toHaveBeenCalledWith(source);
  });

  it("returns an empty array for an empty query and clears transient results", async () => {
    const bridge = bridgeMock();
    const search = vi.fn(async () => []);
    const clear = vi.fn(async () => undefined);
    const scope = makeScope();
    const launcher = scope.run(() =>
      useLauncherProvider({
        name: "本地搜索",
        search,
        openItem: vi.fn(),
        clear,
        bridge: bridge.bridge,
      }),
    )!;
    await launcher.settle();

    await expect(
      bridge.getProvider().search("   ", { signal: new AbortController().signal }),
    ).resolves.toEqual([]);
    expect(search).not.toHaveBeenCalled();
    expect(clear).toHaveBeenCalled();
  });

  it("invalidates old ids when a new provider query starts", async () => {
    const first = item("source-1", "first.txt", "D:\\docs\\first.txt");
    const second = item("source-2", "second.txt", "D:\\docs\\second.txt");
    const bridge = bridgeMock();
    const search = vi.fn(async (query: string) => (query === "first" ? [first] : [second]));
    const openItem = vi.fn();
    const scope = makeScope();
    const launcher = scope.run(() =>
      useLauncherProvider({
        name: "本地搜索",
        search,
        openItem,
        bridge: bridge.bridge,
      }),
    )!;
    await launcher.settle();

    const firstResults = await bridge.getProvider().search("first", {
      signal: new AbortController().signal,
    });
    await bridge.getProvider().search("second", { signal: new AbortController().signal });
    bridge.activate(firstResults[0]!.id);
    await Promise.resolve();
    expect(openItem).not.toHaveBeenCalled();
  });

  it("ignores a result whose external signal was aborted", async () => {
    const source = item("source-1", "first.txt", "D:\\docs\\first.txt");
    const bridge = bridgeMock();
    let resolveSearch!: (items: SearchItem[]) => void;
    const search = vi.fn(
      () =>
        new Promise<SearchItem[]>((resolve) => {
          resolveSearch = resolve;
        }),
    );
    const scope = makeScope();
    const launcher = scope.run(() =>
      useLauncherProvider({
        name: "本地搜索",
        search,
        openItem: vi.fn(),
        bridge: bridge.bridge,
      }),
    )!;
    await launcher.settle();

    const controller = new AbortController();
    const pending = bridge.getProvider().search("first", { signal: controller.signal });
    controller.abort();
    resolveSearch([source]);
    await expect(pending).resolves.toEqual([]);
  });

  it("disposes provider and activation subscriptions on scope teardown", async () => {
    const bridge = bridgeMock();
    const clear = vi.fn(async () => undefined);
    const scope = makeScope();
    const launcher = scope.run(() =>
      useLauncherProvider({
        name: "本地搜索",
        search: vi.fn(async () => []),
        openItem: vi.fn(),
        clear,
        bridge: bridge.bridge,
      }),
    )!;
    await launcher.settle();

    scope.stop();
    await Promise.resolve();
    await Promise.resolve();
    expect(bridge.providerCleanup).toHaveBeenCalled();
    expect(bridge.activateCleanup).toHaveBeenCalled();
    expect(clear).toHaveBeenCalled();
  });

  it("degrades safely when the host has no launcher bridge", async () => {
    const search = vi.fn(async () => []);
    const scope = makeScope();
    const launcher = scope.run(() =>
      useLauncherProvider({
        name: "本地搜索",
        search,
        openItem: vi.fn(),
      }),
    )!;
    await launcher.settle();

    expect(launcher.available.value).toBe(false);
    await expect(
      launcher.search("first", new AbortController().signal),
    ).resolves.toEqual([]);
    expect(search).not.toHaveBeenCalled();
  });
});