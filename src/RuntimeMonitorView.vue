<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import { api } from "./api";
import ToolIcon from "./components/ToolIcon.vue";

defineOptions({ name: "RuntimeMonitorView" });
import { useToast } from "./composables/useToast";
import {
  filterRuntimeStatuses,
  runtimeFilterCounts,
  runtimeMemoryShare,
  runtimeState,
  runtimeStateLabel,
  runtimeStateTag,
  runtimeWindowLabel,
  sortRuntimeStatuses,
  summarizeRuntime,
  type RuntimeFilter,
} from "./lib/runtimeMonitor";
import { formatBytes } from "./lib/systemInfo";
import type { PluginRuntimeStatus } from "./types";

const REFRESH_MS = 2000;
const FILTER_DEFS: { key: RuntimeFilter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "visible", label: "运行中" },
  { key: "background", label: "后台运行" },
  { key: "idle", label: "未运行" },
];

const { message: toast, type: toastType, show: showToast } = useToast();

const statuses = shallowRef<PluginRuntimeStatus[]>([]);
const loading = ref(true);
const refreshing = ref(false);
const error = ref("");
const filter = ref<RuntimeFilter>("all");
const updatedAt = ref<number | null>(null);
const closing = ref("");
let timer: number | undefined;
let request = 0;
let inFlight = false;
let disposed = false;

const summary = computed(() => summarizeRuntime(statuses.value));
const counts = computed(() => runtimeFilterCounts(statuses.value));
const filters = computed(() =>
  FILTER_DEFS.map((definition) => ({ ...definition, count: counts.value[definition.key] })),
);
const maxMemory = computed(() => Math.max(1, ...statuses.value.map((item) => item.memoryBytes)));
const filtered = computed(() =>
  filterRuntimeStatuses(sortRuntimeStatuses(statuses.value), filter.value),
);
const updatedLabel = computed(() => {
  if (!updatedAt.value) return "等待首次采样…";
  const time = new Date(updatedAt.value).toLocaleTimeString("zh-CN", { hour12: false });
  return `更新于 ${time}`;
});

async function refresh(silent = false) {
  if (disposed || inFlight) return;
  inFlight = true;
  const current = ++request;
  if (!silent) refreshing.value = true;
  try {
    const list = await api.pluginRuntimeStatus();
    if (disposed || current !== request) return;
    statuses.value = list;
    updatedAt.value = Date.now();
    error.value = "";
  } catch (reason) {
    if (disposed || current !== request) return;
    error.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    inFlight = false;
    if (!disposed) {
      loading.value = false;
      refreshing.value = false;
    }
  }
}

function startTimer() {
  if (disposed || timer !== undefined) return;
  timer = window.setInterval(() => {
    void refresh(true);
  }, REFRESH_MS);
}

function stopTimer() {
  if (timer !== undefined) {
    window.clearInterval(timer);
    timer = undefined;
  }
}

function onVisibilityChange() {
  if (document.hidden) {
    stopTimer();
  } else {
    void refresh(true);
    startTimer();
  }
}

function memoryShare(item: PluginRuntimeStatus): number {
  return runtimeMemoryShare(item, maxMemory.value);
}

async function closeRuntime(item: PluginRuntimeStatus) {
  if (closing.value) return;
  closing.value = item.id;
  try {
    const closed = await api.pluginRuntimeClose(item.id);
    showToast(closed > 0 ? `已关闭「${item.name}」的 ${closed} 个窗口` : `已关闭「${item.name}」`);
    await refresh(true);
  } catch (reason) {
    showToast(reason instanceof Error ? reason.message : String(reason), "err");
  } finally {
    closing.value = "";
  }
}

onMounted(async () => {
  await refresh();
  if (disposed) return;
  if (!document.hidden) startTimer();
  document.addEventListener("visibilitychange", onVisibilityChange);
});

onBeforeUnmount(() => {
  disposed = true;
  request += 1;
  document.removeEventListener("visibilitychange", onVisibilityChange);
  stopTimer();
});
</script>

