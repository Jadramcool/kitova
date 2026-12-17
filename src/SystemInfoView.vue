<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "./api";
import ToolIcon from "./components/ToolIcon.vue";
import DisplayCard from "./components/system-info/DisplayCard.vue";
import GpuCard from "./components/system-info/GpuCard.vue";
import NetworkSpeedTest from "./components/system-info/NetworkSpeedTest.vue";
import {
  batteryEstimateLabel,
  batteryPowerLabel,
  batterySourceLabel,
  batteryStateLabel,
  buildSparkline,
  buildSystemInfoSummary,
  formatBatteryEstimate,
  formatBatteryHealth,
  formatBatteryPower,
  formatBytes,
  formatClock,
  formatFrequency,
  formatLinkSpeed,
  formatRate,
  formatUptime,
  loadLabel,
  loadTone,
  sortDisks,
} from "./lib/systemInfo";
import type { SystemInfoSnapshot } from "./types/systemInfo";

/**
 * 系统信息独立窗口（`index.html#/system-info`）。
 *
 * 页面只消费宿主采样结果：资源数据不落盘、不出本机；关闭窗口时宿主隐藏
 * WebView，下次打开立即显示上一帧，再由这里拉取最新数据。
 */

const REFRESH_MS = 3_000;
const AUTO_REFRESH_KEY = "kitova.systemInfo.autoRefresh";

const systemWindow = getCurrentWindow();
const snapshot = shallowRef<SystemInfoSnapshot | null>(null);
const loading = ref(true);
const requestInFlight = ref(false);
const manualRefreshing = ref(false);
const error = ref("");
const maximized = ref(false);
const autoRefresh = ref(localStorage.getItem(AUTO_REFRESH_KEY) !== "0");
const compactLayout = ref(false);
const copyState = ref<"idle" | "copying" | "copied" | "error">("idle");
const copiedAtLabel = ref("");
const memoryView = ref<"summary" | "processes">("summary");
const cpuHistory = ref<number[]>([]);

let requestToken = 0;
let refreshTimer: number | undefined;
let unlistenResize: (() => void) | undefined;
let compactMedia: MediaQueryList | undefined;
let pendingManualRefresh = false;
let disposed = false;

const disks = computed(() => sortDisks(snapshot.value?.disks ?? []));
const gpus = computed(() => snapshot.value?.gpus ?? []);
const networks = computed(() => snapshot.value?.networks ?? []);
const displays = computed(() => snapshot.value?.displays ?? []);
const memoryConsumers = computed(() => snapshot.value?.memoryConsumers ?? []);
const sampledLabel = computed(() => formatClock(snapshot.value?.sampledAtMs ?? 0));
const cpuPercent = computed(
  () => snapshot.value?.cpu.utilityPercent ?? snapshot.value?.cpu.busyPercent ?? 0,
);
const cpuMetricLabel = computed(() =>
  snapshot.value?.cpu.utilityPercent === null ? "忙碌时间" : "性能容量",
);
const cpuTone = computed(() => loadTone(cpuPercent.value));
const cpuSparkline = computed(() => buildSparkline(cpuHistory.value));
const memoryTone = computed(() => loadTone(snapshot.value?.memory.usagePercent ?? 0));
const batteryChargePercent = computed(() =>
  clampPercent(snapshot.value?.battery.chargePercent ?? 0),
);
const batteryDetails = computed(() => {
  const battery = snapshot.value?.battery;
  if (!battery) return null;
  return {
    powerLabel: batteryPowerLabel(battery),
    powerValue: formatBatteryPower(battery),
    estimateLabel: batteryEstimateLabel(battery),
    estimateValue: formatBatteryEstimate(battery),
    healthValue: formatBatteryHealth(battery.healthPercent),
    sourceValue: batterySourceLabel(battery),
  };
});
const copyLabel = computed(() => {
  if (copyState.value === "copying") return "复制中";
  if (copyState.value === "copied") return "再复制";
  return "复制摘要";
});
const copyStatus = computed(() => {
  if (copyState.value === "copied") return `摘要已复制 · ${copiedAtLabel.value}`;
  if (copyState.value === "error") return "复制失败，请检查剪贴板是否被占用后重试";
  return "";
});

function errorMessage(value: unknown): string {
  const text = value instanceof Error ? value.message : String(value);
  return text.replace(/^Error:\s*/i, "").trim() || "读取系统信息失败";
}

function clampPercent(value: number): number {
  return Math.min(100, Math.max(0, Number.isFinite(value) ? value : 0));
}

async function load(initial = false, manual = false) {
  if (requestInFlight.value) {
    if (manual) pendingManualRefresh = true;
    return;
  }
  const token = ++requestToken;
  if (initial) loading.value = true;
  requestInFlight.value = true;
  manualRefreshing.value = manual;
  try {
    const next = await api.systemInfoSnapshot();
    if (disposed || token !== requestToken) return;
    snapshot.value = next;
    const nextCpu = next.cpu.utilityPercent ?? next.cpu.busyPercent;
    cpuHistory.value = [...cpuHistory.value, nextCpu].slice(-60);
    error.value = "";
  } catch (e) {
    if (disposed || token !== requestToken) return;
    // 有上一帧时保留它，并明确标为「上次数据」；不能用空白替换有效信息
    error.value = errorMessage(e);
  } finally {
    if (!disposed && token === requestToken) {
      loading.value = false;
      requestInFlight.value = false;
      manualRefreshing.value = false;
      if (pendingManualRefresh) {
        pendingManualRefresh = false;
        void load(false, true);
      }
    }
  }
}

function refreshManually() {
  void load(false, true);
}

function startTimer() {
  stopTimer();
  if (disposed || !autoRefresh.value) return;
  refreshTimer = window.setInterval(() => {
    if (!disposed && !document.hidden && !requestInFlight.value) void load();
  }, REFRESH_MS);
}

function stopTimer() {
  if (refreshTimer !== undefined) {
    window.clearInterval(refreshTimer);
    refreshTimer = undefined;
  }
}

function toggleAutoRefresh() {
  autoRefresh.value = !autoRefresh.value;
  localStorage.setItem(AUTO_REFRESH_KEY, autoRefresh.value ? "1" : "0");
  if (autoRefresh.value) {
    startTimer();
    void load();
  } else {
    stopTimer();
  }
}

function onVisibilityChange() {
  if (document.hidden) {
    stopTimer();
    return;
  }
  if (autoRefresh.value) startTimer();
  void load();
}

function onWindowFocus() {
  if (!document.hidden && !requestInFlight.value) void load();
}

function onKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (
    event.ctrlKey &&
    event.altKey &&
    !event.shiftKey &&
    (event.code === "KeyC" || event.key.toLowerCase() === "c")
  ) {
    event.preventDefault();
    void copySummary();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    closeWindow();
    return;
  }
  if (event.key === "F5") {
    event.preventDefault();
    refreshManually();
    return;
  }
  if (
    event.key === " " &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.metaKey &&
    !(event.target instanceof HTMLButtonElement)
  ) {
    event.preventDefault();
    toggleAutoRefresh();
  }
}

async function writeClipboardText(text: string) {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return;
    } catch {
      // Clipboard API 被拒绝时继续走 DOM 回退，不把焦点丢失当成唯一结果。
    }
  }

  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
  document.body.appendChild(area);
  area.select();
  const copied = document.execCommand("copy");
  area.remove();
  if (!copied) throw new Error("当前窗口无法写入剪贴板");
}

async function copySummary() {
  if (!snapshot.value || copyState.value === "copying") return;
  copyState.value = "copying";
  try {
    await writeClipboardText(buildSystemInfoSummary(snapshot.value));
    copiedAtLabel.value = formatClock(Date.now());
    copyState.value = "copied";
  } catch {
    copyState.value = "error";
  }
}

async function syncMaximized() {
  try {
    maximized.value = await systemWindow.isMaximized();
  } catch {
    maximized.value = false;
  }
}

function syncCompactLayout() {
  compactLayout.value = compactMedia?.matches ?? false;
}

function minimizeWindow() {
  systemWindow.minimize().catch(() => {});
}

function toggleMaximize() {
  systemWindow.toggleMaximize().catch(() => {});
}

function closeWindow() {
  systemWindow.close().catch(() => {});
}

onMounted(async () => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("focus", onWindowFocus);
  document.addEventListener("visibilitychange", onVisibilityChange);
  compactMedia = window.matchMedia("(max-width: 900px)");
  compactMedia.addEventListener("change", syncCompactLayout);
  syncCompactLayout();

  await syncMaximized();
  if (disposed) return;
  const stopResize = await systemWindow.onResized(() => {
    if (disposed) return;
    void syncMaximized();
    syncCompactLayout();
  });
  if (disposed) {
    stopResize();
    return;
  }
  unlistenResize = stopResize;

  startTimer();
  await load(true);
});

onBeforeUnmount(() => {
  disposed = true;
  stopTimer();
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("focus", onWindowFocus);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  compactMedia?.removeEventListener("change", syncCompactLayout);
  unlistenResize?.();
});
</script>

