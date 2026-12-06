import { onScopeDispose, shallowRef } from "vue";
import {
  buildLauncherProviderPayload,
  type LauncherProviderBinding,
} from "../lib/launcher";
import type { SearchItem } from "../types";

export type LauncherProviderTone = "ok" | "err" | "muted";

export interface UseLauncherProviderOptions {
  name: string;
  search: (query: string, signal: AbortSignal) => Promise<readonly SearchItem[]>;
  openItem: (item: SearchItem) => void | Promise<void>;
  clear?: () => void | Promise<void>;
  bridge?: KitovaLauncherApi | null;
  createId?: () => string;
}

export function useLauncherProvider(options: UseLauncherProviderOptions) {
  const candidate = options.bridge ?? window.KitovaLauncher ?? null;
  const bridge =
    candidate &&
    typeof candidate.registerProvider === "function" &&
    typeof candidate.onActivate === "function"
      ? candidate
      : null;
  const available = shallowRef(false);
  const status = shallowRef("");
  const tone = shallowRef<LauncherProviderTone>("muted");

  const bindings = new Map<string, LauncherProviderBinding>();
  let requestSequence = 0;
  let activeController: AbortController | null = null;
  let disposeProvider: (() => void | Promise<void>) | null = null;
  let disposeActivate: (() => void) | null = null;
  let registration: Promise<void> | null = null;
  let disposed = false;

  function setStatus(message: string, nextTone: LauncherProviderTone) {
    if (disposed) return;
    status.value = message;
    tone.value = nextTone;
  }

  async function clearTransient(): Promise<void> {
    try {
      await options.clear?.();
    } catch {
      if (!disposed) setStatus("快捷面板临时结果清理失败", "err");
    }
  }

  function invalidate() {
    requestSequence += 1;
    activeController?.abort();
    activeController = null;
    bindings.clear();
    void clearTransient();
  }

  async function searchProvider(
    query: string,
    externalSignal?: AbortSignal,
  ): Promise<KitovaLauncherItem[]> {
    if (!bridge || disposed) return [];
    const signal = externalSignal ?? new AbortController().signal;
    const request = ++requestSequence;
    activeController?.abort();
    const controller = new AbortController();
    activeController = controller;

    const abort = () => controller.abort();
    if (signal.aborted) controller.abort();
    else signal.addEventListener("abort", abort, { once: true });

    bindings.clear();
    const text = query.trim();
    if (!text) {
      await clearTransient();
      if (activeController === controller) activeController = null;
      signal.removeEventListener("abort", abort);
      return [];
    }

    try {
      const items = await options.search(text, controller.signal);
      if (disposed || controller.signal.aborted || request !== requestSequence) return [];
      const payload = buildLauncherProviderPayload(items, request, options.createId);
      for (const [id, binding] of payload.bindings) bindings.set(id, binding);
      setStatus(`实时搜索已返回 ${payload.items.length} 项`, "ok");
      return payload.items;
    } catch (error) {
      if (!controller.signal.aborted && !disposed && request === requestSequence) {
        setStatus(`本地搜索 provider 查询失败：${String(error)}`, "err");
      }
      return [];
    } finally {
      signal.removeEventListener("abort", abort);
      if (activeController === controller) activeController = null;
    }
  }

  async function activate(id: string): Promise<void> {
    if (disposed || !id) return;
    const binding = bindings.get(id);
    if (!binding || binding.request !== requestSequence || !binding.item.available) {
      bindings.delete(id);
      setStatus("快捷项已过期，请重新搜索", "muted");
      return;
    }

    try {
      await options.openItem(binding.item);
    } catch (error) {
      setStatus(`打开快捷项失败：${String(error)}`, "err");
    }
  }

  async function register(): Promise<void> {
    if (!bridge || disposed) return;
    try {
      const cleanup = await bridge.registerProvider({
        name: options.name,
        search: (query, context) => searchProvider(query, context.signal),
      });
      if (disposed) {
        cleanup?.();
        return;
      }
      disposeProvider = cleanup;
      const activateCleanup = bridge.onActivate((id) => {
        void activate(id);
      });
      disposeActivate = typeof activateCleanup === "function" ? activateCleanup : null;
      available.value = true;
      setStatus("快捷面板实时搜索已启用", "ok");
    } catch (error) {
      disposeProvider?.();
      disposeProvider = null;
      disposeActivate?.();
      disposeActivate = null;
      available.value = false;
      setStatus(`快捷面板 provider 注册失败：${String(error)}`, "err");
    }
  }

  registration = register();

  onScopeDispose(() => {
    disposed = true;
    requestSequence += 1;
    activeController?.abort();
    activeController = null;
    bindings.clear();
    disposeProvider?.();
    disposeProvider = null;
    disposeActivate?.();
    disposeActivate = null;
    void clearTransient();
  });

  async function settle(): Promise<void> {
    await registration;
  }

  return {
    available,
    status,
    tone,
    search: searchProvider,
    activate,
    invalidate,
    settle,
  };
}