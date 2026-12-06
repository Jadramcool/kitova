import type { EverythingHealth, FilePreview, SearchParams, SearchResponse } from "./types";

interface TauriGlobal {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
}

function tauri(): TauriGlobal {
  const bridge = window.__TAURI__;
  if (!bridge) throw new Error("宿主桥未注入（__TAURI__ 不存在）");
  return bridge;
}

function nativeCall<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return tauri().core.invoke<T>("native_call", { method, params });
}

function searchParams(params: SearchParams): Record<string, unknown> {
  return {
    query: params.query,
    matchPath: params.matchPath,
    kind: params.kind,
    extensions: params.extensions,
    limit: params.limit ?? 80,
  };
}

export const api = {
  health(): Promise<EverythingHealth> {
    return nativeCall<EverythingHealth>("health");
  },

  launchClient(): Promise<{ clientPath: string }> {
    return nativeCall<{ clientPath: string }>("launch_client");
  },

  openClient(): Promise<void> {
    return nativeCall<void>("open_client");
  },

  search(params: SearchParams): Promise<SearchResponse> {
    return nativeCall<SearchResponse>("search", searchParams(params));
  },

  launcherSearch(params: SearchParams): Promise<SearchResponse> {
    return nativeCall<SearchResponse>("launcher_search", searchParams(params));
  },

  openEntry(id: string): Promise<void> {
    return nativeCall<void>("open_entry", { id });
  },

  launcherOpenEntry(id: string): Promise<void> {
    return nativeCall<void>("launcher_open_entry", { id });
  },

  launcherClear(): Promise<void> {
    return nativeCall<void>("launcher_clear");
  },

  revealEntry(id: string): Promise<void> {
    return nativeCall<void>("reveal_entry", { id });
  },

  previewEntry(id: string): Promise<FilePreview> {
    return nativeCall<FilePreview>("preview_entry", { id });
  },

  async copyText(text: string): Promise<void> {
    try {
      await tauri().core.invoke("clipboard_write", { text });
    } catch {
      await navigator.clipboard.writeText(text);
    }
  },

  loadStorage(): Promise<Record<string, unknown>> {
    return tauri().core.invoke("storage_load");
  },

  saveStorage(data: object): Promise<void> {
    return tauri().core.invoke("storage_save", { data });
  },
} as const;
