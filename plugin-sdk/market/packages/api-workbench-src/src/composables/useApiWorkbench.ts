import { computed, ref, watch } from "vue";
import { api } from "../api";
import type {
  ApiRequest,
  ApiResponse,
  Environment,
  HistoryEntry,
  RequestTab,
  ResponseTab,
  WorkbenchStore,
} from "../types";
import { parseCurl, toCurl } from "../lib/curl";
import {
  buildRequestUrl,
  environmentMap,
  formatBytes,
  formatDuration,
  prettyJson,
  resolveRequest,
  statusTone,
} from "../lib/http";
import { cloneResponse, snapshotResponse } from "../lib/history";
import { describeRequestFailure, type RequestFailure } from "../lib/requestError";
import {
  cloneHistoryEntry,
  cloneRequest,
  createId,
  defaultStore,
  newEnvironment,
  newRequest,
  newRow,
  normalizeStore,
  requestName,
} from "../lib/model";

type NoticeTone = "ok" | "err" | "muted";

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function useApiWorkbench() {
  const current = ref<ApiRequest>(newRequest());
  const savedRequests = ref<ApiRequest[]>([]);
  const history = ref<HistoryEntry[]>([]);
  const environments = ref<Environment[]>([newEnvironment()]);
  const activeEnvironmentId = ref("");
  const response = ref<ApiResponse | null>(null);
  const requestFailure = ref<RequestFailure | null>(null);
  const sending = ref(false);
  const loading = ref(false);
  const requestTab = ref<RequestTab>("params");
  const responseTab = ref<ResponseTab>("pretty");
  const importOpen = ref(false);
  const environmentOpen = ref(false);
  const curlInput = ref("");
  const notice = ref("");
  const noticeTone = ref<NoticeTone>("muted");
  let noticeTimer: number | undefined;
  let persistTimer: number | undefined;
  let hydrating = true;

  const activeEnvironment = computed(
    () => environments.value.find((environment) => environment.id === activeEnvironmentId.value) ?? null,
  );
  const variables = computed(() => environmentMap(activeEnvironment.value ?? undefined));
  const prettyBody = computed(() => {
    if (!response.value?.bodyText) return "";
    if (response.value.contentType.includes("json")) return prettyJson(response.value.bodyText);
    return response.value.bodyText;
  });
  const rawBody = computed(() => response.value?.bodyText ?? "");
  const responseHeadersText = computed(() =>
    response.value
      ? response.value.headers.map((header) => `${header.name}: ${header.value}`).join("\n")
      : "",
  );
  const responseSize = computed(() => formatBytes(response.value?.bodyBytes ?? 0));
  const currentTone = computed(() => {
    if (!response.value) return "muted";
    return statusTone(response.value.status);
  });
  const urlError = computed(() => {
    if (!current.value.url.trim()) return "";
    try {
      buildRequestUrl(current.value, variables.value);
      return "";
    } catch (error) {
      return describeRequestFailure(error, current.value.timeoutMs).title;
    }
  });
  const canSend = computed(
    () => !sending.value && Boolean(current.value.url.trim()) && !urlError.value,
  );
  const bodyAllowed = computed(() => !["GET", "HEAD"].includes(current.value.method));
  const resolvedUrl = computed(() => {
    try {
      return buildRequestUrl(current.value, variables.value);
    } catch {
      return "";
    }
  });
  const isLoadingOrSending = computed(() => sending.value || loading.value);

  function showNotice(message: string, tone: NoticeTone = "muted", timeout = 3600) {
    notice.value = message;
    noticeTone.value = tone;
    if (noticeTimer) window.clearTimeout(noticeTimer);
    noticeTimer = window.setTimeout(() => {
      notice.value = "";
    }, timeout);
  }

  function schedulePersist() {
    if (hydrating) return;
    if (persistTimer) window.clearTimeout(persistTimer);
    persistTimer = window.setTimeout(() => void persist(), 500);
  }

  async function persist() {
    const data: WorkbenchStore = {
      version: 1,
      current: cloneRequest(current.value),
      savedRequests: savedRequests.value.map(cloneRequest),
      history: history.value.slice(0, 50).map(cloneHistoryEntry),
      environments: environments.value,
      activeEnvironmentId: activeEnvironmentId.value,
    };
    try {
      await api.saveStore(data);
    } catch {
      showNotice("工作台数据未能保存", "err");
    }
  }

  async function hydrate() {
    loading.value = true;
    hydrating = true;
    try {
      const stored = await api.loadStore<WorkbenchStore>();
      const normalized = normalizeStore(stored);
      current.value = normalized.current;
      savedRequests.value = normalized.savedRequests;
      history.value = normalized.history;
      environments.value = normalized.environments;
      activeEnvironmentId.value = normalized.activeEnvironmentId;
    } catch {
      const fallback = defaultStore();
      current.value = fallback.current;
      savedRequests.value = fallback.savedRequests;
      history.value = fallback.history;
      environments.value = fallback.environments;
      activeEnvironmentId.value = fallback.activeEnvironmentId;
    } finally {
      hydrating = false;
      loading.value = false;
    }
  }

  watch([current, savedRequests, history, environments, activeEnvironmentId], schedulePersist, {
    deep: true,
  });

  function addRow(kind: "params" | "headers" | "form") {
    if (kind === "params") current.value.params.push(newRow());
    else if (kind === "headers") current.value.headers.push(newRow());
    else current.value.body.form.push(newRow());
  }

  function removeRow(kind: "params" | "headers" | "form", id: string) {
    if (kind === "params") {
      current.value.params = current.value.params.filter((row) => row.id !== id);
      if (!current.value.params.length) addRow("params");
    } else if (kind === "headers") {
      current.value.headers = current.value.headers.filter((row) => row.id !== id);
      if (!current.value.headers.length) addRow("headers");
    } else {
      current.value.body.form = current.value.body.form.filter((row) => row.id !== id);
      if (!current.value.body.form.length) addRow("form");
    }
  }

  function resetCurrent() {
    current.value = newRequest();
    response.value = null;
    requestFailure.value = null;
    requestTab.value = "params";
  }

  function loadRequest(request: ApiRequest, responseSnapshot: ApiResponse | null = null) {
    current.value = cloneRequest(request);
    response.value = responseSnapshot ? cloneResponse(responseSnapshot) : null;
    requestFailure.value = null;
    requestTab.value = "params";
    responseTab.value =
      responseSnapshot?.contentType.includes("json") === false ? "raw" : "pretty";
  }

  function loadHistory(entry: HistoryEntry) {
    loadRequest(entry.request, entry.response ?? null);
    if (!entry.response) {
      showNotice("该历史记录来自旧版本，仅恢复了请求；重新发送后会保存响应", "muted", 5200);
    }
  }

  function saveRequest() {
    const name = current.value.name.trim() || requestName(current.value);
    current.value.name = name;
    const index = savedRequests.value.findIndex((item) => item.id === current.value.id);
    if (index >= 0) savedRequests.value[index] = cloneRequest(current.value);
    else savedRequests.value.unshift(cloneRequest(current.value));
    showNotice(index >= 0 ? "请求已更新" : "请求已保存", "ok");
  }

  function saveAsCopy() {
    const copy = cloneRequest(current.value);
    copy.id = createId("req");
    copy.name = `${requestName(current.value)} 副本`;
    current.value = copy;
    savedRequests.value.unshift(cloneRequest(copy));
    showNotice("已保存为新请求", "ok");
  }

  function deleteSaved(id: string) {
    savedRequests.value = savedRequests.value.filter((request) => request.id !== id);
  }

  function clearHistory() {
    history.value = [];
    showNotice("请求历史已清空", "muted");
  }

  async function send() {
    if (!canSend.value) return;
    sending.value = true;
    response.value = null;
    requestFailure.value = null;
    try {
      buildRequestUrl(current.value, variables.value);
      const result = await api.sendRequest(current.value, variables.value);
      response.value = result;
      requestFailure.value = null;
      const entry: HistoryEntry = {
        id: createId("history"),
        request: cloneRequest(current.value),
        sentAt: Date.now(),
        status: result.status,
        elapsedMs: result.elapsedMs,
        response: snapshotResponse(result),
      };
      history.value.unshift(entry);
      history.value = history.value.slice(0, 50);
      responseTab.value = result.contentType.includes("json") ? "pretty" : "raw";
      showNotice(`${result.status} ${result.statusText} · ${formatDuration(result.elapsedMs)}`, "ok", 2600);
    } catch (error) {
      const failure = describeRequestFailure(error, current.value.timeoutMs);
      requestFailure.value = failure;
      showNotice(failure.title, "err", 6000);
    } finally {
      sending.value = false;
    }
  }

  function createEnvironment() {
    const environment = newEnvironment(`环境 ${environments.value.length + 1}`);
    environments.value.push(environment);
    activeEnvironmentId.value = environment.id;
  }

  function deleteEnvironment(id: string) {
    if (environments.value.length <= 1) {
      showNotice("至少保留一个环境", "muted");
      return;
    }
    environments.value = environments.value.filter((environment) => environment.id !== id);
    if (activeEnvironmentId.value === id) activeEnvironmentId.value = environments.value[0].id;
  }

  function addVariable() {
    activeEnvironment.value?.variables.push(newRow());
  }

  function removeVariable(id: string) {
    if (!activeEnvironment.value) return;
    activeEnvironment.value.variables = activeEnvironment.value.variables.filter(
      (row) => row.id !== id,
    );
    if (!activeEnvironment.value.variables.length) activeEnvironment.value.variables.push(newRow());
  }

  function importCurl() {
    if (!curlInput.value.trim()) {
      showNotice("请粘贴 cURL 命令", "err");
      return;
    }
    try {
      const request = parseCurl(curlInput.value);
      loadRequest(request);
      importOpen.value = false;
      curlInput.value = "";
      showNotice("已导入 cURL 请求", "ok");
    } catch (error) {
      showNotice(`导入失败：${errorMessage(error)}`, "err", 5000);
    }
  }

  async function copyCurl() {
    try {
      const resolved = resolveRequest(current.value, variables.value);
      await api.copyText(toCurl(resolved));
      showNotice("cURL 已复制", "ok");
    } catch (error) {
      showNotice(`复制失败：${errorMessage(error)}`, "err");
    }
  }

  async function copyResponse() {
    if (!response.value) return;
    try {
      const text =
        responseTab.value === "headers"
          ? responseHeadersText.value
          : responseTab.value === "pretty"
            ? prettyBody.value
            : rawBody.value || response.value.bodyBase64 || "";
      await api.copyText(text);
      showNotice("响应内容已复制", "ok");
    } catch (error) {
      showNotice(`复制失败：${errorMessage(error)}`, "err");
    }
  }

  function applyAction(featureId: string) {
    if (featureId === "new-request") resetCurrent();
    else if (featureId === "import-curl") importOpen.value = true;
  }

  return {
    current,
    savedRequests,
    history,
    environments,
    activeEnvironmentId,
    activeEnvironment,
    variables,
    response,
    requestFailure,
    prettyBody,
    rawBody,
    responseHeadersText,
    responseSize,
    currentTone,
    sending,
    loading,
    requestTab,
    responseTab,
    importOpen,
    environmentOpen,
    curlInput,
    notice,
    noticeTone,
    canSend,
    urlError,
    bodyAllowed,
    resolvedUrl,
    isLoadingOrSending,
    hydrate,
    addRow,
    removeRow,
    resetCurrent,
    loadRequest,
    loadHistory,
    saveRequest,
    saveAsCopy,
    deleteSaved,
    clearHistory,
    send,
    createEnvironment,
    deleteEnvironment,
    addVariable,
    removeVariable,
    importCurl,
    copyCurl,
    copyResponse,
    applyAction,
  };
}
