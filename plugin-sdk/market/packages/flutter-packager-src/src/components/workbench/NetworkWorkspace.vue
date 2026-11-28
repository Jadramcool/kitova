<script setup lang="ts">
import { computed, shallowRef } from "vue";
import NetworkBodyViewer from "./NetworkBodyViewer.vue";
import {
  decodeNetworkBody,
  parseQueryParameters,
  type NetworkKeyValue,
} from "../../lib/networkFormatting";
import { formatBytes } from "../../lib/presentation";
import type {
  NetworkRequest,
  NetworkRequestData,
  NetworkRequestDetail,
} from "../../types";

const props = defineProps<{
  requests: NetworkRequest[];
  selectedId: string;
  detail: NetworkRequestDetail | null;
  loading: boolean;
  detailLoading: boolean;
  detailTruncated: boolean;
  error: string;
  detailError: string;
  recording: boolean;
}>();

const emit = defineEmits<{
  refresh: [];
  clear: [];
  startNetwork: [];
  stopNetwork: [];
  select: [id: string];
  copyText: [text: string, label: string];
}>();

const search = shallowRef("");
const methodFilter = shallowRef("ALL");
const stateFilter = shallowRef<"all" | "2xx" | "3xx" | "4xx" | "5xx" | "pending" | "failure" | "other">(
  "all",
);
const detailTab = shallowRef<"headers" | "parameters" | "response">("parameters");
const detailTabs = [
  { id: "headers", label: "请求头" },
  { id: "parameters", label: "参数" },
  { id: "response", label: "响应" },
] as const;

const methods = computed(() => {
  const values = new Set(props.requests.map((request) => request.method.toLocaleUpperCase()));
  return [...values].sort();
});

const filteredRequests = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  return props.requests.filter((request) => {
    if (methodFilter.value !== "ALL" && request.method.toLocaleUpperCase() !== methodFilter.value) {
      return false;
    }
    const status = request.response?.statusCode ?? null;
    if (stateFilter.value !== "all" && requestStatusCategory(request) !== stateFilter.value) {
      return false;
    }
    if (!query) return true;
    return [
      request.method,
      request.uri,
      String(status ?? ""),
      request.response?.reasonPhrase ?? "",
    ]
      .join(" ")
      .toLocaleLowerCase()
      .includes(query);
  });
});

const selectedRequest = computed(
  () => props.requests.find((request) => request.id === props.selectedId) ?? null,
);
const detailRequest = computed(() => props.detail ?? selectedRequest.value);
const selectedStatus = computed(() => detailRequest.value?.response?.statusCode ?? null);
const selectedDuration = computed(() =>
  formatDuration(detailRequest.value?.startTime, detailRequest.value?.endTime),
);
const selectedStartedAt = computed(() =>
  formatStartTime(detailRequest.value?.startTime),
);
const requestHeaders = computed(() => headerEntries(detailRequest.value?.request));
const responseHeaders = computed(() => headerEntries(detailRequest.value?.response));
const queryParameters = computed<NetworkKeyValue[]>(() =>
  parseQueryParameters(detailRequest.value?.uri ?? ""),
);
const requestBody = computed(() => decodeNetworkBody(props.detail?.requestBody));
const responseBody = computed(() => decodeNetworkBody(props.detail?.responseBody));
const requestContentType = computed(() => headerValue(detailRequest.value?.request, "content-type"));
const responseContentType = computed(() =>
  headerValue(detailRequest.value?.response, "content-type"),
);

function formatDuration(startTime?: number, endTime?: number | null): string {
  if (!startTime || !endTime) return "进行中";
  const milliseconds = Math.max(0, (endTime - startTime) / 1000);
  if (milliseconds < 1) return `${milliseconds.toFixed(2)} ms`;
  if (milliseconds < 1000) return `${milliseconds.toFixed(milliseconds < 10 ? 1 : 0)} ms`;
  return `${(milliseconds / 1000).toFixed(2)} s`;
}

