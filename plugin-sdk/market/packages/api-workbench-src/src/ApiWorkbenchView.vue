<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import CurlImportModal from "./components/CurlImportModal.vue";
import EnvironmentModal from "./components/EnvironmentModal.vue";
import KeyValueEditor from "./components/KeyValueEditor.vue";
import { useApiWorkbench } from "./composables/useApiWorkbench";
import { formatDuration } from "./lib/http";
import { requestName } from "./lib/model";
import type { HttpMethod } from "./types";

const win = getCurrentWindow();
const kit = useApiWorkbench();
const search = ref("");
const workspaceRef = ref<HTMLElement | null>(null);
const requestCardRef = ref<HTMLElement | null>(null);
const requestPaneHeight = ref<number | null>(null);
const resizingPanes = ref(false);
const methods: HttpMethod[] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const jsonPlaceholder = '{\n  "key": "value"\n}';
const PANE_HEIGHT_STORAGE_KEY = "api-workbench.requestPaneHeight";
const MIN_REQUEST_PANE_HEIGHT = 220;
const MIN_RESPONSE_PANE_HEIGHT = 180;
const PANE_DIVIDER_HEIGHT = 9;
const KEYBOARD_RESIZE_STEP = 24;
const bodyModes = [
  { id: "none", label: "无" },
  { id: "json", label: "JSON" },
  { id: "text", label: "文本" },
  { id: "urlencoded", label: "表单" },
] as const;

const filteredSaved = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  if (!query) return kit.savedRequests.value;
  return kit.savedRequests.value.filter((request) =>
    (request.name + " " + request.method + " " + request.url).toLocaleLowerCase().includes(query),
  );
});
const filteredHistory = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  if (!query) return kit.history.value;
  return kit.history.value.filter((entry) =>
    (entry.request.name + " " + entry.request.method + " " + entry.request.url)
      .toLocaleLowerCase()
      .includes(query),
  );
});
const paramCount = computed(() => kit.current.value.params.filter((row) => row.enabled && row.key).length);
const headerCount = computed(
  () => kit.current.value.headers.filter((row) => row.enabled && row.key).length,
);
const hasVariables = computed(() => /\{\{\s*[^{}]+\s*\}\}/.test(kit.current.value.url));
const responsePreview = computed(() => {
  const value =
    kit.responseTab.value === "pretty"
      ? kit.prettyBody.value
      : kit.responseTab.value === "headers"
        ? kit.responseHeadersText.value
        : kit.rawBody.value || kit.response.value?.bodyBase64 || "";
  const limit = 500_000;
  return value.length > limit
    ? value.slice(0, limit) + "\n\n… 内容过大，界面仅显示前 500,000 字符；复制仍使用完整响应。"
    : value;
});
const footerStatus = computed(() => {
  if (kit.sending.value) return "正在发送请求";
  if (kit.response.value) {
    return kit.response.value.status + " " + kit.response.value.statusText + " · " + formatDuration(kit.response.value.elapsedMs);
  }
  return kit.current.value.method + " " + (kit.current.value.url || "等待输入 URL");
});
const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (kit.sending.value) return "muted";
  if (!kit.response.value) return "muted";
  return kit.currentTone.value === "warn" ? "muted" : kit.currentTone.value;
});
const workspaceStyle = computed(() =>
  requestPaneHeight.value === null
    ? undefined
    : {
        gridTemplateRows: `${requestPaneHeight.value}px ${PANE_DIVIDER_HEIGHT}px minmax(${MIN_RESPONSE_PANE_HEIGHT}px, 1fr)`,
      },
);

let stopPaneResize: (() => void) | null = null;

function clampPaneHeight(height: number): number {
  const workspaceHeight = workspaceRef.value?.clientHeight ?? 0;
  if (!workspaceHeight) return Math.max(MIN_REQUEST_PANE_HEIGHT, height);
  const maxHeight = Math.max(
    MIN_REQUEST_PANE_HEIGHT,
    workspaceHeight - PANE_DIVIDER_HEIGHT - MIN_RESPONSE_PANE_HEIGHT,
  );
  return Math.round(Math.min(maxHeight, Math.max(MIN_REQUEST_PANE_HEIGHT, height)));
}

function setPaneHeight(height: number, persist = false) {
  requestPaneHeight.value = clampPaneHeight(height);
  if (!persist) return;
  try {
    localStorage.setItem(PANE_HEIGHT_STORAGE_KEY, String(requestPaneHeight.value));
  } catch {}
}

