<script setup lang="ts">
import { computed, shallowRef, watch, type ShallowRef } from "vue";
import { formatBytes, formatFrequency, formatPercent, formatRate } from "../lib/format";
import type { HardwareSnapshot } from "../types";
import MetricRing from "./MetricRing.vue";
import SparklineChart from "./SparklineChart.vue";

const props = defineProps<{
  snapshot: HardwareSnapshot | null;
  loading: boolean;
}>();

const cpuHistory = shallowRef<number[]>([]);
const gpuHistory = shallowRef<number[]>([]);
const downloadHistory = shallowRef<number[]>([]);
const uploadHistory = shallowRef<number[]>([]);

function pushHistory(history: ShallowRef<number[]>, value: number) {
  const next = history.value.length ? history.value.slice(-35) : Array.from({ length: 12 }, () => value);
  next.push(value);
  history.value = next;
}

watch(
  () => props.snapshot?.sampledAtMs,
  () => {
    const snapshot = props.snapshot;
    if (!snapshot) return;
    pushHistory(cpuHistory, snapshot.cpu.usagePercent);
    pushHistory(gpuHistory, snapshot.gpus[0]?.usagePercent ?? 0);
    pushHistory(downloadHistory, snapshot.network.receivedBytesPerSecond);
    pushHistory(uploadHistory, snapshot.network.transmittedBytesPerSecond);
  },
);

const primaryGpu = computed(() => props.snapshot?.gpus[0] ?? null);
const primaryDisk = computed(() => props.snapshot?.disks[0] ?? null);
const gpuMemoryUsage = computed(() => {
  const gpu = primaryGpu.value;
  if (!gpu || gpu.totalMemoryBytes === null || gpu.usedMemoryBytes === null) return null;
  return (gpu.usedMemoryBytes / gpu.totalMemoryBytes) * 100;
});
const memoryUsedLabel = computed(() => {
  const memory = props.snapshot?.memory;
  if (!memory) return "—";
  return formatBytes(memory.usedBytes) + " / " + formatBytes(memory.totalBytes);
});
const diskLabel = computed(() => {
  const disk = primaryDisk.value;
  if (!disk) return "未发现磁盘";
  return disk.name + " · " + formatPercent(disk.usagePercent) + " 已用";
});
const coreOpacity = (value: number) => String(0.16 + Math.min(1, Math.max(0, value / 100)) * 0.84);
</script>