<template>
  <div class="view">
    <header class="view-head">
      <div class="view-heading">
        <h1 class="view-title">资源监控</h1>
        <p class="view-sub">监控运行中与后台运行的插件，以及它们占用的内存、CPU 与进程。</p>
      </div>
      <div class="view-actions">
        <span class="monitor-updated">{{ updatedLabel }}</span>
        <button
          class="btn ghost icon monitor-icon-btn"
          :class="{ spinning: refreshing }"
          type="button"
          :disabled="refreshing"
          title="立即刷新"
          aria-label="立即刷新"
          @click="refresh()"
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <polyline points="21 4 21 10 15 10" />
            <path d="M19.6 15a8 8 0 1 1-1.9-8.3L21 10" />
          </svg>
        </button>
      </div>
    </header>

    <div class="view-body">
      <div class="view-inner monitor">
        <div v-if="error" class="monitor-error" role="alert">
          <span class="monitor-error-text">资源采样失败：{{ error }}</span>
          <button class="btn sm ghost" type="button" @click="refresh()">重试</button>
        </div>

        <div class="monitor-stats" aria-label="资源汇总">
          <div class="monitor-stat">
            <span class="stat-label">运行中</span>
            <span class="stat-value">{{ summary.visible }}</span>
            <span class="stat-hint">有可见窗口的插件</span>
          </div>
          <div class="monitor-stat">
            <span class="stat-label">后台运行</span>
            <span class="stat-value">{{ summary.background }}</span>
            <span class="stat-hint">仅隐藏窗口 / 后台任务</span>
          </div>
          <div class="monitor-stat">
            <span class="stat-label">内存占用</span>
            <span class="stat-value">{{
              formatBytes(summary.memoryBytes, { compact: false })
            }}</span>
            <span class="stat-hint">共 {{ summary.active }} 个活动插件</span>
          </div>
          <div class="monitor-stat">
            <span class="stat-label">CPU 占用</span>
            <span class="stat-value">{{ summary.cpuPercent.toFixed(1) }}%</span>
            <span class="stat-hint">{{ summary.processCount }} 个进程</span>
          </div>
        </div>

        <div class="monitor-toolbar">
          <div class="monitor-filters" role="group" aria-label="运行状态筛选">
            <button
              v-for="item in filters"
              :key="item.key"
              class="monitor-filter"
              :class="{ active: filter === item.key }"
              type="button"
              :aria-pressed="filter === item.key"
              @click="filter = item.key"
            >
              {{ item.label }}
              <span class="monitor-filter-count">{{ item.count }}</span>
            </button>
          </div>
          <span class="monitor-auto">每 2 秒自动刷新 · 页面不可见时暂停</span>
        </div>

        <div v-if="loading" class="skeleton">
          <div v-for="n in 3" :key="n" class="skeleton-row" />
        </div>

        <div v-else-if="!filtered.length" class="empty">
          <div class="empty-ico">&#xe9d9;</div>
          <div class="empty-title">
            {{ statuses.length ? "没有符合筛选条件的插件" : "暂无插件运行信息" }}
          </div>
          <div class="empty-desc">
            {{
              statuses.length
                ? "切换上方的运行状态筛选查看其他插件。"
                : "打开插件窗口或后台任务后，这里会显示它们的资源占用。"
            }}
          </div>
        </div>

        <div v-else class="monitor-list">
          <article
            v-for="item in filtered"
            :key="item.id"
            class="monitor-row"
            :class="{ idle: !item.running }"
          >
            <span class="monitor-ico">
              <ToolIcon :plugin-id="item.id" :name="item.name" />
            </span>

            <div class="monitor-main">
              <div class="monitor-title">
                <span class="monitor-name">{{ item.name }}</span>
                <span class="tag" :class="runtimeStateTag(runtimeState(item))">
                  {{ runtimeStateLabel(runtimeState(item)) }}
                </span>
                <span v-if="item.visible && item.background" class="tag on">含后台任务</span>
              </div>
              <span class="monitor-id">{{ item.id }}</span>
              <div v-if="item.windows.length" class="monitor-windows">
                <span
                  v-for="(win, index) in item.windows"
                  :key="`${win.label}-${index}`"
                  class="monitor-chip"
                  :title="win.label"
                >
                  {{ runtimeWindowLabel(win.kind) }}
                </span>
              </div>
            </div>

            <div class="monitor-usage">
              <div class="monitor-metrics">
                <span class="metric">
                  <span class="metric-k">内存</span>
                  <span class="metric-v">{{
                    formatBytes(item.memoryBytes, { compact: false })
                  }}</span>
                </span>
                <span class="metric">
                  <span class="metric-k">CPU</span>
                  <span class="metric-v">{{ item.cpuPercent.toFixed(1) }}%</span>
                </span>
                <span class="metric">
                  <span class="metric-k">进程</span>
                  <span class="metric-v">{{ item.processCount }}</span>
                </span>
                <span v-if="item.sidecarPid" class="metric">
                  <span class="metric-k">Sidecar</span>
                  <span class="metric-v">PID {{ item.sidecarPid }}</span>
                </span>
              </div>
              <div v-if="item.running" class="monitor-bar" aria-hidden="true">
                <span :style="{ width: `${memoryShare(item)}%` }" />
              </div>
            </div>

            <button
              v-if="item.running"
              class="btn ghost icon monitor-close"
              type="button"
              :disabled="closing === item.id"
              :title="`关闭「${item.name}」的所有窗口与原生进程`"
              :aria-label="`关闭「${item.name}」`"
              @click="closeRuntime(item)"
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M18.36 6.64a9 9 0 1 1-12.73 0" />
                <path d="M12 2v10" />
              </svg>
            </button>
          </article>
        </div>
      </div>
    </div>
    <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
  </div>
