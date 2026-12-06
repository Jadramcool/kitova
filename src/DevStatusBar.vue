<script setup lang="ts">
/**
 * 开发环境状态栏：底部一条，实时显示当前项目进程树占用的资源。
 *
 * 只在开发构建里渲染（`App.vue` 用 `import.meta.env.DEV` 判断），
 * 数据来自宿主命令 `dev_metrics`（release 下不存在实现）。
 */
import { computed, ref } from "vue";
import { useDevMetrics } from "./composables/useDevMetrics";

const { latest, history, error } = useDevMetrics();
const open = ref(false);

/** WebView2 子进程数量 —— 用户最常问「怎么占这么多」，一眼给出解释 */
const webviewCount = computed(
  () =>
    latest.value?.procs.filter((p) => p.name.toLowerCase().includes("msedgewebview2")).length ?? 0,
);

function mb(bytes: number) {
  return `${(bytes / 1024 / 1024).toFixed(0)} MB`;
}
function pct(v: number) {
  return `${v.toFixed(1)}%`;
}
function uptime(secs: number) {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return m > 0 ? `${m}m${s}s` : `${s}s`;
}

/**
 * 趋势折线：viewBox 固定 0..100 × 0..24。
 *
 * 量程用「峰值 × 1.2，且不低于一个下限」——按峰值自适应会让平稳数据贴到顶边、
 * 抖动全被放大成噪声；固定量程又会让小幅变化看不见。折中之后：
 * 线在框内的**位置有绝对含义**（CPU 20% 量程 vs 内存 256MB 量程），小幅变化也看得出来。
 */
/**
 * **零基准**的量程上限，取整到「好看的档位」。
 *
 * 为什么不用「峰值 × 1.2」自适应：平稳数据（内存常年一条直线）会永远贴着顶边，
 * 看起来像空图；而纯自适应（按 min..max 拉伸）又把 0.2% 的抖动放大成剧烈波动，
 * 数字和图形互相矛盾。零基准 + 档位取整两头都躲开了：线的高度有绝对含义，
 * 常见的 5% CPU / 500MB 内存也落在框子中间，一眼能看出涨落。
 */
function cpuCeil(peak: number) {
  for (const c of [5, 10, 25, 50, 100]) if (peak <= c) return c;
  return Math.ceil(peak / 100) * 100;
}
function rssCeil(peak: number) {
  const mb = peak / 1024 / 1024;
  for (const c of [256, 512, 768, 1024, 1536, 2048, 4096, 8192]) {
    if (mb <= c) return c * 1024 * 1024;
  }
  return Math.ceil(mb / 1024) * 1024 * 1024;
}
function points(values: number[], span: number) {
  if (values.length < 2) return "";
  return values
    .map((v, i) => {
      const x = (i / (values.length - 1)) * 100;
      const y = 23 - (Math.min(v, span) / span) * 21;
      return `${x.toFixed(2)},${y.toFixed(2)}`;
    })
    .join(" ");
}
/** 面积 = 折线 + 右下角两点闭合（平稳数据看起来是一条带，而不是空框） */
function area(values: number[], span: number) {
  const p = points(values, span);
  return p ? `${p} 100,24 0,24` : "";
}

const cpuPeak = computed(() => {
  if (!open.value) return 0;
  return Math.max(0, ...history.value.map((historyItem) => historyItem.cpu));
});
const rssPeak = computed(() => {
  if (!open.value) return 0;
  return Math.max(0, ...history.value.map((historyItem) => historyItem.rss));
});
const cpuSpan = computed(() => cpuCeil(cpuPeak.value));
const rssSpan = computed(() => rssCeil(rssPeak.value));

