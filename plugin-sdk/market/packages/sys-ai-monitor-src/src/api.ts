import type {
  AiSnapshot,
  AntigravityDetectResponse,
  AppSettings,
  CompanionSnapshot,
  ConfigureResponse,
  HardwareSnapshot,
  LanSnapshot,
} from "./types";

interface NativeBridge {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
}

function bridge(): NativeBridge {
  if (!window.__TAURI__) {
    throw new Error("宿主桥未注入，请从 Kitova 插件窗口运行");
  }
  return window.__TAURI__;
}

function callNative<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return bridge().core.invoke<T>("native_call", { method, params });
}

export const api = {
  configure(settings: AppSettings): Promise<ConfigureResponse> {
    return callNative("configure", { settings });
  },

  hardware(): Promise<HardwareSnapshot> {
    return callNative("monitor_snapshot");
  },

  ai(refresh = false): Promise<AiSnapshot> {
    return callNative("ai_snapshot", { refresh });
  },

  companion(refreshWeather = false): Promise<CompanionSnapshot> {
    return callNative("companion_snapshot", { refreshWeather });
  },

  detectAntigravity(command: string): Promise<AntigravityDetectResponse> {
    return callNative("antigravity_detect", { command });
  },

  lanStatus(): Promise<LanSnapshot> {
    return callNative("lan_status");
  },

  lanStart(port: number, token?: string): Promise<LanSnapshot> {
    return callNative("lan_start", token ? { port, token } : { port });
  },

  lanRotateToken(): Promise<LanSnapshot> {
    return callNative("lan_rotate_token");
  },

  lanStop(): Promise<LanSnapshot> {
    return callNative("lan_stop");
  },

  copyText(text: string): Promise<void> {
    return bridge().core.invoke("clipboard_write", { text });
  },

  loadSettings(): Promise<unknown> {
    return bridge().core.invoke<unknown>("storage_load");
  },

  saveSettings(settings: AppSettings): Promise<void> {
    return bridge().core.invoke("storage_save", { data: settings });
  },
};