</template>

<style scoped>
.monitor {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
}
.monitor-updated {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.monitor-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-3);
  color: var(--kt-danger);
  background: var(--kt-surface);
  border: 1px solid var(--kt-danger);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}
.monitor-stats {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--kt-space-3);
}
.monitor-stat {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.stat-label {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.stat-value {
  font-size: var(--kt-fs-2xl);
  font-weight: 650;
  line-height: 1.25;
  font-variant-numeric: tabular-nums;
}
.stat-hint {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}
.monitor-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: var(--kt-space-3);
}
.monitor-filters {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-1);
}
.monitor-filter {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-sm);
  cursor: pointer;
  transition:
    background var(--kt-dur-fast) linear,
    color var(--kt-dur-fast) linear,
    border-color var(--kt-dur-fast) linear;
}
.monitor-filter:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.monitor-filter.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
  font-weight: 600;
}
.monitor-filter-count {
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  opacity: 0.8;
}
.monitor-auto {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.monitor-list {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
}
.monitor-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-3) var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.monitor-row.idle {
  background: var(--kt-surface-2);
}
.monitor-row.idle .monitor-ico {
  opacity: 0.65;
}
.monitor-ico {
  flex: 0 0 auto;
  display: inline-flex;
  font-size: 30px;
}
.monitor-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.monitor-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-2);
}
.monitor-name {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-md);
  font-weight: 600;
}
.monitor-id {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.monitor-windows {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 2px;
}
.monitor-chip {
  padding: 0 6px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
}
.monitor-row.idle .monitor-chip {
  opacity: 0.7;
}
.monitor-usage {
  flex: 0 0 250px;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.monitor-metrics {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 2px var(--kt-space-3);
}
.metric {
  display: inline-flex;
  align-items: baseline;
  gap: 4px;
  white-space: nowrap;
}
.metric-k {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.metric-v {
  font-size: var(--kt-fs-sm);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.monitor-row.idle .metric-v {
  color: var(--kt-text-muted);
  font-weight: 400;
}
.monitor-bar {
  height: 4px;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
}
.monitor-bar > span {
  display: block;
  height: 100%;
  background: var(--kt-accent);
  border-radius: inherit;
  transition: width var(--kt-dur) var(--kt-ease);
}
.btn.monitor-icon-btn,
.btn.monitor-close {
  width: 32px;
  height: 32px;
  flex: 0 0 auto;
  color: var(--kt-text-dim);
}
.btn.monitor-icon-btn:hover:not(:disabled),
.btn.monitor-close:hover:not(:disabled) {
  color: var(--kt-text);
}
.btn.monitor-close:hover:not(:disabled) {
  color: var(--kt-danger);
  border-color: var(--kt-danger);
}
.monitor-icon-btn svg,
.monitor-close svg {
  width: 16px;
  height: 16px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.monitor-icon-btn.spinning svg {
  animation: monitor-spin 0.8s linear infinite;
}
@keyframes monitor-spin {
  to {
    transform: rotate(360deg);
  }
}
@media (prefers-reduced-motion: reduce) {
  .monitor-icon-btn.spinning svg {
    animation: none;
  }
}

@media (max-width: 900px) {
  .monitor-stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .monitor-usage {
    flex-basis: 200px;
  }
}
@media (max-width: 640px) {
  .monitor-row {
    flex-wrap: wrap;
  }
  .monitor-usage {
    flex-basis: 100%;
  }
  .monitor-metrics {
    justify-content: flex-start;
  }
}
</style>
