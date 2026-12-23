import { computed, onBeforeUnmount, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import type {
  CaptureCaInfo,
  CaptureDeviceItem,
  CaptureDeviceProbe,
  CaptureFlowDetailResponse,
  CaptureFlowSummary,
  CaptureMode,
  CaptureProjectHooks,
  CaptureStatusResponse,
} from "../types";

type NoticeTone = "ok" | "err" | "muted";

interface Options {
  notify: (message: string, tone?: NoticeTone, timeout?: number) => void;
  onPreferencesChange?: (prefs: {
    mode: CaptureMode;
    port: number;
    exportRedact: boolean;
  }) => void;
}

const MAX_CLIENT_FLOWS = 5000;
const RECENT_TCP_STORAGE_KEY = "kitova.flutter.capture.recentTcpDevices";
const MAX_RECENT_TCP_DEVICES = 5;
const TCP_ENDPOINT_RE = /^(\[[^\]]+\]|[^:\s]+):(\d{1,5})$/;

function isTcpEndpoint(serial: string): boolean {
  const match = TCP_ENDPOINT_RE.exec(serial.trim());
  if (!match) return false;
  const port = Number(match[2]);
  return Number.isInteger(port) && port >= 1 && port <= 65535;
}

function loadRecentTcpDevices(): string[] {
  try {
    const raw = window.localStorage.getItem(RECENT_TCP_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is string => typeof item === "string" && isTcpEndpoint(item))
      .slice(0, MAX_RECENT_TCP_DEVICES);
  } catch {
    return [];
  }
}

function saveRecentTcpDevices(list: string[]): void {
  try {
    window.localStorage.setItem(RECENT_TCP_STORAGE_KEY, JSON.stringify(list));
  } catch {
    /* ignore storage error */
  }
}