function formatStartTime(startTime?: number): string {
  if (!startTime) return "—";
  return new Date(startTime / 1000).toLocaleTimeString();
}

function statusTone(status: number | null): string {
  if (status === null) return "pending";
  if (status >= 500) return "error";
  if (status >= 400) return "warning";
  if (status >= 300) return "redirect";
  if (status >= 200) return "success";
  return "pending";
}

function requestStatusCategory(
  request: NetworkRequest,
): "2xx" | "3xx" | "4xx" | "5xx" | "pending" | "failure" | "other" {
  if (request.request?.error || request.response?.error) return "failure";
  const status = request.response?.statusCode ?? null;
  if (status === null) return "pending";
  if (status >= 200 && status < 600) {
    return `${Math.floor(status / 100)}xx` as "2xx" | "3xx" | "4xx" | "5xx";
  }
  return "other";
}

function requestPath(uri: string): string {
  try {
    const parsed = new URL(uri);
    return `${parsed.pathname}${parsed.search}` || "/";
  } catch {
    return uri;
  }
}

function requestHost(uri: string): string {
  try {
    return new URL(uri).host;
  } catch {
    return "";
  }
}

function headerEntries(data?: NetworkRequestData | null): Array<[string, string]> {
  if (!data?.headers) return [];
  return Object.entries(data.headers)
    .map(([name, value]) => [name, formatHeaderValue(value)] as [string, string])
    .sort(([left], [right]) => left.localeCompare(right));
}

function formatHeaderValue(value: unknown): string {
  if (Array.isArray(value)) return value.map(String).join(", ");
  if (value === null || value === undefined) return "";
  if (typeof value === "object") return JSON.stringify(value);
  return String(value);
}

function headerValue(data: NetworkRequestData | null | undefined, name: string): string {
  const entry = headerEntries(data).find(([key]) => key.toLocaleLowerCase() === name);
  return entry?.[1]?.split(";")[0]?.trim().toLocaleLowerCase() ?? "";
}

function selectRequest(id: string): void {
  detailTab.value = "parameters";
  emit("select", id);
}

function copyUrl(): void {
  const request = detailRequest.value;
  if (request) emit("copyText", request.uri, "已复制请求 URL");
}

function copyAsCurl(): void {
  const request = detailRequest.value;
  if (!request) return;
  const parts = [`curl -X ${request.method} '${escapeSingleQuote(request.uri)}'`];
  for (const [name, value] of requestHeaders.value) {
    parts.push(`  -H '${escapeSingleQuote(name)}: ${escapeSingleQuote(value)}'`);
  }
  if (requestBody.value.text && !requestBody.value.binary) {
    parts.push(`  --data-raw '${escapeSingleQuote(requestBody.value.text)}'`);
  }
  emit("copyText", parts.join(" \\\n"), "已复制 cURL");
}

function toggleNetworkPolling(): void {
  if (props.recording) emit("stopNetwork");
  else emit("startNetwork");
}

function escapeSingleQuote(value: string): string {
  return value.replaceAll("'", "'\\''");
}
</script>

