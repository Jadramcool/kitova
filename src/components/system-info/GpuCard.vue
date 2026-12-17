<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { useRecentValues } from "../../composables/useRecentValues";
import { useTimedValues } from "../../composables/useTimedValues";
import { buildSparkline, formatBytes, loadLabel, loadTone } from "../../lib/systemInfo";
import type { SystemGpuInfo } from "../../types/systemInfo";

const props = defineProps<{
  gpu: SystemGpuInfo;
  sampledAtMs: number;
}>();

const usageHistory = useTimedValues(
  () => props.gpu.usagePercent,
  () => props.sampledAtMs,
);
const temperatureHistory = useRecentValues(() => props.gpu.temperatureC, {
  sampledAt: () => props.sampledAtMs,
});
const powerHistory = useRecentValues(() => props.gpu.powerWatts, {
  sampledAt: () => props.sampledAtMs,
});
const hoveredTrendIndex = shallowRef<number | null>(null);
const focusedTrendIndex = shallowRef<number | null>(null);

const loadPercent = computed(() => clampPercent(props.gpu.usagePercent ?? 0));
const loadText = computed(() =>
  props.gpu.usagePercent === null ? "—" : `${Math.round(props.gpu.usagePercent)}%`,
);
const loadToneClass = computed(() =>
  props.gpu.usagePercent === null ? "unreported" : loadTone(props.gpu.usagePercent),
);
const loadState = computed(() =>
  props.gpu.usagePercent === null ? "未报告" : loadLabel(props.gpu.usagePercent),
);
const loadDetail = computed(() =>
  props.gpu.usagePercent === null
    ? "负载暂无数据"
    : `${props.gpu.usagePercent.toFixed(1)}% 实时负载`,
);
const trend = computed(() =>
  buildSparkline(
    usageHistory.value.map((sample) => sample.value),
    300,
    58,
  ),
);
const activeTrendIndex = computed(() => hoveredTrendIndex.value ?? focusedTrendIndex.value);
const activeTrendPoint = computed(() => {
  const index = activeTrendIndex.value;
  return index === null ? null : (usageHistory.value[index] ?? null);
});
const trendActiveX = computed(() => {
  const index = activeTrendIndex.value;
  if (index === null) return 0;
  const count = usageHistory.value.length;
  return count <= 1 ? 150 : (300 / (count - 1)) * index;
});
const trendActiveY = computed(() => {
  const point = activeTrendPoint.value;
  if (!point) return 0;
  const normalized = Math.min(100, Math.max(0, point.value));
  return 56 - (normalized / 100) * 54;
});
const trendTooltipStyle = computed(() => {
  const count = usageHistory.value.length;
  const index = activeTrendIndex.value ?? Math.max(0, count - 1);
  const left = count <= 1 ? 50 : (index / (count - 1)) * 100;
  const translateX = left < 18 ? "0%" : left > 82 ? "-100%" : "-50%";
  return {
    left: `${left}%`,
    transform: `translateX(${translateX})`,
  };
});
const trendLiveText = computed(() => {
  const point = activeTrendPoint.value;
  return point ? `${formatSampleTime(point.sampledAt)}，GPU 负载 ${point.value.toFixed(1)}%` : "";
});

const kindLabel = computed(() => {
  const identity = `${props.gpu.name} ${props.gpu.vendor}`.toLowerCase();
  if (identity.includes("nvidia")) return "独显";
  if (identity.includes("intel")) return "核显";
  if (identity.includes("amd") || identity.includes("radeon")) return "AMD";
  return "GPU";
});

const vendorLabel = computed(() => {
  const vendor = props.gpu.vendor.toLowerCase();
  if (vendor.includes("nvidia")) return "NVIDIA";
  if (vendor.includes("intel")) return "Intel";
  if (vendor.includes("advanced micro devices") || vendor.includes("amd")) return "AMD";
  return props.gpu.vendor || "未知厂商";
});

const memoryPercent = computed(() => {
  if (props.gpu.memoryUsagePercent !== null) {
    return clampPercent(props.gpu.memoryUsagePercent);
  }
  if (props.gpu.totalMemoryBytes === null || props.gpu.usedMemoryBytes === null) return null;
  return Math.min(100, (props.gpu.usedMemoryBytes / props.gpu.totalMemoryBytes) * 100);
});

