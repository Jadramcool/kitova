import { effectScope } from "vue";
import { api } from "../api";
import { useLauncherProvider } from "../composables/useLauncherProvider";
import {
  isSensitiveLauncherItem,
  searchLauncherWithPreferences,
} from "../lib/launcherSearch";
import type { SearchParams, SearchResponse } from "../types";

type ProviderPageApi = {
  loadStorage: () => Promise<Record<string, unknown>>;
  launcherSearch: (params: SearchParams) => Promise<SearchResponse>;
  launcherOpenEntry: (id: string) => Promise<void>;
  launcherClear: () => Promise<void>;
};

export interface ProviderPageOptions {
  api?: ProviderPageApi;
  bridge?: KitovaLauncherApi | null;
  createId?: () => string;
  eventTarget?: Window;
}

export interface ProviderPageHandle {
  settle(): Promise<void>;
  search(query: string, signal?: AbortSignal): Promise<KitovaLauncherItem[]>;
  stop(): void;
}

export function startProviderPage(options: ProviderPageOptions = {}): ProviderPageHandle {
  const bridge =
    options.bridge === undefined ? (window.KitovaLauncher ?? null) : options.bridge;
  const dependencies = options.api ?? api;
  const eventTarget = options.eventTarget ?? window;
  const scope = effectScope();
  let stopped = false;

  const launcher = scope.run(() =>
    useLauncherProvider({
      name: "本地搜索",
      bridge,
      createId: options.createId,
      search: (query, signal) =>
        searchLauncherWithPreferences(query, signal, dependencies),
      openItem: async (item) => {
        if (isSensitiveLauncherItem(item)) return;
        await dependencies.launcherOpenEntry(item.id);
      },
      clear: () => dependencies.launcherClear(),
    }),
  );

  const stop = () => {
    if (stopped) return;
    stopped = true;
    eventTarget.removeEventListener("pagehide", stop);
    scope.stop();
  };

  eventTarget.addEventListener("pagehide", stop, { once: true });

  return {
    settle: () => launcher?.settle() ?? Promise.resolve(),
    search: (query, signal) =>
      launcher?.search(query, signal) ?? Promise.resolve<KitovaLauncherItem[]>([]),
    stop,
  };
}
