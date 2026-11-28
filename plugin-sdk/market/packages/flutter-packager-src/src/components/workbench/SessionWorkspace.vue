<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import DebuggerInspector from "./DebuggerInspector.vue";
import NetworkWorkspace from "./NetworkWorkspace.vue";
import { formatElapsed, formatSessionState } from "../../lib/presentation";
import type {
  FlutterProject,
  NetworkRequest,
  NetworkRequestDetail,
  RunLine,
  SessionSnapshot,
} from "../../types";

const props = defineProps<{
  project: FlutterProject;
  activeSession: SessionSnapshot | null;
  lines: RunLine[];
  devtoolsLoading: boolean;
  devtoolsError: string;
  devtoolsUrl: string;
  networkRequests: NetworkRequest[];
  networkSelectedId: string;
  networkDetail: NetworkRequestDetail | null;
  networkLoading: boolean;
  networkDetailLoading: boolean;
  networkDetailTruncated: boolean;
  networkError: string;
  networkDetailError: string;
  networkRecording: boolean;
  debuggerPaused: boolean;
  debuggerLoading: boolean;
  debuggerError: string;
  frames: Array<{
    id: number;
    name: string;
    line?: number;
    column?: number;
    source?: { name?: string; path?: string };
  }>;
  selectedFrame: {
    id: number;
    name: string;
    line?: number;
    column?: number;
    source?: { name?: string; path?: string };
  } | null;
  scopes: Array<{ name: string; variablesReference: number }>;
  variables: Array<{
    name: string;
    value: string;
    type?: string;
    variablesReference?: number;
  }>;
  evaluation: {
    name: string;
    value: string;
    type?: string;
    variablesReference?: number;
  } | null;
  source: {
    path: string;
    startLine: number;
    endLine: number;
    line: number;
    lines: string[];
  } | null;
  breakpoints: Record<string, number[]>;
}>();

const emit = defineEmits<{
  action: [action: string];
  clearLogs: [];
  openConfig: [];
  selectFrame: [frame: {
    id: number;
    name: string;
    line?: number;
    column?: number;
    source?: { name?: string; path?: string };
  }];
  loadVariables: [reference: number];
  evaluate: [expression: string];
  openDevtools: [];
  openDevtoolsExternal: [];
  startNetwork: [];
  stopNetwork: [];
  refreshNetwork: [];
  clearNetwork: [];
  selectNetworkRequest: [id: string];
  copyText: [text: string, label: string];
  toggleBreakpoint: [line: number];
}>();

const searchText = shallowRef("");
const detailView = shallowRef<"logs" | "debugger" | "devtools" | "network">("logs");
const devtoolsFrameLoaded = shallowRef(false);
const devtoolsFrameKey = shallowRef(0);
const consoleEl = useTemplateRef<HTMLElement>("console");

const filteredLines = computed(() => {
  const query = searchText.value.trim().toLocaleLowerCase();
  if (!query) return props.lines;
  return props.lines.filter((line) => line.text.toLocaleLowerCase().includes(query));
});

const activeSessionContext = computed(() => {
  const session = props.activeSession;
  if (!session) return "";
  return [session.deviceId, session.environmentName, formatElapsed(session.elapsedMs)]
    .filter(Boolean)
    .join(" · ");
});

const canReturnToConfig = computed(
  () =>
    !props.activeSession ||
    props.activeSession.state === "ended" ||
    props.activeSession.state === "failed",
);

const canPause = computed(() => props.activeSession?.state === "running");
const canResume = computed(() => props.activeSession?.state === "paused");
const canHotUpdate = computed(
  () =>
    props.activeSession?.state === "running" &&
    props.activeSession.mode === "debug",
);
const debugControlsEnabled = computed(() =>
  Boolean(props.activeSession?.threads.length),
);

watch(
  () => props.lines.length,
  async () => {
    await nextTick();
    if (consoleEl.value) consoleEl.value.scrollTop = consoleEl.value.scrollHeight;
  },
);

watch(
  () => props.devtoolsUrl,
  () => {
    devtoolsFrameLoaded.value = false;
    devtoolsFrameKey.value += 1;
  },
);

watch(
  () => props.activeSession?.sessionId,
  () => {
    if (detailView.value === "network") emit("stopNetwork");
    devtoolsFrameLoaded.value = false;
    if (detailView.value === "devtools" && props.activeSession?.serviceUri) {
      emit("openDevtools");
    } else if (detailView.value === "network" && props.activeSession) {
      emit("startNetwork");
    }
  },
);