function resetPaneHeight() {
  requestPaneHeight.value = null;
  try {
    localStorage.removeItem(PANE_HEIGHT_STORAGE_KEY);
  } catch {}
}

function beginPaneResize(event: PointerEvent) {
  if (event.button !== 0) return;
  const startY = event.clientY;
  const startHeight =
    requestCardRef.value?.getBoundingClientRect().height ?? MIN_REQUEST_PANE_HEIGHT;
  stopPaneResize?.();
  resizingPanes.value = true;
  document.body.style.cursor = "row-resize";
  document.body.style.userSelect = "none";

  const onPointerMove = (moveEvent: PointerEvent) => {
    setPaneHeight(startHeight + moveEvent.clientY - startY);
  };
  const finish = () => {
    if (!resizingPanes.value) return;
    resizingPanes.value = false;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", finish);
    window.removeEventListener("pointercancel", finish);
    document.body.style.cursor = "";
    document.body.style.userSelect = "";
    if (requestPaneHeight.value !== null) {
      setPaneHeight(requestPaneHeight.value, true);
    }
    stopPaneResize = null;
  };

  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", finish);
  window.addEventListener("pointercancel", finish);
  stopPaneResize = finish;
}

function onPaneDividerKeydown(event: KeyboardEvent) {
  const currentHeight =
    requestPaneHeight.value ??
    requestCardRef.value?.getBoundingClientRect().height ??
    MIN_REQUEST_PANE_HEIGHT;
  if (event.key === "ArrowUp") {
    event.preventDefault();
    setPaneHeight(currentHeight - KEYBOARD_RESIZE_STEP, true);
  } else if (event.key === "ArrowDown") {
    event.preventDefault();
    setPaneHeight(currentHeight + KEYBOARD_RESIZE_STEP, true);
  } else if (event.key === "Home") {
    event.preventDefault();
    setPaneHeight(MIN_REQUEST_PANE_HEIGHT, true);
  } else if (event.key === "End") {
    event.preventDefault();
    setPaneHeight(Number.MAX_SAFE_INTEGER, true);
  }
}

function handleWindowResize() {
  if (requestPaneHeight.value !== null) {
    requestPaneHeight.value = clampPaneHeight(requestPaneHeight.value);
  }
}

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "API 工作台",
    badge: "本机请求",
    footerItems: [
      { keys: ["Ctrl", "Enter"], label: "发送请求" },
      { keys: ["Ctrl", "S"], label: "保存请求" },
      { keys: ["Ctrl", "I"], label: "导入 cURL" },
    ],
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

watch(
  [kit.current, kit.response, kit.sending, kit.notice],
  syncChrome,
  { deep: true, immediate: true, flush: "post" },
);

function closeWindow() {
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => {});
}

function onKeydown(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (command && event.key === "Enter") {
    event.preventDefault();
    void kit.send();
  } else if (command && event.key.toLocaleLowerCase() === "s") {
    event.preventDefault();
    kit.saveRequest();
  } else if (command && event.key.toLocaleLowerCase() === "i") {
    event.preventDefault();
    kit.importOpen.value = true;
  } else if (event.key === "Escape") {
    if (kit.importOpen.value || kit.environmentOpen.value) {
      kit.importOpen.value = false;
      kit.environmentOpen.value = false;
    } else {
      closeWindow();
    }
  }
}

