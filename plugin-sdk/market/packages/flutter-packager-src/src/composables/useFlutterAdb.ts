import { computed, onBeforeUnmount, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import {
  adbEndpointHost,
  findConnectedNetworkDevice,
  findMdnsConnectEndpoint,
} from "../lib/adb";
import type {
  AdbActionResponse,
  AdbMdnsService,
  AdbQrPairingSession,
  AdbStatusResponse,
  FlutterProject,
} from "../types";

type NoticeTone = "ok" | "err" | "muted";
export type AdbBusyAction =
  | ""
  | "refresh"
  | "pair"
  | "connect"
  | "disconnect"
  | "restart"
  | "tcpip"
  | "qr_start"
  | "qr_pair";

export type AdbQrState =
  | "idle"
  | "waiting"
  | "pairing"
  | "paired"
  | "expired"
  | "error";

export interface AdbPairRequest {
  host: string;
  pairingPort: number;
  pairingCode: string;
}

interface Options {
  getProject: () => FlutterProject | null;
  notify: (message: string, tone?: NoticeTone, timeout?: number) => void;
  onDevicesChanged: (preferredDeviceId?: string) => Promise<void> | void;
}

export function useFlutterAdb(options: Options) {
  const status = shallowRef<AdbStatusResponse | null>(null);
  const busyAction = shallowRef<AdbBusyAction>("");
  const error = shallowRef("");
  const message = shallowRef("");
  const output = shallowRef("");
  const busy = computed(() => Boolean(busyAction.value));
  const qrSession = shallowRef<AdbQrPairingSession | null>(null);
  const qrState = shallowRef<AdbQrState>("idle");
  const qrService = shallowRef<AdbMdnsService | null>(null);
  let qrPollTimer: number | undefined;
  let qrPolling = false;

  async function refresh(silent = false) {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return status.value;
    busyAction.value = "refresh";
    try {
      const next = await api.adbStatus(project.path);
      applyStatus(next);
      if (!next.available) {
        const detail = next.error || "未找到可用的 adb";
        error.value = detail;
        if (!silent) options.notify(detail, "err", 8000);
      } else {
        error.value = next.error || "";
        const connected = next.devices.filter((device) => device.state === "device").length;
        message.value = connected
          ? `ADB 已就绪，${connected} 台设备在线`
          : "ADB 已就绪，等待无线设备连接";
      }
      return next;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      if (!silent) options.notify(`读取 ADB 状态失败：${detail}`, "err", 8000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function pair(request: AdbPairRequest) {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return null;
    busyAction.value = "pair";
    error.value = "";
    output.value = "";
    try {
      const paired = await api.adbPair({
        projectPath: project.path,
        host: request.host.trim(),
        pairingPort: request.pairingPort,
        pairingCode: request.pairingCode.trim(),
      });
      applyAction(paired);
      message.value = paired.message;

      const endpoint = await discoverAfterPair(project.path, request.host);
      if (endpoint) {
        const connected = await api.adbConnect(project.path, endpoint);
        applyAction(connected);
        output.value = [paired.output, connected.output].filter(Boolean).join("\n");
        message.value = `配对并连接成功 · ${endpoint}`;
        await options.onDevicesChanged(endpoint);
        options.notify(`无线调试已连接：${endpoint}`, "ok", 6000);
        return connected;
      }

      message.value =
        "配对成功，但 ADB 没有广播连接端口。请在手机“无线调试”主页查看 IP 地址和端口，并填写到连接地址。";
      output.value = paired.output;
      await options.onDevicesChanged();
      options.notify("设备已配对；请补填无线调试连接端口", "muted", 8000);
      return paired;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      message.value = "";
      options.notify(`ADB 配对失败：${detail}`, "err", 9000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function startQrPairing() {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return null;
    await cancelQrPairing();
    busyAction.value = "qr_start";
    error.value = "";
    output.value = "";
    try {
      const session = await api.adbQrStart(project.path);
      qrSession.value = session;
      qrService.value = null;
      qrState.value = "waiting";
      message.value =
        "二维码已生成。请在手机“无线调试”中选择“使用二维码配对设备”并扫描。";
      startQrPolling(project.path, session.sessionId);
      options.notify("ADB 扫码配对二维码已生成", "ok", 4000);
      return session;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      qrState.value = "error";
      options.notify(`生成 ADB 配对二维码失败：${detail}`, "err", 9000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function cancelQrPairing() {
    stopQrPolling();
    const session = qrSession.value;
    const hadQrState = qrState.value !== "idle";
    qrSession.value = null;
    qrService.value = null;
    qrState.value = "idle";
    if (hadQrState) {
      error.value = "";
      message.value = "";
      output.value = "";
    }
    if (session) {
      await api.adbQrCancel(session.sessionId).catch(() => undefined);
    }
  }

  function startQrPolling(projectPath: string, sessionId: string) {
    stopQrPolling();
    qrPollTimer = window.setInterval(() => {
      void pollQrPairing(projectPath, sessionId);
    }, 1000);
    void pollQrPairing(projectPath, sessionId);
  }

  function stopQrPolling() {
    if (qrPollTimer) {
      window.clearInterval(qrPollTimer);
      qrPollTimer = undefined;
    }
    qrPolling = false;
  }

  async function pollQrPairing(projectPath: string, sessionId: string) {
    if (qrPolling || qrState.value !== "waiting") return;
    if (qrSession.value?.sessionId !== sessionId) return;
    qrPolling = true;
    try {
      const poll = await api.adbQrPoll(projectPath, sessionId);
      if (qrSession.value?.sessionId !== sessionId) return;
      if (poll.state === "expired") {
        stopQrPolling();
        qrState.value = "expired";
        message.value = "二维码已过期，请重新生成后再扫描。";
        return;
      }
      if (poll.state !== "found" || !poll.service) return;

      stopQrPolling();
      qrService.value = poll.service;
      qrState.value = "pairing";
      busyAction.value = "qr_pair";
      message.value = "已发现手机配对服务，正在完成 ADB 扫码配对…";
      try {
        const paired = await api.adbQrPair(
          projectPath,
          sessionId,
          poll.service.address,
        );
        applyAction(paired);
        const endpoint = await discoverAfterPair(
          projectPath,
          adbEndpointHost(poll.service.address),
        );
        let combinedOutput = paired.output;
        if (endpoint) {
          const connected = await api.adbConnect(projectPath, endpoint);
          applyAction(connected);
          combinedOutput = [paired.output, connected.output]
            .filter(Boolean)
            .join("\n");
        }
        qrState.value = "paired";
        message.value = endpoint
          ? `扫码配对并连接成功 · ${endpoint}`
          : "扫码配对成功，正在等待无线调试连接端口。";
        output.value = combinedOutput;
        await options.onDevicesChanged(endpoint || undefined);
        options.notify(message.value, "ok", 7000);
      } finally {
        busyAction.value = "";
      }
    } catch (cause) {
      stopQrPolling();
      const detail = errorMessage(cause);
      qrState.value = "error";
      error.value = detail;
      message.value = "";
      options.notify(`ADB 扫码配对失败：${detail}`, "err", 9000);
    } finally {
      qrPolling = false;
      if (busyAction.value === "qr_pair") busyAction.value = "";
    }
  }

  async function connect(address: string) {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return null;
    busyAction.value = "connect";
    error.value = "";
    try {
      const result = await api.adbConnect(project.path, address.trim());
      applyAction(result);
      await options.onDevicesChanged(address.trim());
      options.notify(`无线调试已连接：${address.trim()}`, "ok", 6000);
      return result;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      options.notify(`ADB 连接失败：${detail}`, "err", 9000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function disconnect(address: string) {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return null;
    busyAction.value = "disconnect";
    error.value = "";
    try {
      const result = await api.adbDisconnect(project.path, address.trim());
      applyAction(result);
      await options.onDevicesChanged();
      options.notify(`已断开无线调试：${address.trim()}`, "ok");
      return result;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      options.notify(`断开 ADB 连接失败：${detail}`, "err", 8000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function restart() {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return null;
    busyAction.value = "restart";
    error.value = "";
    try {
      const result = await api.adbRestart(project.path);
      applyAction(result);
      options.notify("ADB 服务已重启", "ok");
      return result;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      options.notify(`重启 ADB 服务失败：${detail}`, "err", 8000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function enableTcpip(serial: string, port: number) {
    const project = options.getProject();
    if (!project || project.kind === "workspace" || busy.value) return null;
    busyAction.value = "tcpip";
    error.value = "";
    try {
      const result = await api.adbTcpip(project.path, serial, port);
      applyAction(result);
      options.notify(result.message, "ok", 7000);
      return result;
    } catch (cause) {
      const detail = errorMessage(cause);
      error.value = detail;
      options.notify(`启用 ADB TCP/IP 失败：${detail}`, "err", 8000);
      return null;
    } finally {
      busyAction.value = "";
    }
  }

  async function discoverAfterPair(projectPath: string, host: string): Promise<string> {
    for (let attempt = 0; attempt < 6; attempt += 1) {
      const current = status.value;
      const connected = current ? findConnectedNetworkDevice(current.devices, host) : null;
      if (connected) return connected.serial;
      const endpoint = current ? findMdnsConnectEndpoint(current.mdnsServices, host) : "";
      if (endpoint) return endpoint;
      await delay(attempt === 0 ? 250 : 500);
      const next = await api.adbStatus(projectPath);
      applyStatus(next);
    }
    return "";
  }

  function applyStatus(next: AdbStatusResponse) {
    status.value = next;
  }

  function applyAction(result: AdbActionResponse) {
    status.value = result.status;
    message.value = result.message;
    output.value = result.output;
    error.value = result.status.error || "";
  }

  onBeforeUnmount(() => {
    stopQrPolling();
    const session = qrSession.value;
    if (session) {
      void api.adbQrCancel(session.sessionId).catch(() => undefined);
    }
  });

  return {
    status,
    busy,
    busyAction,
    error,
    message,
    output,
    qrSession,
    qrState,
    qrService,
    refresh,
    pair,
    startQrPairing,
    cancelQrPairing,
    connect,
    disconnect,
    restart,
    enableTcpip,
  };
}

function delay(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}