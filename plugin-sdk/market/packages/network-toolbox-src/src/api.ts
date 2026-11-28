import type {
  AdapterInfo,
  ConnectivityReport,
  ControlStateResponse,
  DnsMode,
  NetworkActionResponse,
  NetworkSettings,
  NetworkSnapshot,
  SpeedTestDurationSeconds,
  SpeedTestMode,
  SpeedTestProvider,
  SpeedTestSnapshot,
  SpeedTestThreads,
} from "./types";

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

function call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return tauri().core.invoke<T>("native_call", { method, params });
}

export const api = {
  snapshot(): Promise<NetworkSnapshot> {
    return call("network_snapshot");
  },

  refreshControlState(): Promise<ControlStateResponse> {
    return call("refresh_control_state");
  },

  testConnectivity(): Promise<ConnectivityReport> {
    return call("test_connectivity");
  },

  setInternetBlock(enabled: boolean): Promise<NetworkActionResponse> {
    return call("set_internet_block", { enabled });
  },

  setThrottle(enabled: boolean, mbps: number): Promise<NetworkActionResponse> {
    return call("set_throttle", { enabled, mbps });
  },

  resetNetworkControls(): Promise<NetworkActionResponse> {
    return call("reset_network_controls");
  },

  startSpeedTest(
    mode: SpeedTestMode,
    provider: SpeedTestProvider,
    durationSeconds: SpeedTestDurationSeconds,
    threads: SpeedTestThreads,
    url: string | null,
  ): Promise<SpeedTestSnapshot> {
    return call("speed_test_start", { mode, provider, durationSeconds, threads, url });
  },

  pollSpeedTest(): Promise<SpeedTestSnapshot> {
    return call("speed_test_poll");
  },

  cancelSpeedTest(): Promise<SpeedTestSnapshot> {
    return call("speed_test_cancel");
  },

  setDns(
    interfaceIndex: number,
    mode: DnsMode,
    addresses: string[],
  ): Promise<NetworkActionResponse> {
    return call("set_dns", { interfaceIndex, mode, addresses });
  },

  loadSettings(): Promise<NetworkSettings | null> {
    return tauri().core.invoke("storage_load");
  },

  saveSettings(settings: NetworkSettings): Promise<void> {
    return tauri().core.invoke("storage_save", { data: settings });
  },

  adapterSummary(adapter: AdapterInfo): string {
    return adapter.ipv4[0] ?? adapter.ipv6[0] ?? "未分配地址";
  },
};