function formatTime(timestamp: number): string {
  return new Date(timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function addVariableRow() {
  kit.addVariable();
}

function removeVariableRow(id: string) {
  kit.removeVariable(id);
}

function applyAction(featureId: string) {
  kit.applyAction(featureId);
  syncChrome();
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("resize", handleWindowResize);
  try {
    const storedHeight = Number(localStorage.getItem(PANE_HEIGHT_STORAGE_KEY));
    if (Number.isFinite(storedHeight) && storedHeight > 0) setPaneHeight(storedHeight);
  } catch {}
  syncChrome();
  void kit.hydrate().then(() => {
    window.KitovaAction?.onRun((featureId) => applyAction(featureId));
    window.KitovaFeature?.onOpen((featureId) => {
      if (featureId === "workspace") syncChrome();
    });
    syncChrome();
  });
});

onBeforeUnmount(() => {
  stopPaneResize?.();
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("resize", handleWindowResize);
});
</script>

<template>
  <div class="api-workbench">
    <header class="workspace-head">
      <div class="brand-mark" aria-hidden="true"><span>API</span></div>
      <div class="head-copy">
        <div class="title-line">
          <h1>API 工作台</h1>
          <span class="local-badge">RUST HTTP</span>
        </div>
        <p>请求、环境变量、历史与 cURL 导入导出，响应不会上传到第三方服务</p>
      </div>
      <div class="head-actions">
        <select
          v-model="kit.activeEnvironmentId.value"
          class="environment-select"
          aria-label="当前环境"
        >
          <option v-for="environment in kit.environments.value" :key="environment.id" :value="environment.id">
            {{ environment.name }}
          </option>
        </select>
        <button type="button" class="secondary-button" @click="kit.environmentOpen.value = true">
          环境
        </button>
        <button type="button" class="secondary-button" @click="kit.importOpen.value = true">
          导入 cURL
        </button>
        <button type="button" class="primary-button" @click="kit.saveRequest">保存请求</button>
      </div>
    </header>

    <div class="workspace-grid">
      <aside class="library-panel" aria-label="请求库">
        <header class="library-head">
          <div>
            <strong>请求库</strong>
            <span>{{ kit.savedRequests.value.length }} 个已保存</span>
          </div>
          <button type="button" title="新建请求" @click="kit.resetCurrent">＋</button>
        </header>
        <label class="search-field">
          <span aria-hidden="true">⌕</span>
          <input v-model="search" type="search" placeholder="搜索请求或 URL" />
        </label>
        <div class="library-scroll">
          <section class="library-section">
            <header>
              <span>已保存</span>
              <small>{{ filteredSaved.length }}</small>
            </header>
            <div v-if="!filteredSaved.length" class="section-empty">保存当前请求后会出现在这里</div>
            <div
              v-for="request in filteredSaved"
              :key="request.id"
              class="request-item"
              :class="{ active: request.id === kit.current.value.id }"
              role="button"
              tabindex="0"
              @click="kit.loadRequest(request)"
              @keydown.enter="kit.loadRequest(request)"
              @keydown.space.prevent="kit.loadRequest(request)"
            >
              <span class="method-badge" :class="request.method.toLowerCase()">{{ request.method }}</span>
              <span class="request-copy">
                <strong>{{ request.name || requestName(request) }}</strong>
                <small>{{ request.url || "未填写 URL" }}</small>
              </span>
              <span class="item-actions">
                <button type="button" title="删除" @click.stop="kit.deleteSaved(request.id)">×</button>
              </span>
            </div>
          </section>

          <section class="library-section history-section">
            <header>
              <span>最近发送</span>
              <button v-if="kit.history.value.length" type="button" @click="kit.clearHistory">清空</button>
            </header>
            <div v-if="!filteredHistory.length" class="section-empty">发送请求后会记录请求、响应、状态与耗时</div>
            <button
              v-for="entry in filteredHistory"
              :key="entry.id"
              type="button"
              class="history-item"
              @click="kit.loadHistory(entry)"
            >
              <span class="history-status" :class="entry.status >= 200 && entry.status < 300 ? 'ok' : 'err'">
                {{ entry.status }}
              </span>
              <span class="request-copy">
                <strong>{{ entry.request.method }} {{ entry.request.name || requestName(entry.request) }}</strong>
                <small>{{ entry.request.url }}</small>
              </span>
              <span class="history-meta">{{ formatTime(entry.sentAt) }}<br />{{ formatDuration(entry.elapsedMs) }}</span>
            </button>
          </section>
        </div>
        <footer class="library-foot">
          <span>{{ kit.activeEnvironment.value?.variables.filter((row) => row.enabled && row.key).length || 0 }} 个环境变量</span>
          <button type="button" @click="kit.environmentOpen.value = true">管理</button>
        </footer>
      </aside>

      <main
        ref="workspaceRef"
        class="request-workspace"
        :class="{ resizing: resizingPanes }"
        :style="workspaceStyle"
      >
        <section ref="requestCardRef" class="request-card">
          <div class="request-line">
            <select
              v-model="kit.current.value.method"
              class="method-select"
              :class="kit.current.value.method.toLowerCase()"
              aria-label="HTTP 方法"
            >
              <option v-for="method in methods" :key="method" :value="method">{{ method }}</option>
            </select>
            <div class="url-field">
              <input
                v-model="kit.current.value.url"
                type="text"
                :class="{ invalid: kit.urlError.value }"
                :aria-invalid="Boolean(kit.urlError.value)"
                :aria-describedby="kit.urlError.value ? 'request-url-error' : undefined"
                placeholder="https://api.example.com/{{baseUrl}}/users"
                spellcheck="false"
                autocomplete="off"
                @keydown.enter.prevent="kit.send"
              />
              <span v-if="hasVariables && kit.resolvedUrl.value" class="resolved-url" :title="kit.resolvedUrl.value">
                → {{ kit.resolvedUrl.value }}
              </span>
            </div>
            <button
              type="button"
              class="send-button"
              :disabled="!kit.canSend.value"
              @click="kit.send"
            >
              {{ kit.sending.value ? "发送中" : "发送" }}
            </button>
          </div>
          <p v-if="kit.urlError.value" id="request-url-error" class="url-validation" role="alert">
            {{ kit.urlError.value }}
          </p>

          <div class="request-meta-line">
            <label class="name-field">
              <span>名称</span>
              <input v-model="kit.current.value.name" type="text" maxlength="80" :placeholder="requestName(kit.current.value)" />
            </label>
            <label class="option-field">
              <span>超时</span>
              <input v-model.number="kit.current.value.timeoutMs" type="number" min="1000" max="120000" step="1000" />
              <em>ms</em>
            </label>
            <label class="check-field">
              <input v-model="kit.current.value.followRedirects" type="checkbox" />
              跟随重定向
            </label>
            <button type="button" class="text-button" @click="kit.copyCurl">复制 cURL</button>
            <button type="button" class="text-button" @click="kit.saveAsCopy">另存为</button>
          </div>

          <div class="request-tabs" role="tablist" aria-label="请求配置">
            <button
              type="button"
              role="tab"
              :aria-selected="kit.requestTab.value === 'params'"
              :class="{ active: kit.requestTab.value === 'params' }"
              @click="kit.requestTab.value = 'params'"
            >
              参数 <span>{{ paramCount }}</span>
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="kit.requestTab.value === 'headers'"
              :class="{ active: kit.requestTab.value === 'headers' }"
              @click="kit.requestTab.value = 'headers'"
            >
              请求头 <span>{{ headerCount }}</span>
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="kit.requestTab.value === 'body'"
              :class="{ active: kit.requestTab.value === 'body' }"
              :disabled="!kit.bodyAllowed.value"
              @click="kit.requestTab.value = 'body'"
            >
              请求体
            </button>
          </div>

          <div class="request-editor">
            <KeyValueEditor
              v-if="kit.requestTab.value === 'params'"
              :rows="kit.current.value.params"
              key-placeholder="参数名"
              value-placeholder="参数值"
              add-label="添加参数"
              @add="kit.addRow('params')"
              @remove="kit.removeRow('params', $event)"
            />
            <KeyValueEditor
              v-else-if="kit.requestTab.value === 'headers'"
              :rows="kit.current.value.headers"
              key-placeholder="Header"
              value-placeholder="Value"
              add-label="添加请求头"
              @add="kit.addRow('headers')"
              @remove="kit.removeRow('headers', $event)"
            />
            <template v-else>
              <div class="body-toolbar">
                <div class="body-modes" role="tablist" aria-label="请求体类型">
                  <button
                    v-for="mode in bodyModes"
                    :key="mode.id"
                    type="button"
                    :class="{ active: kit.current.value.body.mode === mode.id }"
                    @click="kit.current.value.body.mode = mode.id"
                  >
                    {{ mode.label }}
                  </button>
                </div>
                <button
                  v-if="kit.current.value.body.mode === 'json'"
                  type="button"
                  class="text-button"
                  @click="kit.current.value.body.content = JSON.stringify(JSON.parse(kit.current.value.body.content || '{}'), null, 2)"
                >
                  格式化 JSON
                </button>
              </div>
              <KeyValueEditor
                v-if="kit.current.value.body.mode === 'urlencoded'"
                :rows="kit.current.value.body.form"
                key-placeholder="字段名"
                value-placeholder="字段值"
                add-label="添加表单字段"
                @add="kit.addRow('form')"
                @remove="kit.removeRow('form', $event)"
              />
              <textarea
                v-else-if="kit.current.value.body.mode !== 'none'"
                v-model="kit.current.value.body.content"
                class="body-editor"
                :placeholder="kit.current.value.body.mode === 'json' ? jsonPlaceholder : '请求体内容'"
                spellcheck="false"
              />
              <div v-else class="body-empty">此请求没有请求体</div>
            </template>
          </div>
        </section>

        <div
          class="pane-divider"
          role="separator"
          aria-label="调整请求与响应区域高度"
          aria-orientation="horizontal"
          :aria-valuemin="MIN_REQUEST_PANE_HEIGHT"
          :aria-valuemax="workspaceRef?.clientHeight
            ? workspaceRef.clientHeight - PANE_DIVIDER_HEIGHT - MIN_RESPONSE_PANE_HEIGHT
            : undefined"
          :aria-valuenow="requestPaneHeight ?? undefined"
          tabindex="0"
          title="拖拽调整请求与响应区域高度；双击恢复默认"
          @pointerdown="beginPaneResize"
          @keydown="onPaneDividerKeydown"
          @dblclick="resetPaneHeight"
        >
          <span aria-hidden="true" />
        </div>

        <section class="response-card">
          <header class="response-head">
            <div class="response-title">
              <strong>响应</strong>
              <span v-if="!kit.response.value">发送请求后显示结果</span>
              <template v-else>
                <span class="status-pill" :class="kit.currentTone.value">
                  {{ kit.response.value.status }} {{ kit.response.value.statusText }}
                </span>
                <span>{{ formatDuration(kit.response.value.elapsedMs) }}</span>
                <span>{{ kit.responseSize.value }}</span>
                <span v-if="kit.response.value.truncated" class="truncated-pill">已截断</span>
              </template>
            </div>
            <div v-if="kit.response.value" class="response-actions">
              <div class="response-tabs" role="tablist" aria-label="响应视图">
                <button
                  type="button"
                  :class="{ active: kit.responseTab.value === 'pretty' }"
                  @click="kit.responseTab.value = 'pretty'"
                >
                  格式化
                </button>
                <button
                  type="button"
                  :class="{ active: kit.responseTab.value === 'raw' }"
                  @click="kit.responseTab.value = 'raw'"
                >
                  原始
                </button>
                <button
                  type="button"
                  :class="{ active: kit.responseTab.value === 'headers' }"
                  @click="kit.responseTab.value = 'headers'"
                >
                  响应头
                </button>
              </div>
              <button type="button" class="copy-response" @click="kit.copyResponse">复制</button>
            </div>
          </header>

          <div class="response-body">
            <div v-if="kit.sending.value" class="response-state">
              <span class="loading-ring" aria-hidden="true" />
              <strong>正在等待响应</strong>
              <p>{{ kit.current.value.method }} {{ kit.resolvedUrl.value || kit.current.value.url }}</p>
            </div>
            <div v-else-if="kit.requestFailure.value" class="response-state error" aria-live="assertive">
              <span aria-hidden="true">!</span>
              <strong>{{ kit.requestFailure.value.title }}</strong>
              <p>{{ kit.requestFailure.value.hint }}</p>
              <details v-if="kit.requestFailure.value.detail">
                <summary>技术细节</summary>
                <code>{{ kit.requestFailure.value.detail }}</code>
              </details>
            </div>
            <div v-else-if="!kit.response.value" class="response-state empty">
              <span aria-hidden="true">⇄</span>
              <strong>还没有响应</strong>
              <p>快捷键 Ctrl+Enter 发送当前请求</p>
            </div>
            <pre v-else class="response-code">{{ responsePreview }}</pre>
          </div>
          <footer v-if="kit.response.value" class="response-foot">
            <span :title="kit.response.value.finalUrl">{{ kit.response.value.finalUrl }}</span>
            <span>{{ kit.response.value.contentType }}</span>
          </footer>
        </section>
      </main>
    </div>

    <EnvironmentModal
      v-model:open="kit.environmentOpen.value"
      :environments="kit.environments.value"
      :active-id="kit.activeEnvironmentId.value"
      @update:active-id="kit.activeEnvironmentId.value = $event"
      @create="kit.createEnvironment"
      @delete="kit.deleteEnvironment"
      @add-variable="addVariableRow"
      @remove-variable="removeVariableRow"
    />
    <CurlImportModal
      v-model:open="kit.importOpen.value"
      v-model:source="kit.curlInput.value"
      @import="kit.importCurl"
    />

    <transition name="toast-fade">
      <div v-if="kit.notice.value" class="toast" :class="kit.noticeTone.value" role="status" aria-live="polite">
        {{ kit.notice.value }}
      </div>
    </transition>
  </div>
</template>


<style>
html,
body {
  overflow: hidden;
  background: transparent;
}

html[data-skin="acrylic"] .api-workbench {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="acrylic"] .api-workbench .library-panel {
  backdrop-filter: blur(18px) saturate(140%);
  -webkit-backdrop-filter: blur(18px) saturate(140%);
}

html[data-skin="liquid-glass"] .api-workbench {
  background:
    var(--kt-lg-mesh, none),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="liquid-glass"] .api-workbench .library-panel {
  backdrop-filter: blur(22px) saturate(160%);
  -webkit-backdrop-filter: blur(22px) saturate(160%);
  border-color: var(--kt-lg-card-border, var(--kt-border));
  box-shadow: var(--kt-lg-rim-shadow, none), var(--kt-shadow-card, none);
}

html[data-skin="custom"] .api-workbench {
  background: color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}
</style>

<style scoped>
.api-workbench {
  position: relative;
  height: 100vh;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 12px 14px;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-bg);
}