<template>
  <section class="network-workspace">
    <section class="request-panel">
      <header class="network-toolbar">
        <div>
          <strong>网络请求</strong>
          <span class="recording-state" :class="{ active: recording }">
            <i aria-hidden="true" />
            {{ recording ? "实时记录" : "已暂停刷新" }}
          </span>
          <span>{{ requests.length }} 条</span>
        </div>
        <button type="button" :disabled="loading" @click="emit('refresh')">
          {{ loading ? "读取中" : "刷新" }}
        </button>
        <button
          type="button"
          :title="recording ? '暂停自动刷新' : '继续自动刷新'"
          @click="toggleNetworkPolling"
        >
          {{ recording ? "暂停" : "继续" }}
        </button>
        <button type="button" :disabled="!requests.length" @click="emit('clear')">清空</button>
      </header>

      <div class="network-filters">
        <input v-model="search" type="search" placeholder="搜索 URL、方法或状态码" />
        <select v-model="methodFilter" aria-label="HTTP 方法筛选">
          <option value="ALL">全部方法</option>
          <option v-for="method in methods" :key="method" :value="method">{{ method }}</option>
        </select>
        <select v-model="stateFilter" aria-label="请求状态筛选">
          <option value="all">全部状态</option>
          <option value="2xx">2xx</option>
          <option value="3xx">3xx</option>
          <option value="4xx">4xx</option>
          <option value="5xx">5xx</option>
          <option value="pending">进行中</option>
          <option value="failure">失败</option>
          <option value="other">其他</option>
        </select>
      </div>

      <div v-if="error" class="network-error">
        <strong>无法读取网络请求</strong>
        <p>{{ error }}</p>
        <button type="button" @click="emit('refresh')">重试</button>
      </div>

      <div v-else-if="loading && !requests.length" class="network-empty">
        <span class="loading-ring" aria-hidden="true" />
        <strong>正在连接 HTTP profiler</strong>
        <p>首次打开会为当前 Debug isolate 启用 `dart:io` HTTP 请求记录。</p>
      </div>

      <div v-else-if="!filteredRequests.length" class="network-empty">
        <span aria-hidden="true">NET</span>
        <strong>{{ requests.length ? "没有匹配的请求" : "等待网络请求" }}</strong>
        <p>
          {{
            requests.length
              ? "调整搜索、方法或状态筛选。"
              : "操作应用中由 Dart HttpClient 发出的请求后，这里会自动出现记录。"
          }}
        </p>
      </div>

      <div v-else class="request-list" role="list">
        <button
          v-for="request in filteredRequests"
          :key="request.id"
          type="button"
          class="request-row"
          :class="{ active: request.id === selectedId }"
          role="listitem"
          @click="selectRequest(request.id)"
        >
          <span class="method-badge" :data-method="request.method.toLocaleUpperCase()">
            {{ request.method }}
          </span>
          <span class="request-copy">
            <strong :title="request.uri">{{ requestPath(request.uri) }}</strong>
            <small :title="request.uri">
              {{ requestHost(request.uri) }} ·
              {{ formatBytes(request.response?.contentLength) }}
            </small>
          </span>
          <span class="request-status" :class="statusTone(request.response?.statusCode ?? null)">
            {{ request.response?.statusCode ?? "…" }}
          </span>
          <span class="request-time">
            {{ formatDuration(request.startTime, request.endTime) }}
          </span>
        </button>
      </div>

      <footer class="network-note">
        仅采集本机 Debug 会话的 `dart:io` HttpClient 请求。Headers 与 Body 可能包含敏感信息，数据只保留在当前工作台。
      </footer>
    </section>

    <section class="detail-panel">
      <header class="detail-header">
        <div>
          <strong>{{ detailRequest ? requestPath(detailRequest.uri) : "请求详情" }}</strong>
          <span v-if="detailRequest">{{ detailRequest.method }} · {{ requestHost(detailRequest.uri) }}</span>
        </div>
        <button v-if="detailRequest" type="button" @click="copyUrl">复制 URL</button>
        <button
          v-if="detailRequest"
          type="button"
          :disabled="detailLoading || !detail"
          @click="copyAsCurl"
        >
          复制 cURL
        </button>
      </header>

      <div v-if="!detailRequest" class="detail-empty">
        <span aria-hidden="true">REQ</span>
        <strong>选择一个请求</strong>
        <p>查看状态、耗时、Headers 以及请求和响应正文。</p>
      </div>

      <template v-else>
        <div class="request-summary">
          <strong class="summary-status" :class="statusTone(selectedStatus)">
            {{ selectedStatus ?? (detailRequest.request?.error ? "请求失败" : "进行中") }}
            {{ detailRequest.response?.reasonPhrase || "" }}
          </strong>
          <span>{{ selectedDuration }}</span>
          <span>{{ selectedStartedAt }}</span>
          <span>请求 {{ formatBytes(detailRequest.request?.contentLength) }}</span>
          <span>响应 {{ formatBytes(detailRequest.response?.contentLength) }}</span>
        </div>

        <div class="detail-tabs" role="tablist" aria-label="网络请求详情">
          <button
            v-for="tab in detailTabs"
            :key="tab.id"
            type="button"
            role="tab"
            :aria-selected="detailTab === tab.id"
            :class="{ active: detailTab === tab.id }"
            @click="detailTab = tab.id"
          >
            {{ tab.label }}
          </button>
        </div>

        <div v-if="detailError" class="detail-inline-error">{{ detailError }}</div>
        <div v-if="detailRequest.request?.error" class="detail-inline-error">
          请求错误：{{ detailRequest.request.error }}
        </div>
        <div v-if="detailRequest.response?.error" class="detail-inline-error">
          响应错误：{{ detailRequest.response.error }}
        </div>
        <div v-if="detailLoading" class="detail-loading">
          <span class="loading-ring" aria-hidden="true" />
          正在读取请求正文
        </div>

        <div v-else class="detail-content">
          <section v-if="detailTab === 'headers'" class="headers-grid">
            <div class="headers-card">
              <header>
                <strong>请求 Headers</strong>
                <span>{{ requestHeaders.length }}</span>
              </header>
              <div v-if="!requestHeaders.length" class="section-empty">没有请求头</div>
              <dl v-else>
                <div v-for="[name, value] in requestHeaders" :key="name">
                  <dt>{{ name }}</dt>
                  <dd>{{ value }}</dd>
                </div>
              </dl>
            </div>
          </section>

          <section v-else-if="detailTab === 'parameters'" class="body-detail">
            <div class="query-card">
              <header>
                <strong>Query Parameters</strong>
                <span>{{ queryParameters.length }}</span>
              </header>
              <div v-if="!queryParameters.length" class="query-empty">没有 Query 参数</div>
              <dl v-else>
                <div v-for="([index, parameter]) in queryParameters.entries()" :key="index">
                  <dt>{{ parameter.name }}</dt>
                  <dd>{{ parameter.value }}</dd>
                </div>
              </dl>
            </div>
            <NetworkBodyViewer
              title="Request Body"
              :body="requestBody.text"
              :content-type="requestContentType"
              :content-length="detailRequest.request?.contentLength"
              :binary="requestBody.binary"
              :truncated="detailTruncated"
              @copy-text="(text, label) => emit('copyText', text, label)"
            />
          </section>

          <section v-else class="response-detail">
            <NetworkBodyViewer
              title="Response Body"
              :body="responseBody.text"
              :content-type="responseContentType"
              :content-length="detailRequest.response?.contentLength"
              :binary="responseBody.binary"
              :truncated="detailTruncated"
              @copy-text="(text, label) => emit('copyText', text, label)"
            />
            <div class="headers-card response-headers-card">
              <header>
                <strong>响应 Headers</strong>
                <span>{{ responseHeaders.length }}</span>
              </header>
              <div v-if="!responseHeaders.length" class="section-empty compact">
                没有响应头
              </div>
              <dl v-else>
                <div v-for="[name, value] in responseHeaders" :key="name">
                  <dt>{{ name }}</dt>
                  <dd>{{ value }}</dd>
                </div>
              </dl>
            </div>
          </section>
        </div>
      </template>
    </section>
  </section>
