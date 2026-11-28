import type { ApiRequest, ApiResponse } from "./types";
import { buildRequestUrl, enabledRows, resolveRequest } from "./lib/http";

interface TauriGlobal {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
}

declare global {
  interface Window {
    __TAURI__?: TauriGlobal;
  }
}

function tauri(): TauriGlobal {
  const bridge = window.__TAURI__;
  if (!bridge) throw new Error("宿主桥未注入（__TAURI__ 不存在）");
  return bridge;
}

function call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return tauri().core.invoke<T>("native_call", { method, params });
}

export const api = {
  sendRequest(request: ApiRequest, variables: Map<string, string>): Promise<ApiResponse> {
    const resolved = resolveRequest(request, variables);
    return call("send_request", {
      method: resolved.method,
      url: buildRequestUrl(request, variables),
      headers: enabledRows(resolved.headers).map((header) => ({
        name: header.key,
        value: header.value,
        enabled: true,
      })),
      body: {
        mode: resolved.body.mode,
        content: resolved.body.content,
        form: enabledRows(resolved.body.form).map((row) => ({
          key: row.key,
          value: row.value,
          enabled: true,
        })),
      },
      timeoutMs: resolved.timeoutMs,
      followRedirects: resolved.followRedirects,
      maxResponseBytes: 8 * 1024 * 1024,
    });
  },

  async copyText(text: string): Promise<void> {
    try {
      await tauri().core.invoke("clipboard_write", { text });
    } catch {
      await navigator.clipboard.writeText(text);
    }
  },

  loadStore<T>(): Promise<T | null> {
    return tauri().core.invoke<T | null>("storage_load");
  },

  saveStore<T>(data: T): Promise<void> {
    return tauri().core.invoke("storage_save", { data });
  },
};