<template>
  <div class="panel" :class="{ compact: compactLayout }">
    <header class="shell-top" data-tauri-drag-region>
      <span class="top-ico" aria-hidden="true">
        <ToolIcon plugin-id="system" feature-id="sysinfo" />
      </span>
      <h1 class="top-title" data-tauri-drag-region>系统信息</h1>
      <span v-if="snapshot" class="host-chip" data-tauri-drag-region>{{ snapshot.hostName }}</span>
      <span class="sampling-state" :class="{ paused: !autoRefresh }" data-tauri-drag-region>
        <span class="state-dot" aria-hidden="true" />
        {{ autoRefresh ? "实时采样" : "采样已暂停" }}
      </span>
      <span class="top-spacer" data-tauri-drag-region />
      <button
        class="win-btn"
        type="button"
        title="最小化"
        aria-label="最小化"
        @click="minimizeWindow"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8h9" /></svg>
      </button>
      <button
        class="win-btn"
        type="button"
        :title="maximized ? '还原' : '最大化'"
        :aria-label="maximized ? '还原' : '最大化'"
        @click="toggleMaximize"
      >
        <svg v-if="!maximized" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3.5" y="3.5" width="9" height="9" rx="1.2" />
        </svg>
        <svg v-else viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3" y="5.5" width="7.5" height="7.5" rx="1.2" />
          <path
            d="M5.8 5.5V4.2a1.2 1.2 0 0 1 1.2-1.2h5.8a1.2 1.2 0 0 1 1.2 1.2v5.8a1.2 1.2 0 0 1-1.2 1.2h-1.3"
          />
        </svg>
      </button>
      <button
        class="win-btn close"
        type="button"
        title="关闭（Esc）"
        aria-label="关闭"
        @click="closeWindow"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" />
        </svg>
      </button>
    </header>

    <main class="shell-main">
      <div v-if="error && snapshot" class="notice err" role="alert">
        <span class="notice-ico" aria-hidden="true">&#xe7ba;</span>
        <span class="notice-text">刷新失败，当前显示 {{ sampledLabel }} 的数据：{{ error }}</span>
        <button class="notice-btn" type="button" @click="load()">重试</button>
      </div>

      <div v-if="loading" class="loading-state" aria-label="正在读取系统信息">
        <div class="loading-device skeleton" />
        <div class="loading-grid">
          <div class="loading-block skeleton" />
          <div class="loading-block skeleton" />
        </div>
      </div>

      <div v-else-if="!snapshot" class="failure-state">
        <div class="failure-ico" aria-hidden="true">&#xe7ba;</div>
        <h2>暂时无法读取系统信息</h2>
        <p>{{ error }}</p>
        <p class="privacy-note">系统数据只在本机读取，不会上传；仅在本机保存刷新偏好。</p>
        <button
          class="btn primary"
          type="button"
          :disabled="requestInFlight"
          @click="load(true, true)"
        >
          {{ requestInFlight ? "正在重试…" : "重新读取" }}
        </button>
      </div>

      <div v-else class="content">
        <section class="device-strip" aria-label="设备概况">
          <div class="device-mark" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <rect x="3" y="4" width="18" height="13" rx="2.2" />
              <path d="M8 21h8M12 17v4" />
            </svg>
          </div>
          <div class="device-copy">
            <h2>{{ snapshot.hostName }}</h2>
            <p>
              {{ snapshot.osName }}
              <span class="dot-sep">·</span>
              {{ snapshot.osVersion }}
            </p>
          </div>
          <dl class="device-facts">
            <div>
              <dt>已运行</dt>
              <dd>{{ formatUptime(snapshot.uptimeSecs) }}</dd>
            </div>
            <div>
              <dt>架构</dt>
              <dd>{{ snapshot.architecture }}</dd>
            </div>
            <div>
              <dt>上次采样</dt>
              <dd>{{ sampledLabel }}</dd>
            </div>
          </dl>
          <div class="summary-action">
            <button
              class="btn sm copy-summary"
              type="button"
              :disabled="copyState === 'copying'"
              title="复制可分享的系统摘要（Ctrl+Alt+C）"
              @click="copySummary"
            >
              <svg v-if="copyState === 'copied'" viewBox="0 0 16 16" aria-hidden="true">
                <path d="m3.5 8.2 2.8 2.8 6.2-6.2" />
              </svg>
              <svg v-else viewBox="0 0 16 16" aria-hidden="true">
                <rect x="5.5" y="4.5" width="7" height="8" rx="1.2" />
                <path
                  d="M10.5 4.5V3.3A1.3 1.3 0 0 0 9.2 2H4.3A1.3 1.3 0 0 0 3 3.3v7.2a1.3 1.3 0 0 0 1.3 1.3h1.2"
                />
              </svg>
              {{ copyLabel }}
            </button>
            <span
              v-if="copyStatus"
              class="copy-status"
              :class="copyState"
              role="status"
              aria-live="polite"
            >
              {{ copyStatus }}
            </span>
          </div>
        </section>

        <div v-if="snapshot.warnings.length" class="notice warning" role="status">
          <span class="notice-ico" aria-hidden="true">&#xe7ba;</span>
          <span>{{ snapshot.warnings.join("；") }}</span>
        </div>

        <header class="section-head resource-section-head">
          <div>
            <h2>实时资源</h2>
            <p>
              {{ autoRefresh ? "自动刷新 · 每 1 秒" : "自动刷新已暂停 · 数据停在上一帧" }}
            </p>
          </div>
          <div class="section-actions">
            <button
              class="quiet-btn"
              type="button"
              :aria-pressed="autoRefresh"
              :title="autoRefresh ? '暂停自动刷新（空格）' : '恢复自动刷新（空格）'"
              @click="toggleAutoRefresh"
            >
              <span class="pause-ico" aria-hidden="true">{{ autoRefresh ? "Ⅱ" : "▶" }}</span>
              {{ autoRefresh ? "每 1 秒" : "已暂停" }}
            </button>
            <button
              class="quiet-btn"
              type="button"
              :disabled="manualRefreshing"
              :aria-busy="manualRefreshing"
              title="刷新（F5）"
              @click="refreshManually"
            >
              <svg
                class="refresh-ico"
                :class="{ spinning: manualRefreshing }"
                viewBox="0 0 16 16"
                aria-hidden="true"
              >
                <path d="M13 6.2A5.1 5.1 0 1 0 13.2 10" />
                <path d="M13.2 3.6v3.1H10" />
              </svg>
              刷新
            </button>
          </div>
        </header>

        <section class="workspace">
          <article class="resource-card cpu-card" aria-labelledby="cpu-heading">
            <header class="resource-head">
              <span class="resource-ico" aria-hidden="true">
                <svg viewBox="0 0 20 20">
                  <rect x="5" y="5" width="10" height="10" rx="1.7" />
                  <path
                    d="M8 2.8v2.1M12 2.8v2.1M8 15.1v2.1M12 15.1v2.1M2.8 8h2.1M2.8 12h2.1M15.1 8h2.1M15.1 12h2.1"
                  />
                </svg>
              </span>
              <div class="resource-title">
                <h3 id="cpu-heading">处理器</h3>
                <p :title="snapshot.cpu.brand || '未报告型号'">
                  {{ snapshot.cpu.brand || "未报告处理器型号" }}
                </p>
              </div>
              <span class="kernel-pair mono">
                {{ snapshot.cpu.physicalCores }} 核 / {{ snapshot.cpu.logicalCores }} 线程
              </span>
            </header>

            <div class="cpu-hero">
              <div
                class="resource-ring"
                :class="cpuTone"
                :style="{ '--pct': clampPercent(cpuPercent) }"
                role="progressbar"
                :aria-label="`CPU ${cpuMetricLabel}`"
                :aria-valuenow="clampPercent(cpuPercent)"
                aria-valuemin="0"
                aria-valuemax="100"
              >
                <span class="ring-copy">
                  <strong>{{ cpuPercent.toFixed(1) }}%</strong>
                  <small>{{ cpuMetricLabel }}</small>
                </span>
              </div>
              <div class="cpu-kpis">
                <div class="metric-tile">
                  <span class="metric-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path d="M2.5 11.5 5.7 8l2.2 2.1L13.5 4" />
                      <path d="M9.8 4h3.7v3.7" />
                    </svg>
                  </span>
                  <span
                    ><b>{{ formatFrequency(snapshot.cpu.currentFrequencyMhz) }}</b
                    ><small>当前频率</small></span
                  >
                </div>
                <div class="metric-tile" title="RAPL / Energy Meter CPU 封装功耗">
                  <span class="metric-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path d="M8.8 1.8 3.9 8.7h3.5l-.5 5.5 5-7.2H8.4z" />
                    </svg>
                  </span>
                  <span
                    ><b>{{
                      snapshot.cpu.powerWatts === null
                        ? "未报告"
                        : `${snapshot.cpu.powerWatts.toFixed(1)} W`
                    }}</b
                    ><small>封装功耗</small></span
                  >
                </div>
                <div class="metric-tile" title="Windows ACPI 热区读数">
                  <span class="metric-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path d="M6.4 9.1V3.6a1.6 1.6 0 0 1 3.2 0v5.5a3 3 0 1 1-3.2 0Z" />
                      <path d="M8 5.3v5" />
                    </svg>
                  </span>
                  <span
                    ><b>{{
                      snapshot.cpu.temperatureC === null
                        ? "未报告"
                        : `${snapshot.cpu.temperatureC.toFixed(0)}°C`
                    }}</b
                    ><small>ACPI 温度</small></span
                  >
                </div>
                <div class="metric-tile">
                  <span class="metric-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path d="M1.8 8h2l1.6-3.6 2.2 7 2.1-5 1.4 1.6h3.1" />
                    </svg>
                  </span>
                  <span
                    ><b>{{ snapshot.cpu.busyPercent.toFixed(1) }}%</b><small>忙碌时间</small></span
                  >
                </div>
              </div>
            </div>

            <div class="cpu-trend">
              <svg viewBox="0 0 300 34" preserveAspectRatio="none" aria-hidden="true">
                <path class="spark-area" :d="cpuSparkline.area" />
                <path class="spark-line" :d="cpuSparkline.line" />
              </svg>
              <span class="status-pill" :class="cpuTone">
                {{ loadLabel(cpuPercent) }}
              </span>
            </div>
          </article>

          <article class="resource-card memory-card" aria-labelledby="memory-heading">
            <header class="resource-head">
              <span class="resource-ico" aria-hidden="true">
                <svg viewBox="0 0 20 20">
                  <rect x="2.8" y="6" width="14.4" height="8" rx="1.7" />
                  <path d="M6 14v2M10 14v2M14 14v2M6 8.8v2.4M10 8.8v2.4M14 8.8v2.4" />
                </svg>
              </span>
              <div class="resource-title">
                <h3 id="memory-heading">内存</h3>
                <p>共 {{ formatBytes(snapshot.memory.totalBytes) }}</p>
              </div>
              <div class="memory-tabs" role="tablist" aria-label="内存信息视图">
                <button
                  type="button"
                  role="tab"
                  aria-controls="memory-summary-panel"
                  :aria-selected="memoryView === 'summary'"
                  @click="memoryView = 'summary'"
                >
                  概况
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-controls="memory-processes-panel"
                  :aria-selected="memoryView === 'processes'"
                  @click="memoryView = 'processes'"
                >
                  Top 3
                </button>
              </div>
            </header>

            <div
              v-if="memoryView === 'summary'"
              id="memory-summary-panel"
              role="tabpanel"
              class="memory-summary"
            >
              <div
                class="resource-ring"
                :class="memoryTone"
                :style="{ '--pct': clampPercent(snapshot.memory.usagePercent) }"
                role="progressbar"
                aria-label="内存使用率"
                :aria-valuenow="clampPercent(snapshot.memory.usagePercent)"
                aria-valuemin="0"
                aria-valuemax="100"
              >
                <span class="ring-copy">
                  <strong>{{ snapshot.memory.usagePercent.toFixed(0) }}%</strong>
                  <small>已使用</small>
                </span>
              </div>
              <div class="memory-copy">
                <strong>
                  {{ formatBytes(snapshot.memory.usedBytes) }}
                  <small>/ {{ formatBytes(snapshot.memory.totalBytes) }}</small>
                </strong>
                <span>{{ formatBytes(snapshot.memory.availableBytes) }} 可用</span>
                <div class="memory-stack">
                  <i
                    class="used"
                    :style="{ width: `${clampPercent(snapshot.memory.usagePercent)}%` }"
                  />
                </div>
              </div>
            </div>

            <div v-if="memoryView === 'summary'" class="memory-facts" aria-hidden="false">
              <span
                ><b>{{ formatBytes(snapshot.memory.usedBytes) }}</b
                >已使用</span
              >
              <span
                ><b>{{ formatBytes(snapshot.memory.availableBytes) }}</b
                >可用</span
              >
              <span>
                <b>
                  {{
                    snapshot.memory.swapTotalBytes
                      ? formatBytes(snapshot.memory.swapUsedBytes)
                      : "未启用"
                  }}
                </b>
                交换文件
              </span>
            </div>

            <div
              v-else
              id="memory-processes-panel"
              role="tabpanel"
              class="memory-processes"
              aria-live="polite"
            >
              <div
                v-for="process in memoryConsumers"
                :key="`${process.pid}-${process.name}`"
                class="memory-process"
              >
                <span class="process-name" :title="process.name">{{ process.name }}</span>
                <span class="process-pid">PID {{ process.pid }}</span>
                <span class="process-memory">{{ formatBytes(process.memoryBytes) }}</span>
                <span class="process-bar" aria-hidden="true">
                  <i
                    :style="{
                      width: `${(process.memoryBytes / (memoryConsumers[0]?.memoryBytes || 1)) * 100}%`,
                    }"
                  />
                </span>
              </div>
              <div v-if="memoryConsumers.length === 0" class="inline-empty">
                暂时没有读取到进程占用。
              </div>
              <p class="process-refresh-note">每 5 秒更新 · 点击“概况”返回总览</p>
            </div>
          </article>
        </section>

        <article
          v-if="snapshot.battery.present && batteryDetails"
          class="battery-card"
          aria-labelledby="battery-heading"
        >
          <header class="battery-head">
            <span class="resource-ico battery-ico" aria-hidden="true">
              <svg viewBox="0 0 20 20">
                <rect x="2.5" y="5.5" width="13.5" height="9" rx="2" />
                <path d="M18 8.5v3" />
                <path d="M5.5 8.4h5.8v3.2H5.5z" />
              </svg>
            </span>
            <div class="resource-title">
              <h3 id="battery-heading">电池</h3>
              <p>{{ batteryStateLabel(snapshot.battery) }}</p>
            </div>
            <span
              class="battery-source-chip"
              :class="{ external: snapshot.battery.acOnline === true }"
            >
              {{ batteryDetails.sourceValue }}
            </span>
          </header>

          <div class="battery-content">
            <div class="battery-level">
              <div
                class="battery-level-copy"
                role="progressbar"
                aria-label="电池电量"
                :aria-valuenow="batteryChargePercent"
                aria-valuemin="0"
                aria-valuemax="100"
              >
                <span class="battery-shell" aria-hidden="true">
                  <i class="battery-fill" :style="{ width: `${batteryChargePercent}%` }" />
                  <b class="battery-cap" />
                </span>
                <strong>{{ snapshot.battery.chargePercent ?? "?" }}<small>%</small></strong>
                <span>当前电量</span>
              </div>
            </div>

            <dl class="battery-stat-grid">
              <div class="battery-stat">
                <dt>
                  <span class="battery-stat-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path d="M8.8 1.8 3.9 8.7h3.5l-.5 5.5 5-7.2H8.4z" />
                    </svg>
                  </span>
                  {{ batteryDetails.powerLabel }}
                </dt>
                <dd>{{ batteryDetails.powerValue }}</dd>
              </div>
              <div class="battery-stat">
                <dt>
                  <span class="battery-stat-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <circle cx="8" cy="8" r="5.5" />
                      <path d="M8 4.7v3.6l2.4 1.4" />
                    </svg>
                  </span>
                  {{ batteryDetails.estimateLabel }}
                </dt>
                <dd>{{ batteryDetails.estimateValue }}</dd>
              </div>
              <div
                class="battery-stat"
                :title="
                  snapshot.battery.designCapacityMwh && snapshot.battery.fullChargeCapacityMwh
                    ? `满充容量 ${(snapshot.battery.fullChargeCapacityMwh / 1000).toFixed(1)} Wh / 设计容量 ${(snapshot.battery.designCapacityMwh / 1000).toFixed(1)} Wh`
                    : undefined
                "
              >
                <dt>
                  <span class="battery-stat-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path
                        d="M8 13.2S3.1 10.4 3.1 6.6a2.7 2.7 0 0 1 4.9-1.5A2.7 2.7 0 0 1 12.9 6.6C12.9 10.4 8 13.2 8 13.2Z"
                      />
                    </svg>
                  </span>
                  健康度
                </dt>
                <dd>{{ batteryDetails.healthValue }}</dd>
              </div>
              <div class="battery-stat">
                <dt>
                  <span class="battery-stat-ico" aria-hidden="true">
                    <svg viewBox="0 0 16 16">
                      <path d="M5.3 2.5v4M10.7 2.5v4M4.1 6.5h7.8v2.1a3.9 3.9 0 0 1-7.8 0z" />
                      <path d="M8 12.5v1.2" />
                    </svg>
                  </span>
                  电源
                </dt>
                <dd>{{ batteryDetails.sourceValue }}</dd>
              </div>
            </dl>
          </div>
        </article>

        <section class="gpu-section" aria-labelledby="gpu-heading">
          <header class="section-head">
            <div>
              <h2 id="gpu-heading">图形处理器</h2>
              <p>
                {{
                  gpus.length ? `${gpus.length} 个设备 · 仪表视图与近 30 秒趋势` : "未读取到设备"
                }}
              </p>
            </div>
          </header>

          <div v-if="gpus.length" class="gpu-list">
            <GpuCard
              v-for="(gpu, index) in gpus"
              :key="`${gpu.name}-${gpu.driverVersion}-${index}`"
              :gpu="gpu"
              :sampled-at-ms="snapshot.sampledAtMs"
            />
          </div>
          <div v-else class="inline-empty">系统没有报告可用显卡，其他资源仍可正常查看。</div>
        </section>

        <section class="peripherals-section" aria-labelledby="peripherals-heading">
          <header class="section-head">
            <div>
              <h2 id="peripherals-heading">连接与显示</h2>
              <p>活动网络接口、站点测速与当前显示模式</p>
            </div>
          </header>

          <div class="peripheral-grid">
            <article class="peripheral-card network-card" aria-labelledby="network-heading">
              <header class="peripheral-head">
                <span class="peripheral-ico" aria-hidden="true">
                  <svg viewBox="0 0 20 20">
                    <path
                      d="M2.5 7.2a11.5 11.5 0 0 1 15 0M5.2 10a7.5 7.5 0 0 1 9.6 0M7.8 12.8a3.8 3.8 0 0 1 4.4 0"
                    />
                    <circle cx="10" cy="15.7" r="1" />
                  </svg>
                </span>
                <div>
                  <h3 id="network-heading">网络</h3>
                  <p>{{ networks.length ? `${networks.length} 个活动接口` : "没有活动接口" }}</p>
                </div>
              </header>

              <template v-if="networks.length">
                <div class="network-primary">
                  <div>
                    <strong>{{ networks[0].name }}</strong>
                    <span class="network-address">{{ networks[0].ipv4.join(" · ") }}</span>
                  </div>
                  <span class="network-status"><span aria-hidden="true" />活动</span>
                </div>
                <dl class="network-rates">
                  <div>
                    <dt>接收</dt>
                    <dd>{{ formatRate(networks[0].receiveBytesPerSec) }}</dd>
                  </div>
                  <div>
                    <dt>发送</dt>
                    <dd>{{ formatRate(networks[0].transmitBytesPerSec) }}</dd>
                  </div>
                  <div>
                    <dt>链路</dt>
                    <dd>{{ formatLinkSpeed(networks[0].linkSpeedBps) }}</dd>
                  </div>
                </dl>
                <p v-if="networks.length > 1" class="peripheral-foot">
                  另有 {{ networks.length - 1 }} 个活动接口：{{
                    networks
                      .slice(1)
                      .map((network) => network.name)
                      .join("、")
                  }}
                </p>
              </template>
              <div v-else class="inline-empty">未读取到带 IPv4 地址的活动网络接口。</div>

              <NetworkSpeedTest />
            </article>

            <article class="peripheral-card" aria-labelledby="display-heading">
              <DisplayCard :displays="displays" :gpus="gpus" />
            </article>
          </div>
        </section>

        <section class="storage-section" aria-labelledby="storage-heading">
          <header class="section-head storage-head">
            <div>
              <h2 id="storage-heading">磁盘卷</h2>
              <p>已连接 {{ disks.length }} 个可用卷 · 容量每 10 秒更新</p>
            </div>
          </header>

          <div v-if="disks.length" class="disk-list">
            <article
              v-for="disk in disks"
              :key="`${disk.mountPoint}-${disk.name}`"
              class="disk-row"
            >
              <span class="disk-ico" aria-hidden="true">
                <svg viewBox="0 0 20 20">
                  <rect x="2.8" y="4.2" width="14.4" height="11.6" rx="1.8" />
                  <path d="M3 12.5h14M13.3 14.3h1.3" />
                </svg>
              </span>
              <div class="disk-name">
                <h3>{{ disk.mountPoint || disk.name }}</h3>
                <p>
                  <span v-if="disk.name && disk.name !== disk.mountPoint">{{ disk.name }}</span>
                  <span v-if="disk.name && disk.name !== disk.mountPoint" class="dot-sep">·</span>
                  {{ disk.fileSystem || disk.kind }}
                  <span v-if="disk.removable" class="volume-tag">可移动</span>
                </p>
              </div>
              <div class="disk-usage">
                <div
                  class="meter compact-meter"
                  :class="loadTone(disk.usagePercent)"
                  role="progressbar"
                  :aria-label="`${disk.mountPoint || disk.name} 使用率`"
                  :aria-valuenow="clampPercent(disk.usagePercent)"
                  aria-valuemin="0"
                  aria-valuemax="100"
                >
                  <span
                    class="meter-fill"
                    :style="{ width: `${clampPercent(disk.usagePercent)}%` }"
                  />
                </div>
                <span class="disk-numbers">
                  <strong>{{ disk.usagePercent.toFixed(0) }}%</strong>
                  {{ formatBytes(disk.availableBytes) }} 可用 / 共
                  {{ formatBytes(disk.totalBytes) }}
                </span>
              </div>
            </article>
          </div>

          <div v-else class="disk-empty">
            <span aria-hidden="true">&#xe7ba;</span>
            <div>
              <strong>没有读取到磁盘卷</strong>
              <p>可移动设备或网络卷可能暂时不可用。</p>
            </div>
            <button class="btn sm ghost" type="button" @click="load()">重试</button>
          </div>
        </section>
      </div>
    </main>

    <footer class="kbd-bar shell-bottom">
      <span class="item"><span class="kbd">F5</span>刷新</span>
      <span class="item"><span class="kbd">Space</span>{{ autoRefresh ? "暂停" : "继续" }}</span>
      <span class="item">
        <span class="kbd">Ctrl</span><span class="kbd">Alt</span><span class="kbd">C</span>复制摘要
      </span>
      <span class="item"><span class="kbd">Esc</span>关闭</span>
      <span class="spacer" />
      <span class="footer-status">
        {{ autoRefresh ? "自动刷新 · 每 1 秒" : "自动刷新已暂停" }} · 本机数据
      </span>
    </footer>
  </div>