</template>

<style scoped>
.network-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(300px, 0.86fr) minmax(0, 1.14fr);
  gap: 8px;
  overflow: hidden;
}

.request-panel,
.detail-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.network-toolbar,
.detail-header {
  min-height: 42px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.network-toolbar > div,
.detail-header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
}

.network-toolbar strong,
.detail-header strong {
  font-size: var(--kt-fs-sm);
}

.network-toolbar span,
.detail-header span {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.recording-state {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.recording-state i {
  width: 6px;
  height: 6px;
  background: var(--kt-text-muted);
  border-radius: 50%;
}

.recording-state.active i {
  background: var(--kt-running);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--kt-running) 14%, transparent);
}

.network-toolbar button,
.detail-header button,
.network-error button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.network-toolbar button:hover:not(:disabled),
.detail-header button:hover:not(:disabled),
.network-error button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.network-filters {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 104px 96px;
  gap: 6px;
  padding: 8px;
  border-bottom: 1px solid var(--kt-border);
}

.network-filters input,
.network-filters select {
  min-width: 0;
  height: 29px;
  padding: 0 7px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.request-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 5px;
}

.request-row {
  width: 100%;
  min-height: 43px;
  display: grid;
  grid-template-columns: 45px minmax(0, 1fr) 36px 58px;
  align-items: center;
  gap: 7px;
  padding: 5px 7px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

.request-row:hover {
  background: var(--kt-surface-hover);
}

.request-row.active {
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border));
}

