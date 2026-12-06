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
    if (pollInFlight) return;
    pollInFlight = true;
    try {
      status.value = await api.updaterStatus();
      if (shouldPoll(status.value.stage)) {
        if (pollTimer === undefined) startPolling();
      } else {
        stopPolling();
      }
    } catch (error) {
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
    stopPolling();
    pollTimer = window.setInterval(() => void refreshStatus(), 250);
  }

  async function check() {
    stopPolling();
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
      status.value = await api.updaterCheck();
    } catch (error) {
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  function deferCheck() {
    stopPolling();
    status.value = blankStatus(status.value.currentVersion);
  }

  async function download() {
    stopPolling();
    try {
      status.value = await api.updaterDownload();
      if (shouldPoll(status.value.stage)) startPolling();
    } catch (error) {
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  async function cancel() {
    stopPolling();
    try {
      status.value = await api.updaterCancel();
    } catch (error) {
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  async function install() {
    stopPolling();
    status.value = {
      ...status.value,
      stage: "installing",
      error: null,
    };
    try {
      status.value = await api.updaterInstall();
    } catch (error) {
      status.value = {
        ...status.value,
        stage: "error",
        error: errorText(error),
      };
    }
  }

  onBeforeUnmount(stopPolling);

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