</template>

<style>
html body {
  background: transparent;
}
body {
  overflow: hidden;
}
</style>

<style scoped>
.panel {
  --kt-fs-xs: 0.8125rem; /* 13px */
  --kt-fs-sm: 0.875rem; /* 14px */
  --kt-fs-md: 0.9375rem; /* 15px */
  --kt-fs-lg: 1rem; /* 16px */
  --kt-fs-xl: 1.0625rem; /* 17px */
  --kt-fs-2xl: 1.5rem;
  height: 100vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  font-size: var(--kt-fs-md);
}

/* ---------- 36px 自绘标题栏 ---------- */
.shell-top {
  flex: 0 0 36px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-left: var(--kt-space-3);
  color: var(--kt-chrome-fg);
  background: var(--kt-chrome-bg);
  border-bottom: 1px solid var(--kt-chrome-border);
  user-select: none;
}
.top-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
  line-height: 1;
}
.top-ico:has(> .tool-pictogram[data-icon-key]) {
  font-size: 22px;
}
.top-title {
  margin: 0;
  color: var(--kt-chrome-fg-strong);
  font-size: var(--kt-fs-md);
  font-weight: 600;
  line-height: 1;
}
.host-chip {
  max-width: 190px;
  padding: 1px 7px;
  overflow: hidden;
  color: var(--kt-chrome-fg-dim);
  background: var(--kt-chrome-active-bg);
  border: 1px solid var(--kt-chrome-border);
  border-radius: var(--kt-radius-full);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sampling-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
}
.state-dot {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}
.sampling-state.paused .state-dot {
  background: var(--kt-text-muted);
}
.top-spacer {
  flex: 1;
  align-self: stretch;
}
.win-btn {
  width: 44px;
  align-self: stretch;
  display: grid;
  place-items: center;
  color: var(--kt-chrome-fg);
  background: transparent;
  border: 0;
  cursor: pointer;
  transition:
    color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}