<template>
  <section class="resource-section" aria-labelledby="resource-title">
    <header class="section-head">
      <div>
        <p class="eyebrow">SYSTEM TELEMETRY</p>
        <h2 id="resource-title">电脑资源监控</h2>
      </div>
      <div class="section-meta">
        <span class="meta-pill">
          <span class="live-dot" aria-hidden="true" />
          {{ loading ? "采样中" : "实时更新" }}
        </span>
        <span v-if="snapshot" class="meta-pill mono">
          {{ snapshot.sampleDurationMs }} ms
        </span>
      </div>
    </header>

    <div class="resource-grid">
      <article class="resource-card cpu-card">
        <header class="card-head">
          <span class="card-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <rect x="6" y="6" width="12" height="12" rx="2" />
              <path d="M9 1v5M15 1v5M9 18v5M15 18v5M1 9h5M1 15h5M18 9h5M18 15h5" />
              <rect x="9.5" y="9.5" width="5" height="5" rx="1" />
            </svg>
          </span>
          <div>
            <h3>CPU</h3>
            <p>{{ snapshot?.cpu.brand || "正在读取处理器" }}</p>
          </div>
        </header>

        <div class="metric-row">
          <MetricRing :value="snapshot?.cpu.usagePercent ?? null" tone="cpu" />
          <div class="metric-chart">
            <SparklineChart :values="cpuHistory" tone="cpu" label="CPU 使用率趋势" :max-value="100" />
            <div class="metric-chips">
              <span>{{ formatFrequency(snapshot?.cpu.frequencyMhz) }}</span>
              <span v-if="snapshot?.cpu.temperatureC !== null && snapshot?.cpu.temperatureC !== undefined">
                {{ Math.round(snapshot.cpu.temperatureC) }}°C
              </span>
              <span v-if="snapshot?.cpu.powerWatts !== null && snapshot?.cpu.powerWatts !== undefined">
                {{ Math.round(snapshot.cpu.powerWatts) }}W
              </span>
              <span>{{ snapshot?.cpu.logicalCores || "—" }} 线程</span>
            </div>
          </div>
        </div>

        <div v-if="snapshot?.cpu.perCorePercent.length" class="core-grid" aria-label="CPU 核心利用率">
          <span
            v-for="(value, index) in snapshot.cpu.perCorePercent.slice(0, 32)"
            :key="index"
            class="core-cell"
            :style="{ opacity: coreOpacity(value) }"
            :title="'核心 ' + (index + 1) + ' · ' + formatPercent(value)"
          />
        </div>
        <p v-else class="card-note">核心利用率暂不可用</p>
      </article>

      <article class="resource-card gpu-card">
        <header class="card-head">
          <span class="card-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <rect x="3" y="5" width="18" height="14" rx="2" />
              <circle cx="9" cy="12" r="3" />
              <path d="M14 9h4M14 12h4M14 15h3M6 2v3M10 2v3M14 2v3M18 2v3M6 19v3M10 19v3M14 19v3M18 19v3" />
            </svg>
          </span>
          <div>
            <h3>GPU</h3>
            <p>{{ primaryGpu?.name || "未检测到独立显卡" }}</p>
          </div>
        </header>

        <div v-if="primaryGpu" class="metric-row">
          <MetricRing :value="primaryGpu.usagePercent" tone="gpu" />
          <div class="metric-chart">
            <SparklineChart :values="gpuHistory" tone="gpu" label="GPU 使用率趋势" :max-value="100" />
            <div class="metric-chips">
              <span>{{ formatPercent(primaryGpu.memoryUsagePercent) }} VRAM</span>
              <span v-if="primaryGpu.temperatureC !== null && primaryGpu.temperatureC !== undefined">
                {{ Math.round(primaryGpu.temperatureC) }}°C
              </span>
              <span v-if="primaryGpu.powerWatts !== null && primaryGpu.powerWatts !== undefined">
                {{ Math.round(primaryGpu.powerWatts) }}W
              </span>
              <span v-if="primaryGpu.usedMemoryBytes !== null">
                {{ formatBytes(primaryGpu.usedMemoryBytes) }}
              </span>
              <span v-if="primaryGpu.totalMemoryBytes !== null">
                / {{ formatBytes(primaryGpu.totalMemoryBytes) }}
              </span>
            </div>
          </div>
        </div>
        <div v-else class="card-empty">
          <strong>GPU 指标不可用</strong>
          <span>驱动或系统接口未暴露利用率；CPU、内存仍会正常刷新。</span>
        </div>

        <div v-if="gpuMemoryUsage !== null" class="linear-meter" aria-label="GPU 显存利用率">
          <span class="linear-fill gpu-fill" :style="{ width: formatPercent(gpuMemoryUsage) }" />
        </div>
      </article>

      <article class="resource-card memory-card">
        <header class="card-head">
          <span class="card-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <rect x="3" y="7" width="18" height="10" rx="2" />
              <path d="M7 7V4M11 7V4M15 7V4M19 7V4M7 17v3M11 17v3M15 17v3M19 17v3M7 11h10M7 14h6" />
            </svg>
          </span>
          <div>
            <h3>内存</h3>
            <p>物理内存与交换空间</p>
          </div>
        </header>

        <div class="memory-main">
          <MetricRing :value="snapshot?.memory.usagePercent ?? null" tone="memory" />
          <div class="memory-copy">
            <strong>{{ memoryUsedLabel }}</strong>
            <span>{{ formatPercent(snapshot?.memory.usagePercent ?? null) }} 使用中</span>
          </div>
        </div>

        <div class="linear-meter large" aria-label="内存利用率">
          <span class="linear-fill memory-fill" :style="{ width: formatPercent(snapshot?.memory.usagePercent) }" />
        </div>

        <div class="memory-foot">
          <span>可用 {{ formatBytes(snapshot?.memory.availableBytes) }}</span>
          <span v-if="snapshot?.memory.swapTotalBytes">
            交换 {{ formatBytes(snapshot.memory.swapUsedBytes) }} /
            {{ formatBytes(snapshot.memory.swapTotalBytes) }}
          </span>
        </div>
      </article>

      <article class="resource-card network-card">
        <header class="card-head">
          <span class="card-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <circle cx="12" cy="12" r="9" />
              <path d="M3 12h18M12 3c3 3.5 3 14 0 18M12 3c-3 3.5-3 14 0 18" />
            </svg>
          </span>
          <div>
            <h3>网络与磁盘</h3>
            <p>吞吐与主磁盘容量</p>
          </div>
        </header>

        <div class="network-rates">
          <div class="rate-line">
            <span class="rate-arrow down" aria-hidden="true">↓</span>
            <strong>{{ formatRate(snapshot?.network.receivedBytesPerSecond) }}</strong>
            <span>下载</span>
          </div>
          <div class="rate-line">
            <span class="rate-arrow up" aria-hidden="true">↑</span>
            <strong>{{ formatRate(snapshot?.network.transmittedBytesPerSecond) }}</strong>
            <span>上传</span>
          </div>
        </div>

        <SparklineChart
          :values="downloadHistory.map((value, index) => value + (uploadHistory[index] ?? 0))"
          tone="network"
          label="网络吞吐趋势"
        />

        <div class="disk-block">
          <div class="disk-copy">
            <span>{{ diskLabel }}</span>
            <strong>{{ formatPercent(primaryDisk?.usagePercent ?? null) }}</strong>
          </div>
          <div class="linear-meter">
            <span class="linear-fill disk-fill" :style="{ width: formatPercent(primaryDisk?.usagePercent) }" />
          </div>
          <div class="disk-foot">
            <span>{{ formatBytes(primaryDisk?.usedBytes) }} 已用</span>
            <span>{{ formatBytes(primaryDisk?.availableBytes) }} 可用</span>
          </div>
        </div>
      </article>
    </div>
  </section>
