<script setup lang="ts">
import { computed } from "vue";
import { clampPercent, formatBytes, formatPercent } from "../lib/format";
import type { ProcessesSnapshot } from "../types";

const props = defineProps<{
  processes: ProcessesSnapshot | null;
}>();

const topCpu = computed(() => props.processes?.topCpu.slice(0, 6) ?? []);
const topMemory = computed(() => props.processes?.topMemory.slice(0, 6) ?? []);

function barWidth(value: number): string {
  return String(clampPercent(value)) + "%";
}
</script>

<template>
  <section class="process-section" aria-labelledby="process-title">
    <header class="section-head">
      <div>
        <p class="eyebrow">BACKGROUND WORKLOAD</p>
        <h2 id="process-title">后台软件占用</h2>
      </div>
      <span v-if="processes" class="meta-pill">
        {{ processes.totalProcesses }} 个活跃进程
      </span>
    </header>

    <div class="process-grid">
      <article class="proc-card">
        <header class="card-head">
          <h3>CPU 占用 Top 6</h3>
          <span>按软件聚合 · 归一化核心占比</span>
        </header>
        <div v-if="topCpu.length" class="proc-list">
          <div v-for="(item, index) in topCpu" :key="'cpu-' + item.name" class="proc-row">
            <div class="proc-meta">
              <span class="proc-rank">{{ index + 1 }}</span>
              <strong class="proc-name">{{ item.displayName }}</strong>
              <span v-if="item.processCount > 1" class="proc-count">×{{ item.processCount }}</span>
            </div>
            <span class="proc-value">{{ formatPercent(item.cpuPercent, 1) }}</span>
            <div class="proc-track">
              <span class="proc-fill cpu-fill" :style="{ width: barWidth(item.cpuPercent) }" />
            </div>
          </div>
        </div>
        <p v-else class="proc-empty">正在采样进程 CPU 占用…</p>
      </article>

      <article class="proc-card">
        <header class="card-head">
          <h3>内存占用 Top 6</h3>
          <span>按软件聚合 · 物理内存占用</span>
        </header>
        <div v-if="topMemory.length" class="proc-list">
          <div v-for="(item, index) in topMemory" :key="'mem-' + item.name" class="proc-row">
            <div class="proc-meta">
              <span class="proc-rank">{{ index + 1 }}</span>
              <strong class="proc-name">{{ item.displayName }}</strong>
              <span v-if="item.processCount > 1" class="proc-count">×{{ item.processCount }}</span>
            </div>
            <span class="proc-value">{{ formatBytes(item.memoryBytes, 1) }}</span>
            <div class="proc-track">
              <span class="proc-fill mem-fill" :style="{ width: barWidth(item.memoryPercent) }" />
            </div>
          </div>
        </div>
        <p v-else class="proc-empty">正在采样进程内存占用…</p>
      </article>
    </div>
  </section>
</template>

<style scoped>
.process-section {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}

.section-head {
  display: flex;
  align-items: end;
  justify-content: space-between;
  gap: var(--kt-space-4);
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

.meta-pill {
  padding: 4px 10px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}

.process-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--kt-space-3);
}

.proc-card {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.card-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--kt-space-2);
}

.card-head h3 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-weight: 700;
}

.card-head span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.proc-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.proc-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  grid-template-rows: auto auto;
  gap: 4px var(--kt-space-3);
  align-items: center;
}

.proc-meta {
  min-inline-size: 0;
  display: flex;
  align-items: center;
  gap: 7px;
}

.proc-rank {
  inline-size: 18px;
  block-size: 18px;
  flex: 0 0 auto;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: 5px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.proc-name {
  overflow: hidden;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.proc-count {
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  border-radius: var(--kt-radius-full);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.proc-value {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-variant-numeric: tabular-nums;
}

.proc-track {
  grid-column: 1 / -1;
  block-size: 5px;
  overflow: hidden;
  background: color-mix(in srgb, var(--kt-border) 75%, transparent);
  border-radius: var(--kt-radius-full);
}

.proc-fill {
  display: block;
  block-size: 100%;
  border-radius: inherit;
  transition: width var(--kt-dur) var(--kt-ease);
}

.cpu-fill {
  background: linear-gradient(90deg, #2ea8df, #51c6ee);
}

.mem-fill {
  background: linear-gradient(90deg, #5c75ef, #879bff);
}

.proc-empty {
  margin: 0;
  padding: var(--kt-space-4);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  text-align: center;
}

@media (max-width: 960px) {
  .process-grid {
    grid-template-columns: 1fr;
  }
}

@media (prefers-reduced-motion: reduce) {
  .proc-fill {
    transition: none;
  }
}
</style>