const cpuLine = computed(() => {
  if (!open.value) return "";
  return points(
    history.value.map((historyItem) => historyItem.cpu),
    cpuSpan.value,
  );
});
const cpuArea = computed(() => {
  if (!open.value) return "";
  return area(
    history.value.map((historyItem) => historyItem.cpu),
    cpuSpan.value,
  );
});
const rssLine = computed(() => {
  if (!open.value) return "";
  return points(
    history.value.map((historyItem) => historyItem.rss),
    rssSpan.value,
  );
});
const rssArea = computed(() => {
  if (!open.value) return "";
  return area(
    history.value.map((historyItem) => historyItem.rss),
    rssSpan.value,
  );
});
</script>

<template>
  <div class="devbar" :class="{ open }">
    <!-- 展开态：趋势 + 分进程明细（往上弹，不挤压内容） -->
    <transition name="fade">
      <div v-if="open" class="panel">
        <div v-if="error" class="err">{{ error }}</div>
        <template v-else-if="latest">
          <div class="charts">
            <div class="chart">
              <div class="chart-head">
                <span>CPU（单核 = 100%）· 最近 {{ history.length }} 次采样</span>
                <span class="mono"
                  >当前 {{ pct(latest.cpu) }} · 峰 {{ pct(cpuPeak) }} · 刻度 0–{{
                    pct(cpuSpan)
                  }}</span
                >
              </div>
              <div class="spark-wrap">
                <svg class="spark" viewBox="0 0 100 24" preserveAspectRatio="none">
                  <line class="grid" x1="0" y1="11.5" x2="100" y2="11.5" />
                  <polygon class="area" :points="cpuArea" />
                  <polyline :points="cpuLine" />
                </svg>
              </div>
            </div>
            <div class="chart">
              <div class="chart-head">
                <span>内存（工作集）· 最近 {{ history.length }} 次采样</span>
                <span class="mono"
                  >当前 {{ mb(latest.rss) }} · 峰 {{ mb(rssPeak) }} · 刻度 0–{{ mb(rssSpan) }}</span
                >
              </div>
              <div class="spark-wrap">
                <svg class="spark" viewBox="0 0 100 24" preserveAspectRatio="none">
                  <line class="grid" x1="0" y1="11.5" x2="100" y2="11.5" />
                  <polygon class="area" :points="rssArea" />
                  <polyline :points="rssLine" />
                </svg>
              </div>
            </div>
          </div>

          <table class="procs">
            <thead>
              <tr>
                <th>进程</th>
                <th class="num">PID</th>
                <th class="num">内存</th>
                <th class="num">CPU</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="p in latest.procs" :key="p.pid">
                <td class="name" :title="p.name">{{ p.name }}</td>
                <td class="num mono">{{ p.pid }}</td>
                <td class="num mono">{{ mb(p.rss) }}</td>
                <td class="num mono">{{ pct(p.cpu) }}</td>
              </tr>
            </tbody>
          </table>

          <p class="note">
            只统计 Kitova 自身进程树（宿主 + WebView2 子进程）。 Vite / cargo
            由终端启动，不是它的子进程，不在统计内。
          </p>
        </template>
        <div v-else class="err">采样中…</div>
      </div>
    </transition>

    <button class="bar" :title="open ? '收起资源明细' : '展开资源明细'" @click="open = !open">
      <span class="dot" :class="{ busy: (latest?.cpu ?? 0) > 25 }" />
      <span class="dev-tag">DEV</span>
      <template v-if="latest">
        <span class="metric"
          >CPU <b>{{ pct(latest.cpu) }}</b></span
        >
        <span class="sep" />
        <span class="metric"
          >内存 <b>{{ mb(latest.rss) }}</b></span
        >
        <span class="sep" />
        <span class="metric">
          进程 <b>{{ latest.procs.length }}</b>
          <span v-if="webviewCount" class="dim">（WebView2 {{ webviewCount }}）</span>
        </span>
        <span class="sep" />
        <span class="metric"
          >线程 <b>{{ latest.threads }}</b></span
        >
        <span class="sep" />
        <span class="metric"
          >句柄 <b>{{ latest.handles }}</b></span
        >
        <span class="sep" />
        <span class="metric"
          >运行 <b>{{ uptime(latest.uptimeSecs) }}</b></span
        >
      </template>
      <span v-else-if="error" class="metric err-text">{{ error }}</span>
      <span v-else class="metric dim">采样中…</span>
      <span class="spacer" />
      <span class="chev">{{ open ? "\ue70d" : "\ue70e" }}</span>
    </button>
  </div>
