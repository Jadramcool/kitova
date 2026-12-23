import { onBeforeUnmount, shallowRef } from "vue";
import { api } from "../api";
import { normalizeSettings } from "../lib/settings";
import type {
  AiSnapshot,
  AntigravityDetectResponse,
  AppSettings,
  CompanionSnapshot,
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
  const companion = shallowRef<CompanionSnapshot | null>(null);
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
  let companionTimer: number | undefined;
  let hardwareInFlight = false;
  let aiInFlight = false;
  let companionInFlight = false;
  let disposed = false;

  function restartTimers() {
    window.clearInterval(hardwareTimer);
    window.clearInterval(aiTimer);
    window.clearInterval(companionTimer);
    hardwareTimer = window.setInterval(
      () => void refreshHardware(),
      settings.value.refreshIntervalSeconds * 1000,
    );
    aiTimer = window.setInterval(() => void refreshAi(false), 60_000);
    companionTimer = window.setInterval(() => void refreshCompanion(false), 2000);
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

  async function refreshCompanion(refreshWeather = false) {
    if (companionInFlight || disposed) return;
    companionInFlight = true;
    try {
      companion.value = await api.companion(refreshWeather);
    } catch {
      // Companion telemetry (weather/media) degrades silently.
    } finally {
      companionInFlight = false;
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
    await Promise.all([refreshHardware(), refreshAi(true), refreshCompanion(true), refreshLan()]);
  }

  async function initialize() {
    initializing.value = true;
    try {
      const stored = await api.loadSettings();
      settings.value = normalizeSettings(stored);
      storageLoaded.value = true;
      await api.configure(settings.value);
      await Promise.all([refreshHardware(), refreshAi(true), refreshCompanion(true), refreshLan()]);
      if (
        lan.value.running &&
        settings.value.lan.rememberToken &&
        lan.value.token &&
        lan.value.token !== settings.value.lan.savedToken
      ) {
        const updated = normalizeSettings({
          ...settings.value,
          lan: { ...settings.value.lan, savedToken: lan.value.token },
        });
        settings.value = updated;
        await api.saveSettings(updated);
      }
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
    await Promise.all([refreshAi(true), refreshCompanion(true)]);
    return response;
  }

  async function startLan(port: number) {
    lanBusy.value = true;
    try {
      const preferredToken =
        settings.value.lan.rememberToken && settings.value.lan.savedToken
          ? settings.value.lan.savedToken
          : undefined;
      lan.value = await api.lanStart(port, preferredToken);
      const nextToken = settings.value.lan.rememberToken ? lan.value.token : "";
      if (settings.value.lanPort !== port || settings.value.lan.savedToken !== nextToken) {
        const updated = normalizeSettings({
          ...settings.value,
          lanPort: port,
          lan: { ...settings.value.lan, savedToken: nextToken },
        });
        await api.configure(updated);
        await api.saveSettings(updated);
        settings.value = updated;
      }
    } catch (error) {
      lan.value = { ...lan.value, error: errorText(error) };
      throw error;
    } finally {
      lanBusy.value = false;
    }
  }

  async function rotateLanToken() {
    lanBusy.value = true;
    try {
      lan.value = await api.lanRotateToken();
      if (settings.value.lan.rememberToken && lan.value.token) {
        const updated = normalizeSettings({
          ...settings.value,
          lan: { ...settings.value.lan, savedToken: lan.value.token },
        });
        await api.configure(updated);
        await api.saveSettings(updated);
        settings.value = updated;
      }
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
    window.clearInterval(companionTimer);
  }

  onBeforeUnmount(dispose);

  return {
    settings,
    hardware,
    ai,
    companion,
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
    refreshCompanion,
    refreshLan,
    saveSettings,
    startLan,
    rotateLanToken,
    stopLan,
    detectAntigravity,
  };
}