</template>

<style scoped>
.resource-section {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}

.section-head {
  display: flex;
  align-items: end;
  justify-content: space-between;
  gap: var(--kt-space-4);
  min-block-size: 42px;
}

.eyebrow {
  margin: 0 0 2px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.08em;
}

.section-head h2 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-weight: 700;
  letter-spacing: -0.02em;
}

.section-meta {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.meta-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 9px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.mono {
  font-family: var(--kt-font-mono);
}

.live-dot {
  inline-size: 7px;
  block-size: 7px;
  border-radius: 50%;
  background: var(--kt-success);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--kt-success) 16%, transparent);
}

.resource-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--kt-space-3);
}

.resource-card {
  min-inline-size: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
  padding: var(--kt-space-4);
  background:
    radial-gradient(circle at 100% 0%, color-mix(in srgb, var(--card-accent) 8%, transparent), transparent 42%),
    var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.cpu-card {
  --card-accent: #2ea8df;
}

.gpu-card {
  --card-accent: #34b87a;
}

.memory-card {
  --card-accent: #647bea;
}

.network-card {
  --card-accent: #29a9d8;
}

.card-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-inline-size: 0;
}

.card-icon {
  inline-size: 32px;
  block-size: 32px;
  flex: 0 0 auto;
  display: grid;
  place-items: center;
  color: var(--card-accent);
  background: color-mix(in srgb, var(--card-accent) 10%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--card-accent) 22%, var(--kt-border));
  border-radius: var(--kt-radius-md);
}

.card-icon svg {
  inline-size: 18px;
  block-size: 18px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-linejoin: round;
  stroke-width: 1.6;
}

.card-head h3 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-weight: 700;
}

.card-head p {
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.metric-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.metric-chart {
  min-inline-size: 0;
  flex: 1;
}

.metric-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.metric-chips span {
  padding: 2px 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.core-grid {
  display: grid;
  grid-template-columns: repeat(16, minmax(0, 1fr));
  gap: 4px;
}

.core-cell {
  block-size: 6px;
  border-radius: 2px;
  background: #2ea8df;
}

.card-note,
.card-empty {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.card-empty {
  display: flex;
  flex: 1;
  flex-direction: column;
  justify-content: center;
  gap: 4px;
  min-block-size: 86px;
  padding: var(--kt-space-3);
  background: var(--kt-surface-subtle);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.card-empty strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.linear-meter {
  position: relative;
  overflow: hidden;
  block-size: 6px;
  background: color-mix(in srgb, var(--kt-border) 72%, transparent);
  border-radius: var(--kt-radius-full);
}

.linear-meter.large {
  block-size: 8px;
}

.linear-fill {
  display: block;
  block-size: 100%;
  border-radius: inherit;
  transition: width var(--kt-dur) var(--kt-ease);
}

.gpu-fill {
  background: linear-gradient(90deg, #1eb66c, #47d99a);
}

.memory-fill {
  background: linear-gradient(90deg, #5366de, #30b8cd);
}

.disk-fill {
  background: linear-gradient(90deg, #3c7ed8, #2eb3c2);
}

.memory-main {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
}

.memory-copy {
  min-inline-size: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.memory-copy strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-variant-numeric: tabular-nums;
  letter-spacing: -0.04em;
}

.memory-copy span,
.memory-foot,
.disk-foot {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.memory-foot,
.disk-foot {
  display: flex;
  justify-content: space-between;
  gap: var(--kt-space-2);
}

.network-rates {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--kt-space-2);
}

.rate-line {
  display: flex;
  align-items: baseline;
  gap: 5px;
  min-inline-size: 0;
}

.rate-line strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-variant-numeric: tabular-nums;
}

.rate-line span:last-child {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.rate-arrow {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-md);
  font-weight: 700;
}

.rate-arrow.down {
  color: #2ea8df;
}

.rate-arrow.up {
  color: #9b6cf2;
}

.disk-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}

.disk-copy {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.disk-copy span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.disk-copy strong {
  color: var(--kt-text);
  font-variant-numeric: tabular-nums;
}

@media (max-width: 1180px) {
  .resource-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 680px) {
  .resource-grid {
    grid-template-columns: 1fr;
  }

  .section-head {
    align-items: flex-start;
    flex-direction: column;
  }
}

@media (prefers-reduced-motion: reduce) {
  .linear-fill {
    transition: none;
  }
}
</style>