.win-btn:hover {
  color: var(--kt-chrome-fg-strong);
  background: var(--kt-chrome-hover-bg);
}
.win-btn svg {
  width: var(--kt-icon-ctl);
  height: var(--kt-icon-ctl);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.25;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.win-btn.close:hover {
  color: var(--kt-text-inverse);
  background: var(--kt-chrome-close-hover);
}

/* ---------- 内容外壳 ---------- */
.shell-main {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface-2);
}
.content {
  flex: 1;
  min-height: 0;
  padding: var(--kt-space-4);
  overflow: auto;
  scrollbar-gutter: stable;
}

.notice {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2) var(--kt-space-4);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}
.notice.err {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.content > .notice {
  margin-bottom: var(--kt-space-3);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.notice-ico {
  flex-shrink: 0;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
}
.notice-text {
  flex: 1;
  min-width: 0;
}
.notice-btn {
  flex-shrink: 0;
  padding: 2px 8px;
  color: currentColor;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font: inherit;
}

/* ---------- 设备概况 ---------- */
.device-strip {
  display: grid;
  grid-template-columns: auto minmax(180px, 1fr) auto auto;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.device-mark {
  width: 48px;
  height: 48px;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.device-mark svg {
  width: 26px;
  height: 26px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.device-copy {
  min-width: 0;
}
.device-copy h2 {
  margin: 0;
  overflow: hidden;
  font-size: var(--kt-fs-xl);
  font-weight: 650;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.device-copy p {
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dot-sep {
  padding: 0 3px;
  color: var(--kt-text-muted);
}
.device-facts {
  display: flex;
  margin: 0;
}
.device-facts > div {
  min-width: 88px;
  padding: 0 var(--kt-space-3);
  border-left: 1px solid var(--kt-border);
}
.device-facts dt,
.resource-meta dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.device-facts dd {
  margin: 3px 0 0;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.summary-action {
  min-width: 108px;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 3px;
}
.copy-summary svg {
  width: 13px;
  height: 13px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.45;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.copy-status {
  max-width: 150px;
  color: var(--kt-text-muted);
  font-size: 11px;
  line-height: 1.3;
  text-align: right;
}
.copy-status.copied {
  color: var(--kt-success);
}
.copy-status.error {
  color: var(--kt-danger);
}

/* ---------- 主工作区 ---------- */
.workspace {
  display: grid;
  grid-template-columns: minmax(0, 1.55fr) minmax(280px, 0.75fr);
  gap: var(--kt-space-3);
  align-items: stretch;
}
.resource-section-head {
  margin-top: var(--kt-space-3);
}
.section-head {
  min-height: 36px;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-3);
  margin-bottom: var(--kt-space-1);
}
.section-head h2 {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 650;
}
.section-head p {
  margin: 2px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.section-actions {
  display: flex;
  gap: var(--kt-space-1);
}
.quiet-btn {
  height: 28px;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.quiet-btn:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
  border-color: var(--kt-border-strong);
}
.quiet-btn:disabled {
  cursor: default;
  opacity: 0.6;
}
.pause-ico {
  width: 12px;
  font-family: var(--kt-font-mono);
  font-size: 11px;
  text-align: center;
}
.refresh-ico {
  width: 13px;
  height: 13px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.refresh-ico.spinning {
  animation: spin 900ms linear infinite;
}

.resource-card {
  min-width: 0;
  min-height: 244px;
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-3);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.resource-head {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--kt-space-2);
}
.resource-ico {
  width: 34px;
  height: 34px;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.resource-ico svg {
  width: 19px;
  height: 19px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.resource-title {
  min-width: 0;
}
.resource-title h3 {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 650;
}
.resource-title p {
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.kernel-pair {
  flex-shrink: 0;
  color: var(--kt-text-muted);
  font-size: 11px;
}
.cpu-hero {
  display: grid;
  grid-template-columns: 82px minmax(0, 1fr);
  align-items: center;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-3);
}
.resource-ring {
  --pct: 0;
  --ring-color: var(--kt-accent);
  position: relative;
  width: 76px;
  height: 76px;
  flex: 0 0 76px;
  display: grid;
  place-items: center;
  background: conic-gradient(var(--ring-color) calc(var(--pct) * 1%), var(--kt-surface-hover) 0);
  border-radius: 50%;
}
.resource-ring::before {
  content: "";
  position: absolute;
  inset: 6px;
  background: var(--kt-surface);
  border-radius: 50%;
}
.resource-ring.warning {
  --ring-color: var(--kt-warning);
}
.resource-ring.danger {
  --ring-color: var(--kt-danger);
}
.ring-copy {
  position: relative;
  text-align: center;
}
.ring-copy strong,
.ring-copy small {
  display: block;
}
.ring-copy strong {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-lg);
  font-variant-numeric: tabular-nums;
  line-height: 1.1;
}
.ring-copy small {
  margin-top: 2px;
  color: var(--kt-text-muted);
  font-size: 11px;
}
.cpu-kpis {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px;
}
.metric-tile {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 7px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.metric-ico {
  width: 22px;
  height: 22px;
  flex: 0 0 22px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-radius: var(--kt-radius-xs);
}
.metric-ico svg {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.metric-tile > span:last-child {
  min-width: 0;
}
.metric-tile b,
.metric-tile small {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.metric-tile b {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
.metric-tile small {
  margin-top: 1px;
  color: var(--kt-text-muted);
  font-size: 11px;
}
.cpu-trend {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-2);
}
.cpu-trend svg {
  width: 100%;
  height: 32px;
  overflow: visible;
}
.spark-line {
  fill: none;
  stroke: var(--kt-accent);
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.spark-area {
  fill: var(--kt-accent-soft);
}
.status-pill {
  padding: 3px 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: 11px;
  white-space: nowrap;
}
.status-pill.warning {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
}
.status-pill.danger {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.memory-tabs {
  display: flex;
  align-self: start;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.memory-tabs button {
  height: 22px;
  padding: 0 7px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: 11px;
}
.memory-tabs button[aria-selected="true"] {
  color: var(--kt-text);
  background: var(--kt-surface);
  box-shadow: var(--kt-shadow-card);
}
.memory-summary {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-4);
}
.memory-copy {
  min-width: 0;
  flex: 1;
}
.memory-copy strong {
  display: block;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xl);
  font-variant-numeric: tabular-nums;
}
.memory-copy strong small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 500;
}
.memory-copy > span {
  display: block;
  margin-top: 1px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.memory-stack {
  height: 7px;
  margin-top: var(--kt-space-3);
  overflow: hidden;
  background: var(--kt-surface-hover);
  border-radius: var(--kt-radius-full);
}
.memory-stack i {
  display: block;
  height: 100%;
  background: var(--kt-accent);
  border-radius: inherit;
}
.memory-facts {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 5px;
  margin-top: var(--kt-space-3);
}
.memory-facts span {
  min-width: 0;
  padding: 6px 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: 11px;
}
.memory-facts b {
  display: block;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.memory-processes {
  display: grid;
  gap: 6px;
  margin-top: var(--kt-space-3);
}
.memory-process {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 6px;
  padding: 5px 7px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.process-name {
  min-width: 0;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.process-pid {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: 11px;
}
.process-memory {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
.process-bar {
  grid-column: 1 / -1;
  height: 3px;
  overflow: hidden;
  background: var(--kt-surface-hover);
  border-radius: var(--kt-radius-full);
}
.process-bar i {
  display: block;
  height: 100%;
  background: var(--kt-accent);
  border-radius: inherit;
}
.process-refresh-note {
  margin: 2px 0 0;
  color: var(--kt-text-muted);
  font-size: 11px;
}
.resource-reading {
  min-width: 76px;
  text-align: right;
}
.reading-value {
  display: block;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xl);
  font-weight: 650;
  font-variant-numeric: tabular-nums;
  line-height: 1.15;
}
.reading-label {
  display: block;
  margin-top: 1px;
  color: var(--kt-text-muted);
  font-size: 11px;
}

.meter {
  height: 6px;
  margin: var(--kt-space-3) 0 var(--kt-space-2);
  overflow: hidden;
  background: var(--kt-surface-hover);
  border-radius: var(--kt-radius-full);
}
.meter-fill {
  display: block;
  height: 100%;
  background: var(--kt-accent);
  border-radius: inherit;
  transition: width var(--kt-dur-slow) var(--kt-ease);
}
.meter.warning .meter-fill {
  background: var(--kt-warning);
}
.meter.danger .meter-fill {
  background: var(--kt-danger);
}
.resource-meta {
  display: flex;
  flex-wrap: wrap;
  gap: var(--kt-space-2) var(--kt-space-5);
  margin: 0;
}
.resource-meta > div {
  min-width: 0;
  display: flex;
  gap: 5px;
}
.resource-meta dd {
  margin: 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}
.gpu-section {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.gpu-list {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--kt-space-2);
}
.inline-empty {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3);
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}
.tone-warning {
  color: var(--kt-warning) !important;
}
.tone-danger {
  color: var(--kt-danger) !important;
}

/* ---------- 电池 ---------- */
.battery-card {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.battery-head {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--kt-space-2);
}
.battery-ico svg path:last-child {
  fill: currentColor;
  stroke: none;
}
.battery-source-chip {
  padding: 3px 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.battery-source-chip.external {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 24%, transparent);
}
.battery-content {
  display: grid;
  grid-template-columns: minmax(190px, 0.75fr) minmax(0, 2fr);
  align-items: stretch;
  gap: var(--kt-space-4);
  margin-top: var(--kt-space-3);
}
.battery-level {
  min-width: 0;
  display: flex;
  align-items: center;
  padding: 10px var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.battery-level-copy {
  width: 100%;
  display: grid;
  grid-template-columns: minmax(76px, 1fr) auto;
  align-items: end;
  gap: 2px var(--kt-space-3);
}
.battery-shell {
  position: relative;
  height: 36px;
  display: block;
  background: var(--kt-surface-hover);
  border: 2px solid var(--kt-border-strong);
  border-radius: 7px;
}
.battery-shell::after {
  content: "";
  position: absolute;
  inset: 4px;
  border: 1px solid color-mix(in srgb, var(--kt-border-strong) 65%, transparent);
  border-radius: 3px;
  pointer-events: none;
}
.battery-fill {
  position: absolute;
  inset: 4px auto 4px 4px;
  width: 0;
  max-width: calc(100% - 8px);
  background: var(--kt-accent);
  border-radius: 3px;
  transition: width var(--kt-dur-slow) var(--kt-ease);
}
.battery-cap {
  position: absolute;
  top: 10px;
  right: -7px;
  width: 5px;
  height: 14px;
  background: var(--kt-border-strong);
  border-radius: 0 2px 2px 0;
}
.battery-level-copy strong {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-lg);
  font-variant-numeric: tabular-nums;
  text-align: right;
  white-space: nowrap;
}
.battery-level-copy strong small {
  margin-left: 1px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 500;
}
.battery-level-copy > span:last-child {
  grid-column: 2;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-align: right;
}
.battery-stat-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--kt-space-2);
  margin: 0;
}
.battery-stat {
  min-width: 0;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  padding: 8px 9px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.battery-stat dt {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.battery-stat-ico {
  width: 18px;
  height: 18px;
  flex: 0 0 18px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-radius: var(--kt-radius-xs);
}
.battery-stat-ico svg {
  width: 12px;
  height: 12px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.3;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.battery-stat dd {
  margin: 6px 0 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-md);
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* ---------- 网络与显示 ---------- */
.peripherals-section {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.peripheral-grid {
  display: grid;
  grid-template-columns: minmax(0, 2fr) minmax(260px, 1fr);
  align-items: start;
  gap: var(--kt-space-2);
}
.peripheral-card {
  min-width: 0;
  padding: var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.peripheral-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-bottom: var(--kt-space-2);
  border-bottom: 1px solid var(--kt-border);
}
.peripheral-ico {
  width: 30px;
  height: 30px;
  flex: 0 0 30px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.peripheral-ico svg {
  width: 17px;
  height: 17px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.peripheral-head h3 {
  margin: 0;
  font-size: var(--kt-fs-sm);
  font-weight: 650;
}
.peripheral-head p {
  margin: 1px 0 0;
  color: var(--kt-text-muted);
  font-size: 11px;
}
.network-primary {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-3);
}
.network-primary > div {
  min-width: 0;
}
.network-primary strong {
  display: block;
  overflow: hidden;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.network-address {
  display: block;
  margin-top: 2px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.network-status {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--kt-text-muted);
  font-size: 11px;
}
.network-status span {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}
.network-rates {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-2);
  margin: var(--kt-space-3) 0 0;
}
.network-rates > div {
  min-width: 0;
  padding: 7px 8px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.network-rates dt {
  color: var(--kt-text-muted);
  font-size: 11px;
}
.network-rates dd {
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.peripheral-foot {
  margin: var(--kt-space-2) 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.peripheral-card > .inline-empty {
  margin-top: var(--kt-space-3);
}
/* ---------- 磁盘 ---------- */
.storage-section {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-2);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.storage-head {
  margin-bottom: var(--kt-space-1);
}
.disk-list {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--kt-space-2);
}
.disk-row {
  min-height: 64px;
  display: grid;
  grid-template-columns: auto minmax(112px, 0.55fr) minmax(180px, 1fr);
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.disk-ico {
  width: 30px;
  height: 30px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
}
.disk-ico svg {
  width: 20px;
  height: 20px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.3;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.disk-name {
  min-width: 0;
}
.disk-name h3 {
  margin: 0;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.disk-name p {
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.volume-tag {
  display: inline-block;
  margin-left: 7px;
  padding: 0 5px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
}
.disk-usage {
  min-width: 0;
}
.compact-meter {
  height: 4px;
  margin: 0 0 5px;
}
.disk-numbers {
  display: block;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  text-align: right;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.disk-numbers strong {
  margin-right: 5px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-weight: 600;
}
.disk-empty {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-2);
  padding: var(--kt-space-3);
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-md);
}
.disk-empty > span {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
}
.disk-empty div {
  flex: 1;
}
.disk-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}
.disk-empty p {
  margin: 1px 0 0;
  font-size: var(--kt-fs-xs);
}

/* ---------- 首次加载 / 失败 ---------- */
.loading-state {
  flex: 1;
  min-height: 0;
  padding: var(--kt-space-4);
}
.skeleton {
  background: var(--kt-surface-hover);
  border-radius: var(--kt-radius-md);
  animation: pulse 1.4s ease-in-out infinite;
}
.loading-device {
  height: 82px;
}
.loading-grid {
  display: grid;
  grid-template-columns: 1.55fr 0.72fr;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-3);
}
.loading-block {
  height: 300px;
}
.failure-state {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: var(--kt-space-8);
  text-align: center;
}
.failure-ico {
  color: var(--kt-danger);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-xl);
}
.failure-state h2 {
  margin: var(--kt-space-3) 0 var(--kt-space-1);
  font-size: var(--kt-fs-lg);
}
.failure-state p {
  max-width: 520px;
  margin: 0 0 var(--kt-space-3);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}
.failure-state .privacy-note {
  margin-bottom: var(--kt-space-4);
  font-size: var(--kt-fs-xs);
}

/* ---------- 底栏 ---------- */
.shell-bottom {
  flex: 0 0 auto;
  min-height: 32px;
  max-height: 96px;
  overflow: auto;
  flex-wrap: wrap;
  row-gap: var(--kt-space-1);
  background: var(--kt-surface);
}
.shell-bottom .spacer {
  flex: 1;
}
.footer-status {
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

/* ---------- 紧凑布局：保留资源主区，把详情移到下方 ---------- */
.panel.compact .content {
  padding: var(--kt-space-3);
}
.panel.compact .host-chip {
  display: none;
}
.panel.compact .device-strip {
  grid-template-columns: auto minmax(0, 1fr) auto;
}
.panel.compact .device-facts {
  grid-column: 1 / -1;
  padding-top: var(--kt-space-2);
  border-top: 1px solid var(--kt-border);
}
.panel.compact .device-facts > div:first-child {
  padding-left: 0;
  border-left: 0;
}
.panel.compact .summary-action {
  grid-column: 1 / -1;
  flex-direction: row;
  align-items: center;
  justify-content: flex-end;
}
.panel.compact .copy-status {
  max-width: none;
  text-align: left;
}
.panel.compact .workspace {
  grid-template-columns: minmax(0, 1fr);
}
.panel.compact .battery-content {
  grid-template-columns: minmax(170px, 0.78fr) minmax(0, 1.7fr);
}
.panel.compact .battery-stat-grid {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.panel.compact .gpu-list {
  grid-template-columns: minmax(0, 1fr);
}
.panel.compact .peripheral-grid {
  grid-template-columns: minmax(0, 1fr);
}
.panel.compact .disk-list {
  grid-template-columns: minmax(0, 1fr);
}
.panel.compact .loading-grid {
  grid-template-columns: minmax(0, 1fr);
}

@media (max-width: 800px) {
  .sampling-state {
    display: none;
  }
  .disk-row {
    grid-template-columns: auto minmax(150px, 0.8fr) minmax(220px, 1fr);
  }
}

@media (max-width: 520px) {
  .disk-row {
    grid-template-columns: auto minmax(82px, 0.65fr) minmax(0, 1fr);
  }
  .disk-numbers {
    overflow: visible;
    line-height: 1.35;
    white-space: normal;
  }
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@keyframes pulse {
  50% {
    opacity: 0.55;
  }
}

@media (prefers-reduced-motion: reduce) {
  .refresh-ico.spinning,
  .skeleton {
    animation: none;
  }
  .meter-fill {
    transition: none;
  }
}

.win-btn:focus-visible,
.quiet-btn:focus-visible,
.notice-btn:focus-visible,
.copy-summary:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.win-btn:focus-visible,
.notice-btn:focus-visible {
  outline-offset: -2px;
}
</style>
