import { computed, onBeforeUnmount, readonly, ref } from "vue";

import { api } from "../api";
import type { UpdateStatus } from "../types/updater";

function blankStatus(currentVersion: string): UpdateStatus {
  return {
    stage: "idle",
    currentVersion,
    version: null,
    date: null,
    notes: null,
    downloadedBytes: 0,
    contentLength: null,
    error: null,
  };
}

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

function shouldPoll(stage: UpdateStatus["stage"]): boolean {
  return stage === "downloading" || stage === "installing";
}

/**
 * 应用更新状态机。
 *
 * 网络、下载和安装都在宿主 Rust 侧执行；本 composable 只负责驱动命令、
 * 在下载期间轮询进度，并把状态收敛成一个可供设置页渲染的快照。
 */
export function useUpdater(currentVersion: string) {
  const status = ref(blankStatus(currentVersion));
  let pollTimer: number | undefined;
  let pollInFlight = false;
  let disposed = false;
  let requestEpoch = 0;

  const busy = computed(
    () =>
      status.value.stage === "checking" ||
      status.value.stage === "downloading" ||
      status.value.stage === "installing",
  );

  const progressPercent = computed(() => {
    const total = status.value.contentLength;
    if (!total || total <= 0) return null;
    return Math.min(100, Math.round((status.value.downloadedBytes / total) * 100));
  });

  function stopPolling() {
    if (pollTimer !== undefined) {
      window.clearInterval(pollTimer);
      pollTimer = undefined;
    }
  }

  async function refreshStatus() {
    if (disposed || pollInFlight) return;
    pollInFlight = true;
    const epoch = requestEpoch;
    try {
      const next = await api.updaterStatus();
      if (disposed || epoch !== requestEpoch) return;
      status.value = next;
      if (shouldPoll(status.value.stage)) {
        if (pollTimer === undefined) startPolling();
      } else {
        stopPolling();
      }
    } catch (error) {
      if (disposed || epoch !== requestEpoch) return;
      stopPolling();
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    } finally {
      pollInFlight = false;
    }
  }

  function startPolling() {
    if (disposed) return;
    stopPolling();
    pollTimer = window.setInterval(() => void refreshStatus(), 250);
  }

  async function check() {
    stopPolling();
    const epoch = ++requestEpoch;
    status.value = {
      ...status.value,
      stage: "checking",
      version: null,
      date: null,
      notes: null,
      downloadedBytes: 0,
      contentLength: null,
      error: null,
    };
    try {
      const next = await api.updaterCheck();
      if (disposed || epoch !== requestEpoch) return;
      status.value = next;
    } catch (error) {
      if (disposed || epoch !== requestEpoch) return;
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  function deferCheck() {
    requestEpoch += 1;
    stopPolling();
    status.value = blankStatus(status.value.currentVersion);
  }

  async function download() {
    stopPolling();
    const epoch = ++requestEpoch;
    try {
      const next = await api.updaterDownload();
      if (disposed || epoch !== requestEpoch) return;
      status.value = next;
      if (shouldPoll(status.value.stage)) startPolling();
    } catch (error) {
      if (disposed || epoch !== requestEpoch) return;
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  async function cancel() {
    stopPolling();
    const epoch = ++requestEpoch;
    try {
      const next = await api.updaterCancel();
      if (disposed || epoch !== requestEpoch) return;
      status.value = next;
    } catch (error) {
      if (disposed || epoch !== requestEpoch) return;
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  async function install() {
    stopPolling();
    const epoch = ++requestEpoch;
    status.value = {
      ...status.value,
      stage: "installing",
      error: null,
    };
    try {
      const next = await api.updaterInstall();
      if (disposed || epoch !== requestEpoch) return;
      status.value = next;
    } catch (error) {
      if (disposed || epoch !== requestEpoch) return;
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  onBeforeUnmount(() => {
    disposed = true;
    stopPolling();
  });

  return {
    status: readonly(status),
    busy,
    progressPercent,
    check,
    download,
    cancel,
    install,
    refreshStatus,
    deferCheck,
  };
}