const memoryText = computed(() => {
  if (props.gpu.totalMemoryBytes === null) return "显存未报告";
  if (props.gpu.usedMemoryBytes === null) {
    return `${formatBytes(props.gpu.totalMemoryBytes)} 总量`;
  }
  return `${formatBytes(props.gpu.usedMemoryBytes)} / ${formatBytes(props.gpu.totalMemoryBytes)}`;
});

const memoryToneClass = computed(() =>
  memoryPercent.value === null ? "unreported" : loadTone(memoryPercent.value),
);

interface RuntimeStat {
  key: "temperature" | "power";
  label: string;
  value: string;
  line: string;
  area: string;
  ariaLabel: string;
}

const runtimeStats = computed<RuntimeStat[]>(() => {
  const stats: RuntimeStat[] = [];
  if (props.gpu.temperatureC !== null) {
    const chart = buildSparkline([...temperatureHistory.value], 180, 20, 20, 110);
    stats.push({
      key: "temperature",
      label: "温度",
      value: `${props.gpu.temperatureC.toFixed(0)}°C`,
      line: chart.line,
      area: chart.area,
      ariaLabel: `${props.gpu.name} 近 30 秒温度趋势`,
    });
  }
  if (props.gpu.powerWatts !== null) {
    const peak = Math.max(10, ...powerHistory.value);
    const chart = buildSparkline([...powerHistory.value], 180, 20, 0, Math.ceil(peak / 10) * 10);
    stats.push({
      key: "power",
      label: "功耗",
      value: `${props.gpu.powerWatts.toFixed(1)} W`,
      line: chart.line,
      area: chart.area,
      ariaLabel: `${props.gpu.name} 近 30 秒功耗趋势`,
    });
  }
  return stats;
});

function clampPercent(value: number): number {
  return Math.min(100, Math.max(0, Number.isFinite(value) ? value : 0));
}

function selectNearestTrendPoint(event: PointerEvent) {
  const target = event.currentTarget as SVGSVGElement;
  const points = usageHistory.value;
  if (!points.length) return;
  const rect = target.getBoundingClientRect();
  if (rect.width <= 0) return;
  const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
  hoveredTrendIndex.value = Math.round(ratio * Math.max(0, points.length - 1));
}

function focusTrend() {
  if (usageHistory.value.length) {
    focusedTrendIndex.value = usageHistory.value.length - 1;
  }
}

function moveTrendFocus(delta: number) {
  const count = usageHistory.value.length;
  if (!count) return;
  const current = focusedTrendIndex.value ?? count - 1;
  focusedTrendIndex.value = Math.min(count - 1, Math.max(0, current + delta));
}

function setTrendFocus(index: number) {
  const count = usageHistory.value.length;
  if (count) focusedTrendIndex.value = index === 0 ? 0 : count - 1;
}

const sampleTimeFormatter = new Intl.DateTimeFormat("zh-CN", {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});

function formatSampleTime(unixMs: number): string {
  if (!Number.isFinite(unixMs) || unixMs <= 0) return "采样时间未知";
  return sampleTimeFormatter.format(new Date(unixMs));
}
</script>