export function useDeviceCapture(options: Options) {
  const mode = shallowRef<CaptureMode>("auto");
  const port = shallowRef(8899);
  const exportRedact = shallowRef(false);

  const devices = shallowRef<CaptureDeviceItem[]>([]);
  const selectedSerial = shallowRef("");
  const devicesLoading = shallowRef(false);
  const recentTcpDevices = shallowRef<string[]>(loadRecentTcpDevices());
  const connectingAddress = shallowRef("");
  const connectError = shallowRef("");
  const probe = shallowRef<CaptureDeviceProbe | null>(null);
  const probing = shallowRef(false);

  const status = shallowRef<CaptureStatusResponse | null>(null);
  const busy = shallowRef(false);
  const error = shallowRef("");

  const flows = shallowRef<CaptureFlowSummary[]>([]);
  const selectedId = shallowRef<number | null>(null);
  const detail = shallowRef<CaptureFlowDetailResponse | null>(null);
  const detailLoading = shallowRef(false);
  const detailError = shallowRef("");
  const paused = shallowRef(false);
  const pendingNewCount = shallowRef(0);
  const pollError = shallowRef("");

  const caInfo = shallowRef<CaptureCaInfo | null>(null);
  const certBusy = shallowRef(false);
  const certMessage = shallowRef("");

  const diagPath = shallowRef("");
  const diagContent = shallowRef("");
  const projectHooks = shallowRef<CaptureProjectHooks | null>(null);

  let pollSeq: number | null = null;
  let pollTimer: number | undefined;
  let pollInFlight = false;
  let consecutivePollErrors = 0;

  const running = computed(() => Boolean(status.value?.engineRunning));
  const dirtyDevices = computed(() => status.value?.dirtyDevices ?? []);
  const hasDirty = computed(() => dirtyDevices.value.length > 0);
  const selectedFlow = computed(
    () => flows.value.find((item) => item.id === selectedId.value) ?? null,
  );
  const onlineDevices = computed(() => devices.value.filter((d) => d.state === "device"));

  function applyPreferences(prefs: {
    mode?: CaptureMode;
    port?: number;
    exportRedact?: boolean;
  }) {
    if (
      prefs.mode === "auto" ||
      prefs.mode === "usb-proxy" ||
      prefs.mode === "root-transparent"
    ) {
      mode.value = prefs.mode;
    }
    if (typeof prefs.port === "number" && prefs.port >= 1024 && prefs.port <= 65535) {
      port.value = prefs.port;
    }
    if (typeof prefs.exportRedact === "boolean") {
      exportRedact.value = prefs.exportRedact;
    }
  }

  function emitPrefs() {
    options.onPreferencesChange?.({
      mode: mode.value,
      port: port.value,
      exportRedact: exportRedact.value,
    });
  }

  function setMode(next: CaptureMode) {
    mode.value = next;
    emitPrefs();
  }

  function setPort(next: number) {
    if (!Number.isFinite(next)) return;
    port.value = Math.min(65535, Math.max(1024, Math.trunc(next)));
    emitPrefs();
  }

  function setExportRedact(next: boolean) {
    exportRedact.value = next;
    emitPrefs();
  }

  function stopPolling() {
    if (pollTimer) {
      window.clearInterval(pollTimer);
      pollTimer = undefined;
    }
  }

  function startPolling() {
    if (pollTimer) return;
    pollTimer = window.setInterval(() => {
      void pollFlows();
    }, 900);
  }

  async function refreshStatus(): Promise<void> {
    try {
      const next = await api.captureStatus();
      status.value = next;
      if (next.ca) caInfo.value = next.ca;
      if (next.engineRunning) startPolling();
      else stopPolling();
    } catch (caught) {
      error.value = errorMessage(caught);
    }
  }

  function rememberTcpDevice(address: string): void {
    const clean = address.trim();
    if (!isTcpEndpoint(clean)) return;
    const next = [clean, ...recentTcpDevices.value.filter((item) => item !== clean)].slice(
      0,
      MAX_RECENT_TCP_DEVICES,
    );
    recentTcpDevices.value = next;
    saveRecentTcpDevices(next);
  }

  function removeRecentTcpDevice(address: string): void {
    const next = recentTcpDevices.value.filter((item) => item !== address);
    recentTcpDevices.value = next;
    saveRecentTcpDevices(next);
  }

  async function connectDevice(
    address: string,
    opts?: { silent?: boolean },
  ): Promise<boolean> {
    const clean = address.trim();
    if (!clean) {
      if (!opts?.silent) connectError.value = "请输入设备 IP:端口，例如 192.168.1.46:5555";
      return false;
    }
    if (!isTcpEndpoint(clean)) {
      if (!opts?.silent) connectError.value = "地址格式无效，请使用 IP:端口（如 192.168.1.46:5555）";
      return false;
    }
    if (connectingAddress.value) return false;
    connectingAddress.value = clean;
    if (!opts?.silent) connectError.value = "";
    try {
      const response = await api.captureConnectDevice(clean);
      rememberTcpDevice(response.address || clean);
      devices.value = response.devices;
      const online = response.devices.filter((d) => d.state === "device");
      const target = online.find((d) => d.serial === clean) ?? online.find((d) => d.network);
      if (target) {
        selectedSerial.value = target.serial;
        void probeSelectedDevice();
      }
      if (opts?.silent) {
        options.notify(`已自动重连 ${clean}`, "ok", 3500);
      } else {
        options.notify(response.message || `已连接 ${clean}`, "ok", 4000);
      }
      return true;
    } catch (caught) {
      if (!opts?.silent) {
        connectError.value = errorMessage(caught);
        options.notify(`连接设备失败：${connectError.value}`, "err", 6000);
      }
      return false;
    } finally {
      connectingAddress.value = "";
    }
  }

  async function loadDevices(opts?: { autoReconnect?: boolean }): Promise<void> {
    devicesLoading.value = true;
    error.value = "";
    try {
      const response = await api.captureListDevices();
      devices.value = response.devices;
      const online = response.devices.filter((d) => d.state === "device");
      for (const dev of online) {
        if (dev.network && isTcpEndpoint(dev.serial)) {
          rememberTcpDevice(dev.serial);
        }
      }
      const prevSelected = selectedSerial.value;
      if (!prevSelected || !online.some((d) => d.serial === prevSelected)) {
        selectedSerial.value = online[0]?.serial ?? "";
      }
      if (selectedSerial.value) {
        void probeSelectedDevice();
      } else {
        probe.value = null;
      }
      const allowAuto = opts?.autoReconnect !== false && !running.value;
      if (allowAuto) {
        const candidate =
          prevSelected &&
          isTcpEndpoint(prevSelected) &&
          !online.some((d) => d.serial === prevSelected)
            ? prevSelected
            : online.length === 0
              ? recentTcpDevices.value[0]
              : "";
        if (candidate) {
          void connectDevice(candidate, { silent: true });
        }
      }
    } catch (caught) {
      error.value = errorMessage(caught);
    } finally {
      devicesLoading.value = false;
    }
  }

  async function probeSelectedDevice(): Promise<void> {
    const serial = selectedSerial.value;
    if (!serial) {
      probe.value = null;
      return;
    }
    probing.value = true;
    try {
      probe.value = await api.captureProbeDevice(serial);
    } catch (caught) {
      options.notify(`探测设备失败：${errorMessage(caught)}`, "err", 5000);
    } finally {
      probing.value = false;
    }
  }

  async function selectDevice(serial: string): Promise<void> {
    selectedSerial.value = serial;
    const dev = devices.value.find((d) => d.serial === serial);
    if (dev?.network && isTcpEndpoint(serial)) {
      rememberTcpDevice(serial);
    }
    await probeSelectedDevice();
  }

  async function startCapture(): Promise<void> {
    if (busy.value) return;
    busy.value = true;
    error.value = "";
    try {
      const next = await api.captureStart({
        serial: selectedSerial.value || null,
        mode: mode.value,
        port: port.value,
        installSystemCert: true,
        pushUserCert: true,
      });
      status.value = next;
      if (next.ca) caInfo.value = next.ca;
      startPolling();
      await pollFlows(true);
      const summary = next.transparentOn
        ? `已开启 Root 透明抓包（:${next.port} / 桥 :${next.bridgePort ?? ""}）`
        : next.serial
          ? `已开启 USB 代理抓包（:${next.port}）`
          : `已启动本地抓包引擎（127.0.0.1:${next.port}）`;
      options.notify(summary, "ok");
      if (selectedSerial.value) void probeSelectedDevice();
    } catch (caught) {
      error.value = errorMessage(caught);
      options.notify(`启动抓包失败：${error.value}`, "err", 7000);
    } finally {
      busy.value = false;
    }
  }

  async function stopCapture(): Promise<void> {
    if (busy.value) return;
    busy.value = true;
    try {
      const next = await api.captureStop(selectedSerial.value || status.value?.serial);
      status.value = next;
      stopPolling();
      options.notify("抓包已停止，设备代理与重定向规则已清理", "ok");
      if (selectedSerial.value) void probeSelectedDevice();
    } catch (caught) {
      error.value = errorMessage(caught);
      options.notify(`停止抓包失败：${error.value}`, "err", 7000);
    } finally {
      busy.value = false;
    }
  }

  async function toggleCapture(): Promise<void> {
    if (running.value) await stopCapture();
    else await startCapture();
  }

  async function refreshSelectedDetailSilently(id: number): Promise<void> {
    try {
      const fresh = await api.captureDetail(id);
      if (selectedId.value === id) {
        detail.value = fresh;
        detailError.value = "";
      }
    } catch {
      /* 静默刷新失败保持已有详情 */
    }
  }

  async function togglePaused(): Promise<void> {
    paused.value = !paused.value;
    if (!paused.value) {
      pendingNewCount.value = 0;
      await pollFlows(true);
    }
  }

  function removeFlowLocal(id: number): void {
    flows.value = flows.value.filter((f) => f.id !== id);
    if (selectedId.value === id) {
      selectedId.value = null;
      detail.value = null;
      detailError.value = "";
    }
  }

  async function pollFlows(full = false): Promise<void> {
    if (pollInFlight) return;
    if (paused.value && !full) {
      try {
        const snapshot = await api.capturePoll(pollSeq, 1);
        pendingNewCount.value = Math.max(0, snapshot.total - flows.value.length);
      } catch {
        /* 忽略暂停态计数探测失败 */
      }
      return;
    }
    pollInFlight = true;
    try {
      const response = await api.capturePoll(full ? null : pollSeq, 600);
      consecutivePollErrors = 0;
      pollError.value = "";
      const prevSelected = flows.value.find((f) => f.id === selectedId.value);
      let shouldRefreshDetail = false;

      if (response.reset) {
        const list = response.events
          .filter((ev) => ev.kind === "upsert" && ev.flow)
          .map((ev) => ev.flow as CaptureFlowSummary);
        flows.value = list.sort((a, b) => b.id - a.id).slice(0, MAX_CLIENT_FLOWS);
        const nextSelected = flows.value.find((f) => f.id === selectedId.value);
        if (prevSelected?.pending && nextSelected && !nextSelected.pending) {
          shouldRefreshDetail = true;
        }
      } else if (response.events.length > 0) {
        const map = new Map(flows.value.map((f) => [f.id, f]));
        for (const ev of response.events) {
          if (ev.kind === "remove") map.delete(ev.id);
          else if (ev.flow) {
            if (
              ev.flow.id === selectedId.value &&
              prevSelected?.pending &&
              !ev.flow.pending
            ) {
              shouldRefreshDetail = true;
            }
            map.set(ev.id, ev.flow);
          }
        }
        flows.value = [...map.values()]
          .sort((a, b) => b.id - a.id)
          .slice(0, MAX_CLIENT_FLOWS);
      }
      pollSeq = response.seq;
      pendingNewCount.value = 0;
      if (status.value) {
        status.value = { ...status.value, flowCount: response.total };
      }
      if (shouldRefreshDetail && selectedId.value !== null) {
        void refreshSelectedDetailSilently(selectedId.value);
      }
    } catch (caught) {
      consecutivePollErrors += 1;
      if (consecutivePollErrors >= 2) {
        pollError.value = `抓包轮询连接中断：${errorMessage(caught)}`;
      }
    } finally {
      pollInFlight = false;
    }
  }

  async function selectFlow(id: number): Promise<void> {
    selectedId.value = id;
    detail.value = null;
    detailError.value = "";
    detailLoading.value = true;
    try {
      detail.value = await api.captureDetail(id);
    } catch (caught) {
      detailError.value = errorMessage(caught);
    } finally {
      detailLoading.value = false;
    }
  }

  async function clearFlows(): Promise<void> {
    try {
      await api.captureClear();
      flows.value = [];
      selectedId.value = null;
      detail.value = null;
      detailError.value = "";
      pollSeq = null;
      if (status.value) status.value = { ...status.value, flowCount: 0 };
      options.notify("已清空抓包列表", "ok");
    } catch (caught) {
      options.notify(`清空失败：${errorMessage(caught)}`, "err", 5000);
    }
  }

  async function exportFlows(format: "har" | "json", ids?: number[]): Promise<void> {
    try {
      const res = await api.captureExport({
        format,
        redact: exportRedact.value,
        ids,
      });
      if (res.cancelled) return;
      const modeLabel = res.redacted ? "（已脱敏）" : "（原始）";
      options.notify(
        `已导出 ${res.count ?? 0} 条记录${modeLabel} → ${res.path ?? ""}`,
        "ok",
        6000,
      );
    } catch (caught) {
      options.notify(`导出失败：${errorMessage(caught)}`, "err", 7000);
    }
  }

  async function loadCert(regenerate = false): Promise<void> {
    certBusy.value = true;
    certMessage.value = "";
    try {
      caInfo.value = await api.captureCertInfo(regenerate);
      if (regenerate) {
        certMessage.value = "已重新生成 CA 证书，请重新推送或安装到设备。";
        options.notify("CA 证书已重新生成", "ok");
      }
    } catch (caught) {
      certMessage.value = errorMessage(caught);
      options.notify(`读取证书失败：${certMessage.value}`, "err", 6000);
    } finally {
      certBusy.value = false;
    }
  }

  async function pushCert(installSystem: boolean): Promise<void> {
    const serial = selectedSerial.value;
    if (!serial) {
      options.notify("请先选择一台在线 Android 设备", "err");
      return;
    }
    certBusy.value = true;
    certMessage.value = "";
    try {
      const res = await api.captureCertPush(serial, installSystem);
      certMessage.value = res.message;
      options.notify(res.message, res.ok ? "ok" : "err", 6500);
      await probeSelectedDevice();
    } catch (caught) {
      certMessage.value = errorMessage(caught);
      options.notify(`证书操作失败：${certMessage.value}`, "err", 7000);
    } finally {
      certBusy.value = false;
    }
  }

  async function cleanupDevice(serial?: string): Promise<void> {
    const target = serial || selectedSerial.value || dirtyDevices.value[0]?.serial;
    if (!target) {
      options.notify("当前没有需要恢复的设备", "muted");
      return;
    }
    busy.value = true;
    try {
      const res = await api.captureCleanupDevice(target);
      options.notify(res.message, res.ok ? "ok" : "err", 6000);
      await refreshStatus();
      if (target === selectedSerial.value) await probeSelectedDevice();
    } catch (caught) {
      options.notify(`恢复设备网络失败：${errorMessage(caught)}`, "err", 7000);
    } finally {
      busy.value = false;
    }
  }

  async function loadDiagLog(): Promise<void> {
    try {
      const res = await api.captureDiagLog();
      diagPath.value = res.path;
      diagContent.value = res.content;
    } catch (caught) {
      diagContent.value = errorMessage(caught);
    }
  }

  async function checkProjectHooks(projectPath: string): Promise<void> {
    if (!projectPath) {
      projectHooks.value = null;
      return;
    }
    try {
      projectHooks.value = await api.captureCheckProjectHooks(projectPath);
    } catch {
      projectHooks.value = null;
    }
  }

  async function activate(): Promise<void> {
    await Promise.all([refreshStatus(), loadDevices(), loadCert(false)]);
    if (running.value) await pollFlows(true);
  }

  onBeforeUnmount(stopPolling);

  return {
    mode,
    port,
    exportRedact,
    devices,
    onlineDevices,
    recentTcpDevices,
    connectingAddress,
    connectError,
    selectedSerial,
    devicesLoading,
    probe,
    probing,
    status,
    busy,
    error,
    flows,
    selectedId,
    selectedFlow,
    detail,
    detailLoading,
    detailError,
    paused,
    pendingNewCount,
    pollError,
    caInfo,
    certBusy,
    certMessage,
    diagPath,
    diagContent,
    projectHooks,
    running,
    dirtyDevices,
    hasDirty,
    applyPreferences,
    setMode,
    setPort,
    setExportRedact,
    refreshStatus,
    loadDevices,
    connectDevice,
    removeRecentTcpDevice,
    probeSelectedDevice,
    selectDevice,
    startCapture,
    stopCapture,
    toggleCapture,
    togglePaused,
    removeFlowLocal,
    pollFlows,
    selectFlow,
    clearFlows,
    exportFlows,
    loadCert,
    pushCert,
    cleanupDevice,
    loadDiagLog,
    checkProjectHooks,
    activate,
  };
}