.method-badge {
  min-width: 0;
  padding: 2px 4px;
  overflow: hidden;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 4px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-align: center;
  text-overflow: ellipsis;
}

.method-badge[data-method="POST"],
.method-badge[data-method="PUT"],
.method-badge[data-method="PATCH"] {
  color: var(--kt-warning);
}

.method-badge[data-method="DELETE"] {
  color: var(--kt-danger);
}

.request-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.request-copy strong,
.request-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.request-copy strong {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.request-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.request-status {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
  text-align: right;
}

.request-status.success {
  color: var(--kt-success);
}

.request-status.warning {
  color: var(--kt-warning);
}

.request-status.error {
  color: var(--kt-danger);
}

.request-status.redirect {
  color: var(--kt-accent);
}

.request-status.pending {
  color: var(--kt-text-muted);
}

.request-time {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-align: right;
  white-space: nowrap;
}

.network-note {
  min-height: 34px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  padding: 5px 9px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.network-error,
.network-empty,
.detail-empty {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 20px;
  color: var(--kt-text-muted);
  text-align: center;
}

.network-error strong,
.network-empty strong,
.detail-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.network-error p,
.network-empty p,
.detail-empty p {
  max-width: 430px;
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.network-empty > span:not(.loading-ring),
.detail-empty > span {
  width: 46px;
  height: 38px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 8px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.detail-tabs {
  min-height: 32px;
  flex: 0 0 auto;
  display: flex;
  align-items: stretch;
  gap: 2px;
  padding: 0 9px;
  border-bottom: 1px solid var(--kt-border);
}

.request-summary {
  min-height: 36px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 12px;
  overflow: hidden;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-bottom: 1px solid var(--kt-border);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.request-summary .summary-status {
  color: var(--kt-text-dim);
}

.request-summary .summary-status.success {
  color: var(--kt-success);
}

.request-summary .summary-status.warning {
  color: var(--kt-warning);
}

.request-summary .summary-status.error {
  color: var(--kt-danger);
}

.request-summary .summary-status.redirect {
  color: var(--kt-accent);
}

.detail-tabs button {
  position: relative;
  padding: 0 10px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.detail-tabs button.active {
  color: var(--kt-accent);
  font-weight: 650;
}

.detail-tabs button.active::after {
  position: absolute;
  left: 9px;
  right: 9px;
  bottom: 0;
  height: 2px;
  content: "";
  background: var(--kt-accent);
}

.detail-content {
  min-height: 0;
  flex: 1;
  overflow: auto;
}

.detail-inline-error,
.detail-loading {
  flex: 0 0 auto;
  padding: 7px 10px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-bottom: 1px solid color-mix(in srgb, var(--kt-danger) 26%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

.detail-loading {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-color: var(--kt-border);
}

.overview-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  padding: 9px;
}

.overview-card,
.headers-card,
.query-card {
  min-width: 0;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.overview-card {
  min-height: 62px;
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 9px 10px;
}

.overview-url {
  grid-column: 1 / -1;
}

.overview-card > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.overview-card > strong,
.overview-card > code {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.overview-card > code {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.overview-card > strong.success {
  color: var(--kt-success);
}

.overview-card > strong.warning {
  color: var(--kt-warning);
}

.overview-card > strong.error {
  color: var(--kt-danger);
}

.overview-card > strong.redirect {
  color: var(--kt-accent);
}

.detail-error-card {
  grid-column: 1 / -1;
  padding: 9px 10px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
  border-radius: var(--kt-radius-md);
}

.detail-error-card strong {
  font-size: var(--kt-fs-xs);
}

.detail-error-card p {
  margin: 4px 0 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  overflow-wrap: anywhere;
}

.headers-grid {
  min-height: 100%;
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  padding: 9px;
}

.response-detail {
  min-width: 0;
  min-height: 100%;
  display: grid;
  grid-template-rows: minmax(0, 1fr) minmax(92px, 0.42fr);
  gap: 8px;
  padding: 9px;
}

.headers-card {
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.headers-card > header,
.query-card > header {
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 9px;
  border-bottom: 1px solid var(--kt-border);
}

.headers-card header strong,
.query-card header strong {
  font-size: var(--kt-fs-xs);
}

.headers-card header span,
.query-card header span {
  min-width: 0;
  margin-left: auto;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.headers-card dl {
  min-height: 0;
  overflow-y: auto;
  margin: 0;
  padding: 5px 9px 9px;
}

.headers-card dl > div {
  display: grid;
  grid-template-columns: minmax(100px, 0.42fr) minmax(0, 1fr);
  gap: 8px;
  padding: 6px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 65%, transparent);
}

.headers-card dl > div:last-child {
  border-bottom: 0;
}

.headers-card dt {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  overflow-wrap: anywhere;
}

.headers-card dd {
  min-width: 0;
  margin: 0;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.body-detail {
  min-width: 0;
  min-height: 100%;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  gap: 8px;
  padding: 9px;
}

.query-card {
  min-height: 0;
  overflow: hidden;
}

.query-card dl {
  max-height: 132px;
  min-width: 0;
  overflow-y: auto;
  margin: 0;
  padding: 5px 9px 8px;
}

.query-card dl > div {
  display: grid;
  grid-template-columns: minmax(120px, 0.36fr) minmax(0, 1fr);
  gap: 10px;
  padding: 6px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 65%, transparent);
}

.query-card dl > div:last-child {
  border-bottom: 0;
}

.query-card dt,
.query-card dd {
  min-width: 0;
  margin: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.query-card dt {
  color: var(--kt-accent);
}

.query-card dd {
  color: var(--kt-text-dim);
}

.query-empty {
  min-height: 42px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.section-empty.compact {
  min-height: 42px;
}

.response-headers-card dl {
  min-height: 0;
}

.response-summary {
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 2px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.response-summary strong {
  margin-right: 10px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.response-summary strong.success {
  color: var(--kt-success);
}

.response-summary strong.warning {
  color: var(--kt-warning);
}

.response-summary strong.error {
  color: var(--kt-danger);
}

.response-summary strong.redirect {
  color: var(--kt-accent);
}

.section-empty {
  min-height: 100px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.loading-ring {
  width: 22px;
  height: 22px;
  border: 2px solid var(--kt-border);
  border-top-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

button:disabled {
  cursor: default;
  opacity: 0.42;
}

button:focus-visible,
input:focus-visible,
select:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 1120px) {
  .network-workspace {
    grid-template-columns: minmax(280px, 0.9fr) minmax(0, 1.1fr);
  }

  .network-filters {
    grid-template-columns: minmax(0, 1fr) 90px;
  }

  .network-filters select:last-child {
    grid-column: 1 / -1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .loading-ring {
    animation: none;
  }
}
</style>