</template>

<style scoped>
/* 与标题栏同一种外壳色：它是开发期的常驻条，不该抢内容区的注意力 */
.devbar {
  flex-shrink: 0;
  position: relative;
  background: var(--kt-chrome-bg);
  border-top: 1px solid var(--kt-chrome-border);
  color: var(--kt-chrome-fg);
  user-select: none;
}
.bar {
  width: 100%;
  height: 26px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 var(--kt-space-3);
  border: 0;
  background: transparent;
  color: inherit;
  font-size: var(--kt-fs-sm);
  text-align: left;
  cursor: pointer;
}
.bar:hover {
  background: var(--kt-chrome-hover-bg);
}
.dev-tag {
  padding: 0 5px;
  border-radius: var(--kt-radius-xs);
  background: var(--kt-accent);
  color: var(--kt-accent-fg);
  font-weight: 700;
  font-size: 9px;
  letter-spacing: 0.06em;
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: var(--kt-radius-full);
  background: var(--kt-success);
}
/* CPU 上来了变个色：一眼看出「谁在吃 CPU」 */
.dot.busy {
  background: var(--kt-warning);
}
.metric b {
  font-variant-numeric: tabular-nums;
  color: var(--kt-chrome-fg-strong);
}
.sep {
  width: 1px;
  height: 12px;
  background: var(--kt-chrome-border);
}
.dim {
  color: var(--kt-chrome-fg-dim);
}
.err-text {
  color: var(--kt-danger);
}
.spacer {
  flex: 1;
}
.chev {
  font-family: var(--kt-font-icon);
  line-height: 1;
  color: var(--kt-chrome-fg-dim);
}

/* ---------- 展开面板 ---------- */
.panel {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 26px;
  padding: var(--kt-space-3) var(--kt-space-4);
  background: var(--kt-surface);
  border-top: 1px solid var(--kt-border);
  box-shadow: var(--kt-shadow-pop);
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  max-height: 320px;
  overflow-y: auto;
}
.charts {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
  gap: var(--kt-space-4);
  margin-bottom: var(--kt-space-3);
}
.chart-head {
  display: flex;
  justify-content: space-between;
  gap: var(--kt-space-3);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
  margin-bottom: 4px;
}
/* 图表：底 + 中线网格 + 面积 + 折线，右上角标出量程上限 */
.spark-wrap {
  position: relative;
}
.spark {
  width: 100%;
  height: 44px;
  display: block;
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-sm);
}
.spark .grid {
  stroke: var(--kt-border);
  stroke-width: 1;
  stroke-dasharray: 3 3;
  vector-effect: non-scaling-stroke;
}
.spark .area {
  fill: var(--kt-accent);
  opacity: 0.14;
  stroke: none;
}
.spark polyline {
  fill: none;
  stroke: var(--kt-accent);
  stroke-width: 1.6;
  stroke-linejoin: round;
  vector-effect: non-scaling-stroke;
}

.procs {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--kt-fs-xs);
}
.procs th {
  text-align: left;
  font-weight: 600;
  color: var(--kt-text-muted);
  padding: 4px 6px;
  border-bottom: 1px solid var(--kt-border);
}
.procs td {
  padding: 4px 6px;
  border-bottom: 1px solid var(--kt-border);
}
.procs tr:last-child td {
  border-bottom: 0;
}
.procs .num {
  text-align: right;
  white-space: nowrap;
}
.procs .name {
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mono {
  font-family: var(--kt-font-mono);
  font-variant-numeric: tabular-nums;
}
.note {
  margin-top: var(--kt-space-3);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
  color: var(--kt-text-muted);
}
.err {
  color: var(--kt-danger);
  font-size: var(--kt-fs-sm);
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity var(--kt-dur-fast) var(--kt-ease);
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
