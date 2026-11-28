import { computed, onBeforeUnmount, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import type {
  NetworkProfileResponse,
  NetworkRequest,
  NetworkRequestDetail,
  SessionSnapshot,
} from "../types";

type NoticeTone = "ok" | "err" | "muted";

interface Options {
  getSession: () => SessionSnapshot | null;
  notify: (message: string, tone?: NoticeTone, timeout?: number) => void;
}

function friendlyNetworkError(error: unknown): string {
  const message = errorMessage(error);
  if (/method not found|not available|unsupported/i.test(message)) {
    return "当前会话不支持 dart:io HTTP profiling；请使用 Debug 模式，并确认请求由 Dart HttpClient 发出。";
  }
  return message;
}

export function useFlutterNetwork(options: Options) {
  const requests = shallowRef<NetworkRequest[]>([]);
  const selectedId = shallowRef("");
  const detail = shallowRef<NetworkRequestDetail | null>(null);
  const loading = shallowRef(false);
  const detailLoading = shallowRef(false);
  const detailTruncated = shallowRef(false);
  const error = shallowRef("");
  const detailError = shallowRef("");
  const recording = shallowRef(false);
  const profileTimestamp = shallowRef(0);
  const sessionId = shallowRef("");
  let pollTimer: number | undefined;
  let requestInFlight = false;

  const selectedRequest = computed(
    () => requests.value.find((request) => request.id === selectedId.value) ?? null,
  );

  function stopPolling() {
    if (pollTimer) window.clearInterval(pollTimer);
    pollTimer = undefined;
    recording.value = false;
  }

  function reset() {
    stopPolling();
    requests.value = [];
    selectedId.value = "";
    detail.value = null;
    detailTruncated.value = false;
    error.value = "";
    detailError.value = "";
    profileTimestamp.value = 0;
    sessionId.value = "";
  }

  function mergeProfile(response: NetworkProfileResponse) {
    const merged = new Map(requests.value.map((request) => [request.id, request]));
    for (const request of response.profile.requests) merged.set(request.id, request);
    requests.value = [...merged.values()].sort((left, right) => right.startTime - left.startTime);
    profileTimestamp.value = Math.max(profileTimestamp.value, response.profile.timestamp);
    recording.value = response.recording;
  }

  async function refresh(full = false): Promise<void> {
    const session = options.getSession();
    if (!session || requestInFlight) return;
    if (session.mode !== "debug") {
      stopPolling();
      error.value = "网络面板仅支持 Debug 会话。";
      requests.value = [];
      selectedId.value = "";
      detail.value = null;
      detailTruncated.value = false;
      return;
    }
    if (sessionId.value !== session.sessionId) {
      reset();
      sessionId.value = session.sessionId;
    }
    requestInFlight = true;
    loading.value = requests.value.length === 0;
    try {
      const response = await api.sessionNetworkProfile(
        session.sessionId,
        full || !profileTimestamp.value ? undefined : profileTimestamp.value,
      );
      mergeProfile(response);
      error.value = "";
      startPolling();
    } catch (caught) {
      stopPolling();
      error.value = friendlyNetworkError(caught);
    } finally {
      loading.value = false;
      requestInFlight = false;
    }
  }

  function startPolling() {
    recording.value = true;
    if (pollTimer) return;
    pollTimer = window.setInterval(() => void refresh(), 1400);
  }

  async function start(): Promise<void> {
    const session = options.getSession();
    if (!session) return;
    if (sessionId.value !== session.sessionId) {
      reset();
      sessionId.value = session.sessionId;
    }
    await refresh(true);
    if (!error.value) startPolling();
  }

  function stop(): void {
    stopPolling();
  }

  async function selectRequest(id: string): Promise<void> {
    const session = options.getSession();
    if (!session) return;
    selectedId.value = id;
    detail.value = null;
    detailTruncated.value = false;
    detailLoading.value = true;
    detailError.value = "";
    try {
      const response = await api.sessionNetworkRequestDetail(session.sessionId, id);
      detail.value = response.detail;
      detailTruncated.value = response.truncated;
    } catch (caught) {
      detailError.value = friendlyNetworkError(caught);
    } finally {
      detailLoading.value = false;
    }
  }

  async function clear(): Promise<void> {
    const session = options.getSession();
    if (!session) return;
    try {
      await api.sessionNetworkClear(session.sessionId);
      requests.value = [];
      selectedId.value = "";
      detail.value = null;
      detailTruncated.value = false;
      profileTimestamp.value = 0;
      error.value = "";
      detailError.value = "";
      options.notify("已清空当前会话的网络请求记录", "ok");
    } catch (caught) {
      const message = friendlyNetworkError(caught);
      error.value = message;
      options.notify(`清空网络记录失败：${message}`, "err", 7000);
    }
  }

  onBeforeUnmount(stop);

  return {
    requests,
    selectedId,
    selectedRequest,
    detail,
    loading,
    detailLoading,
    detailTruncated,
    error,
    detailError,
    recording,
    refresh,
    start,
    stop,
    selectRequest,
    clear,
    reset,
  };
}