.workspace-head {
  min-height: 44px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
}

.brand-mark {
  width: 38px;
  height: 38px;
  display: grid;
  flex: 0 0 38px;
  place-items: center;
  color: #fff;
  background:
    linear-gradient(145deg, rgba(255, 255, 255, 0.24), transparent 42%),
    linear-gradient(145deg, #d5563e, #9a3e6f 56%, #4b419a);
  border-radius: 10px;
  box-shadow: 0 5px 16px rgba(121, 49, 101, 0.2);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 800;
  letter-spacing: 0.04em;
}

.head-copy {
  min-width: 0;
  flex: 1;
}

.title-line {
  display: flex;
  align-items: center;
  gap: 8px;
}

.title-line h1 {
  margin: 0;
  font-size: 16px;
  line-height: 1.2;
  letter-spacing: -0.02em;
}

.local-badge {
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.05em;
}

.head-copy p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.head-actions {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
}

.head-actions > button {
  flex: 0 0 auto;
  white-space: nowrap;
}

.environment-select {
  height: 29px;
  max-width: 150px;
  padding: 0 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.secondary-button,
.primary-button {
  height: 29px;
  padding: 0 10px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.secondary-button {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.primary-button {
  color: #fff;
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
  font-weight: 650;
}

.workspace-grid {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: clamp(226px, 14.125rem, 282px) minmax(0, 1fr);
  gap: 9px;
  overflow: hidden;
}

.library-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-side-bg);
  border: 1px solid var(--kt-side-border);
  border-radius: var(--kt-radius-lg);
}

.library-head {
  min-height: 44px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 9px 0 13px;
  border-bottom: 1px solid var(--kt-border);
}

.library-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.library-head strong {
  font-size: var(--kt-fs-sm);
}

.library-head span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.library-head > button {
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-md);
}

.search-field {
  min-height: 35px;
  display: flex;
  align-items: center;
  gap: 5px;
  margin: 7px 8px 0;
  padding: 0 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
}

.search-field input {
  min-width: 0;
  flex: 1;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font-size: var(--kt-fs-xs);
}

.library-scroll {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 4px 6px 8px;
}

.library-section > header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 8px 5px 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 650;
  letter-spacing: 0.03em;
}