<template>
  <article class="gpu-instrument" :class="loadToneClass">
    <div class="gpu-gauge-cluster">
      <div
        class="gpu-gauge gpu-load-gauge"
        :class="loadToneClass"
        role="progressbar"
        tabindex="0"
        :aria-label="`${gpu.name} 实时负载`"
        :aria-valuenow="loadPercent"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuetext="loadDetail"
      >
        <svg class="gpu-gauge-svg" viewBox="0 0 88 88" aria-hidden="true">
          <circle class="gpu-gauge-track" cx="44" cy="44" r="36" />
          <circle
            class="gpu-gauge-progress"
            cx="44"
            cy="44"
            r="36"
            pathLength="100"
            :style="{ strokeDashoffset: 100 - loadPercent }"
          />
        </svg>
        <span class="gpu-gauge-copy">
          <strong>{{ loadText }}</strong>
          <small>GPU 负载</small>
        </span>
        <span class="gpu-inline-tooltip gpu-ring-tooltip" role="tooltip">{{ loadDetail }}</span>
      </div>

      <div
        class="gpu-gauge gpu-memory-gauge"
        :class="memoryToneClass"
        :role="memoryPercent === null ? undefined : 'progressbar'"
        :tabindex="memoryPercent === null ? -1 : 0"
        :aria-label="`${gpu.name} 专用显存使用率`"
        :aria-valuenow="memoryPercent ?? undefined"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuetext="memoryText"
      >
        <svg class="gpu-gauge-svg" viewBox="0 0 88 88" aria-hidden="true">
          <circle class="gpu-gauge-track" cx="44" cy="44" r="36" />
          <circle
            class="gpu-gauge-progress gpu-memory-progress"
            cx="44"
            cy="44"
            r="36"
            pathLength="100"
            :style="{ strokeDashoffset: 100 - (memoryPercent ?? 0) }"
          />
        </svg>
        <span class="gpu-gauge-copy">
          <strong>{{ memoryPercent === null ? "—" : `${Math.round(memoryPercent)}%` }}</strong>
          <small>显存</small>
        </span>
        <span class="gpu-inline-tooltip gpu-ring-tooltip" role="tooltip">
          {{ memoryPercent === null ? memoryText : `${memoryText} · ${memoryPercent.toFixed(0)}%` }}
        </span>
      </div>
      <span class="gpu-memory-caption" :title="memoryText">{{ memoryText }}</span>
    </div>

    <div class="gpu-detail">
      <header class="gpu-heading">
        <div class="gpu-identity">
          <div class="gpu-name-line">
            <span class="gpu-kind">{{ kindLabel }}</span>
            <strong class="gpu-name" :title="gpu.name">{{ gpu.name }}</strong>
          </div>
          <div class="gpu-subline">
            <p class="gpu-vendor">
              {{ vendorLabel }}
              <span>·</span>
              {{ loadDetail }}
            </p>
            <span class="gpu-state" :class="loadToneClass">
              <i aria-hidden="true" />
              {{ loadState }}
            </span>
          </div>
        </div>
      </header>

      <div class="gpu-trend">
        <div class="gpu-trend-head">
          <span>近 30 秒负载</span>
          <span>{{ usageHistory.length ? `${usageHistory.length} 个采样点` : "未报告" }}</span>
        </div>
        <svg
          class="gpu-trend-chart"
          viewBox="0 0 300 58"
          preserveAspectRatio="none"
          role="img"
          :tabindex="usageHistory.length ? 0 : -1"
          :aria-label="`${gpu.name} 近 30 秒负载趋势`"
          @pointermove="selectNearestTrendPoint"
          @pointerdown="selectNearestTrendPoint"
          @pointerleave="hoveredTrendIndex = null"
          @focus="focusTrend"
          @blur="focusedTrendIndex = null"
          @keydown.left.prevent="moveTrendFocus(-1)"
          @keydown.right.prevent="moveTrendFocus(1)"
          @keydown.home.prevent="setTrendFocus(0)"
          @keydown.end.prevent="setTrendFocus(-1)"
        >
          <path class="gpu-grid" d="M0 14H300M0 29H300M0 44H300" aria-hidden="true" />
          <template v-if="usageHistory.length">
            <path class="gpu-trend-area" :d="trend.area" aria-hidden="true" />
            <path class="gpu-trend-line" :d="trend.line" aria-hidden="true" />
            <template v-if="activeTrendPoint">
              <line
                class="gpu-trend-crosshair"
                :x1="trendActiveX"
                y1="0"
                :x2="trendActiveX"
                y2="58"
                aria-hidden="true"
              />
              <circle
                class="gpu-trend-point"
                :cx="trendActiveX"
                :cy="trendActiveY"
                r="2.6"
                aria-hidden="true"
              />
            </template>
          </template>
        </svg>
        <span
          v-if="activeTrendPoint"
          class="gpu-inline-tooltip gpu-trend-tooltip"
          :style="trendTooltipStyle"
          role="tooltip"
        >
          <span>{{ formatSampleTime(activeTrendPoint.sampledAt) }}</span>
          <strong>{{ activeTrendPoint.value.toFixed(1) }}%</strong>
        </span>
        <span class="sr-only" aria-live="polite">{{ trendLiveText }}</span>
      </div>

      <div v-if="runtimeStats.length" class="gpu-runtime">
        <div
          v-for="stat in runtimeStats"
          :key="stat.key"
          class="gpu-runtime-card"
          role="img"
          :aria-label="stat.ariaLabel"
        >
          <span class="gpu-runtime-head">
            <svg v-if="stat.key === 'temperature'" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M6.5 9.4V3.7a1.5 1.5 0 0 1 3 0v5.7a3 3 0 1 1-3 0Z" />
              <path d="M8 5.5v4.7" />
            </svg>
            <svg v-else viewBox="0 0 16 16" aria-hidden="true">
              <path d="m8.8 1.8-5 7h3.4l-.8 5.4 5.1-7.2H8.1z" />
            </svg>
            <small>{{ stat.label }}</small>
            <strong>{{ stat.value }}</strong>
          </span>
          <svg class="gpu-runtime-spark" viewBox="0 0 180 20" preserveAspectRatio="none">
            <path class="gpu-runtime-area" :d="stat.area" aria-hidden="true" />
            <path class="gpu-runtime-line" :d="stat.line" aria-hidden="true" />
          </svg>
        </div>
      </div>

      <footer class="gpu-driver">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3" y="3" width="10" height="10" rx="1.5" />
          <path d="M5.5 1.5v1.7M10.5 1.5v1.7M5.5 12.8v1.7M10.5 12.8v1.7" />
        </svg>
        <span>驱动</span>
        <code :title="gpu.driverVersion || '未报告'">{{ gpu.driverVersion || "未报告" }}</code>
      </footer>
    </div>
  </article>