watch(detailView, (view) => {
  if (view === "network") emit("startNetwork");
  else emit("stopNetwork");
});

function showDevtools(): void {
  detailView.value = "devtools";
  if (props.activeSession?.serviceUri && !props.devtoolsLoading) emit("openDevtools");
}

function reloadDevtools(): void {
  devtoolsFrameLoaded.value = false;
  devtoolsFrameKey.value += 1;
  emit("openDevtools");
}

function showNetwork(): void {
  detailView.value = "network";
}

function copyNetworkText(text: string, label: string): void {
  emit("copyText", text, label);
}

onBeforeUnmount(() => emit("stopNetwork"));
</script>

<template>
  <section class="session-workspace">
    <header class="session-head">
      <div class="state-line">
        <span class="session-mark" aria-hidden="true">RUN</span>
        <span class="session-title">
          <strong>{{ project.name }}</strong>
          <small v-if="activeSession" :title="activeSession.deviceId">
            {{ activeSessionContext }}
          </small>
          <small v-else>尚未启动会话</small>
        </span>
        <span v-if="activeSession" class="state-pill" :class="activeSession.state">
          {{ formatSessionState(activeSession.state) }}
        </span>
        <span v-if="activeSession?.operation" class="operation-label">
          {{ activeSession.operation }}
        </span>
      </div>

      <div class="debug-actions" aria-label="调试控制">
        <button
          v-if="canReturnToConfig"
          type="button"
          class="config-return"
          title="返回项目配置，修改设备、运行环境或启动参数"
          @click="emit('openConfig')"
        >
          返回配置
        </button>
        <button
          type="button"
          :disabled="!canHotUpdate"
          title="热重载 (Ctrl+R)"
          @click="emit('action', 'hotReload')"
        >
          热重载
        </button>
        <button
          type="button"
          :disabled="!canHotUpdate"
          title="热重启 (Ctrl+Shift+R)"
          @click="emit('action', 'hotRestart')"
        >
          热重启
        </button>
        <button
          type="button"
          :disabled="!canPause"
          @click="emit('action', 'pause')"
        >
          暂停
        </button>
        <button
          type="button"
          :disabled="!canResume || !debugControlsEnabled"
          @click="emit('action', 'continue')"
        >
          继续
        </button>
        <button
          type="button"
          :disabled="!canResume || !debugControlsEnabled"
          @click="emit('action', 'next')"
        >
          跳过
        </button>
        <button
          type="button"
          :disabled="!canResume || !debugControlsEnabled"
          @click="emit('action', 'stepIn')"
        >
          进入
        </button>
        <button
          type="button"
          :disabled="!canResume || !debugControlsEnabled"
          @click="emit('action', 'stepOut')"
        >
          返回
        </button>
        <button
          type="button"
          :disabled="!activeSession?.serviceUri"
          :class="{ active: detailView === 'devtools' }"
          @click="showDevtools"
        >
          DevTools
        </button>
      </div>
    </header>

    <div class="session-meta">
      <span v-if="activeSession && !canReturnToConfig">
        SDK {{ activeSession.sdkVersion }} · {{ activeSession.sdkPath }}
      </span>
      <span v-else-if="activeSession">
        会话已结束，可返回项目配置调整后重新启动。
      </span>
      <span v-else>当前没有运行会话，可返回项目配置确认设备和运行环境。</span>
      <code v-if="activeSession?.serviceUri" :title="activeSession.serviceUri">
        {{ activeSession.serviceUri }}
      </code>
    </div>

    <div class="detail-tabs" role="tablist" aria-label="会话详情">
      <button
        type="button"
        role="tab"
        :aria-selected="detailView === 'logs'"
        :class="{ active: detailView === 'logs' }"
        @click="detailView = 'logs'"
      >
        日志
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="detailView === 'debugger'"
        :class="{ active: detailView === 'debugger' }"
        @click="detailView = 'debugger'"
      >
        调试器
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="detailView === 'devtools'"
        :class="{ active: detailView === 'devtools' }"
        @click="showDevtools"
      >
        DevTools
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="detailView === 'network'"
        :class="{ active: detailView === 'network' }"
        @click="showNetwork"
      >
        网络
        <span v-if="networkRequests.length">{{ networkRequests.length }}</span>
      </button>
    </div>

    <template v-if="detailView === 'logs'">
      <div class="log-toolbar">
        <strong>运行日志</strong>
        <input v-model="searchText" placeholder="搜索日志" aria-label="搜索运行日志" />
        <span>{{ filteredLines.length }} / {{ lines.length }} 行</span>
        <button type="button" :disabled="!lines.length" @click="emit('clearLogs')">清空</button>
      </div>

      <div ref="console" class="session-console" aria-live="polite">
        <div v-if="!filteredLines.length" class="console-empty">
          <span>FLT</span>
          <strong>{{ activeSession ? "等待 Flutter 输出" : "启动会话后在这里查看日志" }}</strong>
          <p>设备、SDK、编译进度和运行输出会汇入当前会话。</p>
        </div>
        <div
          v-for="(line, index) in filteredLines"
          v-else
          :key="index"
          class="console-line"
          :class="line.stream"
        >
          <span class="line-number">{{ index + 1 }}</span>
          <span class="line-text">{{ line.text || " " }}</span>
        </div>
      </div>
    </template>

    <DebuggerInspector
      v-else-if="detailView === 'debugger'"
      :paused="debuggerPaused"
      :loading="debuggerLoading"
      :error="debuggerError"
      :frames="frames"
      :selected-frame="selectedFrame"
      :scopes="scopes"
      :variables="variables"
      :evaluation="evaluation"
      :source="source"
      :breakpoints="breakpoints"
      @select-frame="emit('selectFrame', $event)"
      @load-variables="emit('loadVariables', $event)"
      @evaluate="emit('evaluate', $event)"
      @toggle-breakpoint="emit('toggleBreakpoint', $event)"
    />

    <section
      v-else-if="detailView === 'devtools'"
      class="devtools-view"
      aria-label="内嵌 Flutter DevTools"
    >
      <header class="devtools-toolbar">
        <div>
          <strong>Flutter DevTools</strong>
          <span v-if="devtoolsLoading">正在连接当前会话</span>
          <span v-else-if="devtoolsError" class="error">连接失败</span>
          <span v-else-if="devtoolsUrl">已连接本地服务</span>
          <span v-else>等待启动</span>
        </div>
        <button type="button" :disabled="devtoolsLoading || !activeSession?.serviceUri" @click="reloadDevtools">
          重新加载
        </button>
        <button
          type="button"
          :disabled="devtoolsLoading || !activeSession?.serviceUri"
          @click="emit('openDevtoolsExternal')"
        >
          浏览器打开
        </button>
      </header>

      <div v-if="devtoolsError" class="devtools-empty">
        <span aria-hidden="true">DEV</span>
        <strong>DevTools 无法加载</strong>
        <p>{{ devtoolsError }}</p>
        <button type="button" @click="emit('openDevtools')">重试连接</button>
      </div>

      <div v-else-if="!activeSession?.serviceUri" class="devtools-empty">
        <span aria-hidden="true">DEV</span>
        <strong>当前会话还没有 VM Service</strong>
        <p>等待 Flutter 应用完成启动后，再打开 DevTools。</p>
      </div>

      <div v-else class="devtools-frame-shell">
        <iframe
          v-if="devtoolsUrl"
          :key="devtoolsFrameKey"
          :src="devtoolsUrl"
          class="devtools-frame"
          title="Flutter DevTools"
          allow="clipboard-read; clipboard-write"
          referrerpolicy="no-referrer"
          @load="devtoolsFrameLoaded = true"
        />
        <div v-if="devtoolsLoading || !devtoolsUrl || !devtoolsFrameLoaded" class="devtools-loading">
          <span class="loading-ring" aria-hidden="true" />
          <strong>{{ devtoolsLoading || !devtoolsUrl ? "正在启动 DevTools" : "正在加载 DevTools 页面" }}</strong>
          <p>使用当前会话 SDK 启动本地 DevTools 服务。</p>
        </div>
      </div>
    </section>

    <NetworkWorkspace
      v-else
      :requests="networkRequests"
      :selected-id="networkSelectedId"
      :detail="networkDetail"
      :loading="networkLoading"
      :detail-loading="networkDetailLoading"
      :detail-truncated="networkDetailTruncated"
      :error="networkError"
      :detail-error="networkDetailError"
      :recording="networkRecording"
      @refresh="emit('refreshNetwork')"
      @clear="emit('clearNetwork')"
      @select="emit('selectNetworkRequest', $event)"
      @copy-text="copyNetworkText"
    />

    <footer v-if="activeSession?.error" class="session-error">
      {{ activeSession.error }}
    </footer>
  </section>