.library-section > header button {
  padding: 2px 4px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.section-empty {
  padding: 9px 7px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.request-item,
.history-item {
  width: 100%;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.request-item:hover,
.request-item:focus-visible,
.history-item:hover {
  background: var(--kt-surface-hover);
}

.request-item.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.method-badge {
  width: 36px;
  flex: 0 0 36px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.method-badge.get {
  color: var(--kt-success, #268b62);
}

.method-badge.post {
  color: #b7791f;
}

.method-badge.put,
.method-badge.patch {
  color: var(--kt-accent);
}

.method-badge.delete {
  color: var(--kt-danger, #c93c3c);
}

.request-copy {
  min-width: 0;
  flex: 1;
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
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.request-copy small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.item-actions button {
  width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 3px;
  cursor: pointer;
  opacity: 0;
}

.request-item:hover .item-actions button,
.item-actions button:focus-visible {
  opacity: 1;
}

.item-actions button:hover {
  color: var(--kt-danger, #c93c3c);
  background: var(--kt-surface);
}

.history-section {
  margin-top: 8px;
  padding-top: 5px;
  border-top: 1px solid var(--kt-border);
}

.history-status {
  width: 28px;
  flex: 0 0 28px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-align: center;
}

.history-status.ok {
  color: var(--kt-success, #268b62);
}

.history-status.err {
  color: var(--kt-danger, #c93c3c);
}

.history-meta {
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  text-align: right;
}

.library-foot {
  min-height: 31px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 0 9px 0 12px;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.library-foot button {
  padding: 2px 4px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.request-workspace {
  min-width: 0;
  min-height: 0;
  display: grid;
  grid-template-rows: minmax(260px, 0.94fr) 9px minmax(210px, 1.06fr);
  gap: 0;
  overflow: hidden;
}

.pane-divider {
  min-height: 9px;
  display: flex;
  align-items: center;
  cursor: row-resize;
  outline: 0;
  touch-action: none;
}

.pane-divider span {
  width: 100%;
  height: 2px;
  background: var(--kt-border);
  border-radius: 999px;
  transition:
    height 0.12s ease,
    background-color 0.12s ease;
}

.pane-divider:hover span,
.pane-divider:focus-visible span,
.request-workspace.resizing .pane-divider span {
  height: 3px;
  background: var(--kt-accent);
}

.pane-divider:focus-visible {
  box-shadow: 0 0 0 2px var(--kt-accent-soft);
}

.request-card,
.response-card {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.request-line {
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 9px;
  border-bottom: 1px solid var(--kt-border);
}

.method-select {
  width: 88px;
  height: 32px;
  padding: 0 7px;
  color: var(--kt-success, #268b62);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
}

.method-select.post,
.method-select.put,
.method-select.patch {
  color: var(--kt-warning, #a36f12);
}

.method-select.delete {
  color: var(--kt-danger, #c93c3c);
}

.url-field {
  position: relative;
  min-width: 0;
  flex: 1;
}

.url-field > input {
  width: 100%;
  height: 32px;
  padding: 0 9px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
}

.url-field > input:focus {
  border-color: var(--kt-accent);
  box-shadow: 0 0 0 2px var(--kt-accent-soft);
}

.url-field > input.invalid {
  border-color: var(--kt-danger);
}

.url-field > input.invalid:focus {
  box-shadow: 0 0 0 2px var(--kt-danger-soft);
}

.url-validation {
  margin: 0;
  padding: 4px 9px 6px 106px;
  color: var(--kt-danger);
  font-size: var(--kt-fs-xs);
  line-height: 1.35;
}

.resolved-url {
  position: absolute;
  left: 4px;
  right: 4px;
  top: 35px;
  z-index: 2;
  overflow: hidden;
  padding: 2px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 3px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
  pointer-events: none;
}

.send-button {
  height: 32px;
  min-width: 70px;
  padding: 0 12px;
  color: #fff;
  background: var(--kt-accent);
  border: 1px solid color-mix(in srgb, var(--kt-accent) 80%, #000);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  font-weight: 650;
}

.send-button:disabled {
  cursor: default;
  opacity: 0.45;
}

.request-meta-line {
  min-height: 36px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 3px 9px;
  border-bottom: 1px solid var(--kt-border);
}

.name-field {
  min-width: 120px;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 5px;
}

.name-field span,
.option-field span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.name-field input,
.option-field input {
  min-width: 0;
  height: 25px;
  padding: 0 6px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-size: var(--kt-fs-xs);
}

.name-field input {
  flex: 1;
}

.option-field {
  display: flex;
  align-items: center;
  gap: 4px;
}

.option-field input {
  width: 66px;
  font-family: var(--kt-font-mono);
}

.option-field em {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-style: normal;
}

.check-field {
  display: flex;
  align-items: center;
  gap: 4px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.check-field input {
  accent-color: var(--kt-accent);
}

.text-button {
  padding: 3px 5px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.text-button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.request-tabs {
  min-height: 31px;
  display: flex;
  align-items: stretch;
  gap: 1px;
  padding: 0 8px;
  border-bottom: 1px solid var(--kt-border);
}

.request-tabs button {
  position: relative;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.request-tabs button.active {
  color: var(--kt-accent);
  font-weight: 650;
}

.request-tabs button.active::after {
  position: absolute;
  left: 8px;
  right: 8px;
  bottom: 0;
  height: 2px;
  content: "";
  background: var(--kt-accent);
  border-radius: 2px 2px 0 0;
}

.request-tabs button:disabled {
  cursor: default;
  opacity: 0.35;
}

.request-tabs button span {
  margin-left: 3px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.request-editor {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 9px 10px;
}

.body-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 7px;
}

.body-modes {
  display: flex;
  gap: 2px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.body-modes button {
  height: 23px;
  padding: 0 8px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 3px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.body-modes button.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}

.body-editor {
  width: 100%;
  min-height: 92px;
  height: calc(100% - 38px);
  resize: none;
  padding: 9px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  tab-size: 2;
}

.body-editor:focus {
  outline: 2px solid var(--kt-accent);
  outline-offset: 0;
}

.body-empty {
  min-height: 80px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
}

.response-head {
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 10px 0 13px;
  border-bottom: 1px solid var(--kt-border);
}

.response-title {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.response-title > strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.status-pill {
  padding: 1px 5px;
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-weight: 650;
}

.status-pill.ok {
  color: var(--kt-success, #268b62);
  background: color-mix(in srgb, var(--kt-success, #268b62) 11%, transparent);
}

.status-pill.warn {
  color: var(--kt-warning, #9a6b12);
  background: color-mix(in srgb, var(--kt-warning, #d39718) 12%, transparent);
}

.status-pill.err {
  color: var(--kt-danger, #c93c3c);
  background: color-mix(in srgb, var(--kt-danger, #c93c3c) 10%, transparent);
}

.truncated-pill {
  padding: 1px 5px;
  color: var(--kt-warning, #9a6b12);
  border: 1px solid color-mix(in srgb, var(--kt-warning, #d39718) 35%, var(--kt-border));
  border-radius: 999px;
}

.response-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

.response-tabs {
  display: flex;
  gap: 1px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.response-tabs button {
  height: 22px;
  padding: 0 7px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 3px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.response-tabs button.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
}

.copy-response {
  height: 26px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.response-body {
  min-height: 0;
  flex: 1;
  overflow: hidden;
  background: var(--kt-surface-2);
}

.response-code {
  width: 100%;
  height: 100%;
  margin: 0;
  overflow: auto;
  padding: 10px 12px;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  tab-size: 2;
}

.response-state {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  color: var(--kt-text-muted);
}

.response-state > span:not(.loading-ring) {
  font-size: 28px;
  opacity: 0.42;
}

.response-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.response-state p {
  max-width: 80%;
  margin: 0;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.response-state.error > span:not(.loading-ring) {
  color: var(--kt-danger);
  opacity: 1;
}

.response-state.error strong {
  color: var(--kt-danger);
}

.response-state.error p {
  max-width: min(520px, 82%);
  color: var(--kt-text-dim);
  font-family: var(--kt-font);
  line-height: 1.5;
  text-align: center;
  white-space: normal;
}

.response-state details {
  width: min(620px, 84%);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.response-state summary {
  width: max-content;
  margin: 0 auto;
  color: var(--kt-text-muted);
  cursor: pointer;
}

.response-state details code {
  display: block;
  max-height: 140px;
  margin-top: 6px;
  padding: 8px 10px;
  overflow: auto;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-mono);
  line-height: 1.5;
  text-align: left;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.loading-ring {
  width: 23px;
  height: 23px;
  border: 2px solid var(--kt-border);
  border-top-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 0.75s linear infinite;
}

.response-foot {
  min-height: 27px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 0 10px;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.response-foot span:first-child {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 60px;
  z-index: 60;
  max-width: min(560px, calc(100% - 40px));
  transform: translateX(-50%);
  padding: 7px 12px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-surface) 94%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.16);
  font-size: var(--kt-fs-xs);
  text-align: center;
  backdrop-filter: blur(10px);
}

.toast.ok {
  border-color: color-mix(in srgb, var(--kt-success, #268b62) 52%, var(--kt-border));
}

.toast.err {
  border-color: color-mix(in srgb, var(--kt-danger, #c93c3c) 58%, var(--kt-border));
}

.toast-fade-enter-active,
.toast-fade-leave-active {
  transition: opacity 0.14s ease;
}

.toast-fade-enter-from,
.toast-fade-leave-to {
  opacity: 0;
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 1080px) {
  .workspace-grid {
    grid-template-columns: clamp(208px, 13rem, 250px) minmax(0, 1fr);
  }

  .head-copy p {
    display: none;
  }

}

@media (max-height: 680px) {
  .api-workbench {
    padding-top: 8px;
    padding-bottom: 8px;
    gap: 7px;
  }

  .workspace-head {
    min-height: 36px;
  }

  .brand-mark {
    width: 33px;
    height: 33px;
    flex-basis: 33px;
    font-size: var(--kt-fs-xs);
  }

  .request-workspace {
    grid-template-rows: minmax(245px, 0.95fr) 9px minmax(190px, 1.05fr);
  }
}

@media (prefers-reduced-motion: reduce) {
  .loading-ring {
    animation: none;
  }

  .toast-fade-enter-active,
  .toast-fade-leave-active {
    transition: none;
  }

  .pane-divider span {
    transition: none;
  }
}
</style>