</template>

<style scoped>
.gpu-instrument {
  --gpu-card-bg: var(--kt-surface-2);
  min-width: 0;
  height: 100%;
  display: grid;
  grid-template-columns: 88px minmax(0, 1fr);
  gap: var(--kt-space-3);
  padding: var(--kt-space-3);
  background: var(--gpu-card-bg);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.gpu-gauge-cluster {
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
}

.gpu-gauge {
  position: relative;
  width: 88px;
  height: 88px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  outline: none;
}

.gpu-gauge:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 3px;
}

.gpu-gauge-svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  transform: rotate(-90deg);
}

.gpu-gauge-track,
.gpu-gauge-progress {
  fill: none;
  stroke-width: 7;
}

.gpu-gauge-track {
  stroke: var(--kt-surface-hover);
}

.gpu-gauge-progress {
  stroke: var(--kt-accent);
  stroke-dasharray: 100;
  stroke-linecap: round;
  transition: stroke-dashoffset var(--kt-dur-slow) var(--kt-ease);
}

.gpu-gauge.warning .gpu-gauge-progress,
.gpu-state.warning i {
  stroke: var(--kt-warning);
  background: var(--kt-warning);
}

.gpu-gauge.danger .gpu-gauge-progress,
.gpu-state.danger i {
  stroke: var(--kt-danger);
  background: var(--kt-danger);
}

.gpu-gauge.unreported .gpu-gauge-progress {
  stroke: var(--kt-border-strong);
}

.gpu-gauge-copy {
  position: relative;
  z-index: 1;
  text-align: center;
}

.gpu-gauge-copy strong,
.gpu-gauge-copy small {
  display: block;
}

.gpu-gauge-copy strong {
  font-family: var(--kt-font-mono);
  font-size: 1.0625rem;
  font-variant-numeric: tabular-nums;
  line-height: 1;
}

.gpu-gauge-copy small {
  margin-top: 4px;
  color: var(--kt-text-muted);
  font-size: 10px;
  white-space: nowrap;
}

.gpu-state {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-radius: var(--kt-radius-full);
  font-size: 10px;
  white-space: nowrap;
  transition: opacity var(--kt-dur-fast) var(--kt-ease);
}

.gpu-state i {
  width: 5px;
  height: 5px;
  background: var(--kt-success);
  border-radius: 50%;
}

.gpu-state.warning {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
}

.gpu-state.danger {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}

.gpu-state.unreported {
  color: var(--kt-text-muted);
  background: var(--kt-surface-hover);
}

.gpu-state.unreported i {
  background: var(--kt-text-muted);
}

