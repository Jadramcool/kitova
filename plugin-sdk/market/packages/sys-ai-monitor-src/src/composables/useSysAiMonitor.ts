import { onBeforeUnmount, shallowRef } from "vue";
import { api } from "../api";
import { normalizeSettings } from "../lib/settings";
import type {
  AiSnapshot,
  AntigravityDetectResponse,
  AppSettings,
  ConfigureResponse,
  HardwareSnapshot,
  LanSnapshot,
} from "../types";

const EMPTY_LAN: LanSnapshot = {
  running: false,
  port: 19288,
  token: "",
  url: null,
  localIps: [],
  qrDataUrl: null,
  startedAtMs: null,
  requestCount: 0,
  lastAccessAtMs: null,
  error: null,
};

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function useSysAiMonitor() {
  const settings = shallowRef<AppSettings>(normalizeSettings(null));
  const hardware = shallowRef<HardwareSnapshot | null>(null);
  const ai = shallowRef<AiSnapshot | null>(null);
  const lan = shallowRef<LanSnapshot>({ ...EMPTY_LAN });
  const initializing = shallowRef(true);
  const hardwareLoading = shallowRef(false);
  const aiLoading = shallowRef(false);
  const lanBusy = shallowRef(false);
  const hardwareError = shallowRef("");
  const aiError = shallowRef("");
  const storageLoaded = shallowRef(false);

  let hardwareTimer: number | undefined;
  let aiTimer: number | undefined;
  let hardwareInFlight = false;
  let aiInFlight = false;
  let disposed = false;

  function restartTimers() {
    window.clearInterval(hardwareTimer);
    window.clearInterval(aiTimer);
    hardwareTimer = window.setInterval(
      () => void refreshHardware(),
      settings.value.refreshIntervalSeconds * 1000,
    );
    aiTimer = window.setInterval(() => void refreshAi(false), 60_000);
  }

  async function refreshHardware() {
    if (hardwareInFlight || disposed) return;
    hardwareInFlight = true;
    hardwareLoading.value = true;
    try {
      hardware.value = await api.hardware();
      hardwareError.value = "";
    } catch (error) {
      hardwareError.value = errorText(error);
    } finally {
      hardwareInFlight = false;
      hardwareLoading.value = false;
    }
  }

  async function refreshAi(force = false) {
    if (aiInFlight || disposed) return;
    aiInFlight = true;
    aiLoading.value = true;
    try {
      ai.value = await api.ai(force);
      aiError.value = "";
    } catch (error) {
      aiError.value = errorText(error);
    } finally {
      aiInFlight = false;
      aiLoading.value = false;
    }
  }

  async function refreshLan() {
    try {
      lan.value = await api.lanStatus();
    } catch (error) {
      lan.value = { ...lan.value, error: errorText(error) };
    }
  }

  async function refreshAll() {
    await Promise.all([refreshHardware(), refreshAi(true), refreshLan()]);
  }

  async function initialize() {
    initializing.value = true;
    try {
      const stored = await api.loadSettings();
      settings.value = normalizeSettings(stored);
      storageLoaded.value = true;
      await api.configure(settings.value);
      await Promise.all([refreshHardware(), refreshAi(true), refreshLan()]);
      restartTimers();
    } catch (error) {
      hardwareError.value = errorText(error);
    } finally {
      initializing.value = false;
    }
  }

  async function saveSettings(next: AppSettings): Promise<ConfigureResponse> {
    const normalized = normalizeSettings(next);
    const response = await api.configure(normalized);
    await api.saveSettings(normalized);
    settings.value = normalized;
    restartTimers();
    await refreshAi(true);
    return response;
  }

  async function startLan(port: number) {
    lanBusy.value = true;
    try {
      lan.value = await api.lanStart(port);
    } catch (error) {
      lan.value = { ...lan.value, error: errorText(error) };
      throw error;
    } finally {
      lanBusy.value = false;
    }
  }

  async function stopLan() {
    lanBusy.value = true;
    try {
      lan.value = await api.lanStop();
    } catch (error) {
      lan.value = { ...lan.value, error: errorText(error) };
      throw error;
    } finally {
      lanBusy.value = false;
    }
  }

  async function detectAntigravity(command: string): Promise<AntigravityDetectResponse> {
    return api.detectAntigravity(command);
  }

  function dispose() {
    disposed = true;
    window.clearInterval(hardwareTimer);
    window.clearInterval(aiTimer);
  }

  onBeforeUnmount(dispose);

  return {
    settings,
    hardware,
    ai,
    lan,
    initializing,
    hardwareLoading,
    aiLoading,
    lanBusy,
    hardwareError,
    aiError,
    storageLoaded,
    initialize,
    refreshAll,
    refreshHardware,
    refreshAi,
    refreshLan,
    saveSettings,
    startLan,
    stopLan,
    detectAntigravity,
  };
}