</template>

<style scoped>
.session-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.session-head,
.log-toolbar {
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.state-line {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
}

.session-mark {
  width: 31px;
  height: 27px;
  display: grid;
  flex: 0 0 31px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: 5px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.session-title {
  min-width: 0;
  flex: 0 1 auto;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.session-title strong,
.session-title small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-title strong {
  font-size: var(--kt-fs-sm);
}

.session-title small,
.operation-label {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.state-pill {
  flex: 0 0 auto;
  padding: 1px 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
}

.state-pill.running,
.state-pill.starting,
.state-pill.preparing {
  color: var(--kt-running);
}

.state-pill.paused {
  color: var(--kt-warning);
}

.state-pill.ended {
  color: var(--kt-success);
}

.state-pill.failed {
  color: var(--kt-danger);
}

.debug-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 4px;
}

.debug-actions button,
.log-toolbar button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.debug-actions .config-return {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 30%, var(--kt-border));
  font-weight: 600;
}

.debug-actions button:hover:not(:disabled),
.log-toolbar button:hover:not(:disabled) {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.debug-actions button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 30%, var(--kt-border));
}

button:disabled {
  cursor: default;
  opacity: 0.42;
}

.session-meta {
  min-height: 29px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 11px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.session-meta span,
.session-meta code {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-meta code {
  margin-left: auto;
  max-width: 46%;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
}

.detail-tabs {
  min-height: 31px;
  display: flex;
  align-items: stretch;
  gap: 2px;
  padding: 0 9px;
  border-top: 1px solid var(--kt-border);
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

.devtools-view {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.devtools-toolbar {
  min-height: 42px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-top: 1px solid var(--kt-border);
  border-bottom: 1px solid var(--kt-border);
}

.devtools-toolbar > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 7px;
}

.devtools-toolbar strong {
  font-size: var(--kt-fs-sm);
}

.devtools-toolbar span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.devtools-toolbar span.error {
  color: var(--kt-danger);
}

.devtools-toolbar button,
.devtools-empty button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.devtools-toolbar button:hover:not(:disabled),
.devtools-empty button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.devtools-frame-shell {
  position: relative;
  min-width: 0;
  min-height: 0;
  flex: 1;
  overflow: hidden;
  background: var(--kt-surface-2);
}

.devtools-frame {
  width: 100%;
  height: 100%;
  display: block;
  background: var(--kt-surface);
  border: 0;
}

.devtools-loading {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 20px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  text-align: center;
}

.devtools-loading strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.devtools-loading p {
  margin: 0;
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

.devtools-empty {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 24px;
  color: var(--kt-text-muted);
  text-align: center;
}

.devtools-empty > span {
  width: 48px;
  height: 40px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 9px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.devtools-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.devtools-empty p {
  max-width: 560px;
  margin: 0;
  overflow-wrap: anywhere;
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.log-toolbar {
  border-top: 1px solid var(--kt-border);
}

.log-toolbar strong {
  font-size: var(--kt-fs-sm);
}

.log-toolbar span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.log-toolbar input {
  width: min(220px, 38%);
  min-width: 0;
  margin-left: auto;
  padding: 5px 7px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.session-console {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 6px 0 10px;
  background: color-mix(in srgb, var(--kt-surface-2) 64%, transparent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.console-empty {
  height: 100%;
  min-height: 160px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-sm);
}

.console-empty > span {
  color: var(--kt-accent);
  font-weight: 800;
}

.console-empty p {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.console-line {
  display: grid;
  grid-template-columns: 52px minmax(0, 1fr);
  gap: 7px;
  padding: 1px 10px;
  color: var(--kt-text-dim);
  line-height: 1.5;
}

.console-line.stderr {
  color: var(--kt-danger);
}

.console-line.system {
  color: var(--kt-accent);
}

.line-number {
  color: var(--kt-text-muted);
  text-align: right;
  user-select: none;
  font-variant-numeric: tabular-nums;
}

.line-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.session-error {
  padding: 7px 11px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-top: 1px solid color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1080px) {
  .session-head {
    align-items: flex-start;
    padding-block: 6px;
  }

  .debug-actions button {
    padding-inline: 6px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .loading-ring {
    animation: none;
  }
}
</style>