.gpu-detail {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.gpu-heading,
.gpu-name-line,
.gpu-memory-head,
.gpu-runtime-head,
.gpu-driver {
  display: flex;
  align-items: center;
}

.gpu-heading {
  min-width: 0;
  justify-content: space-between;
}

.gpu-identity {
  min-width: 0;
}

.gpu-subline {
  min-width: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
}

.gpu-name-line {
  min-width: 0;
  gap: 7px;
}

.gpu-kind {
  flex: 0 0 auto;
  padding: 1px 6px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: var(--kt-radius-xs);
  font-size: 10px;
  font-weight: 650;
}

.gpu-name {
  min-width: 0;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gpu-vendor {
  min-width: 0;
  flex: 1;
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gpu-vendor span {
  margin: 0 3px;
}

.gpu-trend {
  position: relative;
  min-width: 0;
  padding: 4px 7px 2px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.gpu-trend-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  font-size: 10px;
}

.gpu-trend-chart {
  width: 100%;
  height: 54px;
  display: block;
  overflow: visible;
  cursor: crosshair;
  outline: none;
}

.gpu-trend-chart:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.gpu-grid {
  fill: none;
  stroke: var(--kt-border);
  stroke-width: 0.7;
  vector-effect: non-scaling-stroke;
}

.gpu-trend-area {
  fill: var(--kt-accent-soft);
}

.gpu-trend-line {
  fill: none;
  stroke: var(--kt-accent);
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
  vector-effect: non-scaling-stroke;
}

.gpu-trend-crosshair {
  stroke: var(--kt-text-muted);
  stroke-width: 0.8;
  stroke-dasharray: 2 2;
  vector-effect: non-scaling-stroke;
}

.gpu-trend-point {
  fill: var(--kt-accent);
  stroke: var(--kt-surface);
  stroke-width: 1.2;
  vector-effect: non-scaling-stroke;
}

.gpu-instrument.warning .gpu-trend-line {
  stroke: var(--kt-warning);
}

.gpu-instrument.danger .gpu-trend-line {
  stroke: var(--kt-danger);
}

.gpu-memory-caption {
  min-width: 0;
  max-width: 96px;
  margin-top: -1px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: 9px;
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gpu-inline-tooltip {
  position: absolute;
  z-index: 12;
  padding: 5px 7px;
  color: var(--kt-surface);
  background: var(--kt-text);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-sm);
  box-shadow: var(--kt-shadow-pop);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
  line-height: 1.25;
  white-space: nowrap;
  pointer-events: none;
  opacity: 0;
  visibility: hidden;
  transition:
    opacity var(--kt-dur-fast) var(--kt-ease),
    visibility var(--kt-dur-fast) var(--kt-ease);
}

.gpu-ring-tooltip {
  top: 50%;
  left: calc(100% + 5px);
  transform: translateY(-50%);
}

.gpu-load-gauge:hover .gpu-ring-tooltip,
.gpu-load-gauge:focus-visible .gpu-ring-tooltip,
.gpu-memory-gauge:hover .gpu-ring-tooltip,
.gpu-memory-gauge:focus-visible .gpu-ring-tooltip {
  opacity: 1;
  visibility: visible;
}

.gpu-trend-tooltip {
  bottom: calc(100% + 4px);
  display: inline-flex;
  align-items: baseline;
  gap: 7px;
  opacity: 1;
  visibility: visible;
}

.gpu-trend-tooltip span {
  color: var(--kt-text-muted);
}

.gpu-trend-tooltip strong {
  color: inherit;
  font-size: 11px;
}

.gpu-runtime {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px;
}

.gpu-runtime-card {
  position: relative;
  min-width: 0;
  min-height: 38px;
  overflow: hidden;
  padding: 5px 7px 17px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.gpu-runtime-head {
  position: relative;
  z-index: 1;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: 10px;
}

.gpu-runtime-head svg {
  width: 12px;
  height: 12px;
  flex: 0 0 12px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.25;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.gpu-runtime-head small {
  font-size: 10px;
}

.gpu-runtime-head strong {
  margin-left: auto;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.gpu-runtime-spark {
  position: absolute;
  right: 6px;
  bottom: 2px;
  left: 6px;
  width: calc(100% - 12px);
  height: 15px;
  opacity: 0.85;
}

.gpu-runtime-area {
  fill: var(--kt-accent-soft);
}

.gpu-runtime-line {
  fill: none;
  stroke: var(--kt-accent);
  stroke-width: 1.3;
  stroke-linecap: round;
  stroke-linejoin: round;
  vector-effect: non-scaling-stroke;
}

.gpu-driver {
  min-width: 0;
  gap: 5px;
  margin-top: auto;
  color: var(--kt-text-muted);
  font-size: 10px;
}

.gpu-driver svg {
  width: 12px;
  height: 12px;
  flex: 0 0 12px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.2;
  stroke-linecap: round;
}

.gpu-driver code {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

@media (max-width: 620px) {
  .gpu-instrument {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (prefers-reduced-motion: reduce) {
  .gpu-gauge-progress,
  .gpu-inline-tooltip,
  .gpu-state {
    transition: none;
  }
}
</style>
