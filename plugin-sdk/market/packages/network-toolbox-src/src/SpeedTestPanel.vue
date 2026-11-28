<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { api } from "./api";
import { errorText, formatBytes, formatDuration, formatMbps, formatMegabytesPerSecond } from "./lib/network";
import type {
  SpeedTestDurationSeconds,
  SpeedTestMode,
  SpeedTestProvider,
  SpeedTestSnapshot,
  SpeedTestThreads,
} from "./types";

interface SpeedProviderOption {
  id: SpeedTestProvider;
  label: string;
  host: string;
  caption: string;
}

interface SpeedStateSummary {
  running: boolean;
  text: string;
  tone: "ok" | "err" | "muted";
}

const DOWNLOAD_PROVIDERS: SpeedProviderOption[] = [
  {
    id: "tuna",
    label: "清华镜像",
    host: "mirrors.tuna.tsinghua.edu.cn",
    caption: "国内 CDN · 128 MiB 分段",
  },
  {
    id: "cloudflare",
    label: "Cloudflare",
    host: "speed.cloudflare.com",
    caption: "国际线路 · 64 MiB 分段续测",
  },
  {
    id: "custom",
    label: "自定义网址",
    host: "任意 HTTP 文件",
    caption: "适合本地运营商 / CDN",
  },
];

const DURATION_OPTIONS: { value: SpeedTestDurationSeconds; label: string; hint: string }[] = [
  { value: 10, label: "10 秒", hint: "快速" },
  { value: 20, label: "20 秒", hint: "标准" },
  { value: 30, label: "30 秒", hint: "稳定" },
];

const THREAD_OPTIONS: { value: SpeedTestThreads; label: string; hint: string }[] = [
  { value: 1, label: "1 线程", hint: "单连接" },
  { value: 4, label: "4 线程", hint: "推荐" },
  { value: 8, label: "8 线程", hint: "高带宽" },
];

const UPLOAD_PROVIDERS: SpeedProviderOption[] = [
  {
    id: "cloudflare",
    label: "Cloudflare",
    host: "speed.cloudflare.com",
    caption: "国际线路 · 按所选时长测试",
  },
];

const emit = defineEmits<{
  state: [summary: SpeedStateSummary];
}>();

function storedSpeedMode(): SpeedTestMode {
  try {
    return sessionStorage.getItem("network-toolbox-speed-mode") === "upload" ? "upload" : "download";
  } catch {
    return "download";
  }
}

function storedSpeedThreads(): SpeedTestThreads {
  try {
    const value = Number(sessionStorage.getItem("network-toolbox-speed-threads"));
    return value === 4 || value === 8 ? value : 1;
  } catch {
    return 1;
  }
}

function storedSpeedDuration(): SpeedTestDurationSeconds {
  try {
    const value = Number(sessionStorage.getItem("network-toolbox-speed-duration"));
    return value === 10 || value === 20 ? value : 30;
  } catch {
    return 30;
  }
}

const mode = ref<SpeedTestMode>(storedSpeedMode());
const durationSeconds = ref<SpeedTestDurationSeconds>(storedSpeedDuration());
const threads = ref<SpeedTestThreads>(storedSpeedThreads());
const selectedProvider = ref<SpeedTestProvider>(mode.value === "upload" ? "cloudflare" : "tuna");
const customUrl = ref("");
const state = shallowRef<SpeedTestSnapshot | null>(null);
const localError = ref("");
let pollTimer: number | undefined;
let pollInFlight = false;
let initialization: Promise<void> | null = null;

const providers = computed(() => (mode.value === "upload" ? UPLOAD_PROVIDERS : DOWNLOAD_PROVIDERS));
const provider = computed(
  () => providers.value.find((item) => item.id === selectedProvider.value) ?? providers.value[0],
);
const running = computed(
  () =>
    state.value?.status === "connecting" ||
    state.value?.status === "downloading" ||
    state.value?.status === "uploading" ||
    state.value?.status === "cancelling",
);
const cancelling = computed(() => state.value?.status === "cancelling");
const selectedThreads = computed<SpeedTestThreads>(() => (mode.value === "upload" ? 1 : threads.value));
const displayMbps = computed(() => {
  const current = state.value;
  if (!current) return 0;
  if (running.value) return current.instantMbps || current.averageMbps;
  return current.stableMbps || current.transferMbps || current.averageMbps;
});
const mainSpeedCaption = computed(() => {
  if (running.value) return "最近 5 秒";
  if (state.value?.status === "completed") return "稳定速度";
  return "等待开始";
});
const stableWindowSeconds = computed(
  () => state.value?.stableWindowSeconds ?? Math.min(durationSeconds.value, 15),
);
const flowProgress = computed(() => state.value?.flowProgressPercent ?? 0);
const timeProgress = computed(() => state.value?.timeProgressPercent ?? 0);
const instantMbps = computed(() => state.value?.instantMbps ?? 0);
const averageMbps = computed(() => state.value?.averageMbps ?? 0);
const stableMbps = computed(() => state.value?.stableMbps ?? 0);
const failedThreads = computed(() => state.value?.failedThreads ?? 0);
const customError = computed(() => {
  if (mode.value !== "download" || selectedProvider.value !== "custom") return "";
  const value = customUrl.value.trim();
  if (!value) return "请输入要测速的网址";
  try {
    const parsed = new URL(value);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return "只支持 http:// 或 https:// 网址";
    }
    if (parsed.username || parsed.password) return "网址不能包含用户名或密码";
    return "";
  } catch {
    return "网址格式不正确";
  }
});
const canStart = computed(
  () => !running.value && (mode.value !== "download" || selectedProvider.value !== "custom" || customError.value === ""),
);
const selectedByteLimit = computed(() => {
  const mib = 1024 * 1024;
  if (mode.value === "upload") {
    if (durationSeconds.value === 10) return 256 * mib;
    if (durationSeconds.value === 20) return 512 * mib;
    return 1024 * mib;
  }
  if (durationSeconds.value === 10) return 1024 * mib;
  if (durationSeconds.value === 20) return 2048 * mib;
  return 4096 * mib;
});
const dialStyle = computed(() => ({ "--speed-progress": `${timeProgress.value}%` }));
const statusText = computed(() => {
  switch (state.value?.status) {
    case "connecting":
      return "正在连接测速目标";
    case "downloading":
      return "正在接收测速样本";
    case "uploading":
      return "正在发送上传样本";
    case "cancelling":
      return "正在停止测速";
    case "completed":
      return "测速完成";
    case "cancelled":
      return "测速已取消";
    case "failed":
      return "测速失败";
    default:
      return "等待开始";
  }
});
const statusTone = computed<"idle" | "running" | "ok" | "err" | "muted">(() => {
  switch (state.value?.status) {
    case "connecting":
    case "downloading":
    case "uploading":
    case "cancelling":
      return "running";
    case "completed":
      return "ok";
    case "failed":
      return "err";
    case "cancelled":
      return "muted";
    default:
      return "idle";
  }
});
const resultHost = computed(() => {
  const value = state.value?.finalUrl || state.value?.requestedUrl;
  if (!value) return provider.value.host;
  try {
    return new URL(value).host;
  } catch {
    return value;
  }
});
const sampleNote = computed(() => {
  const current = state.value;
  const currentMode = current?.mode ?? mode.value;
  const currentDuration = current?.durationSeconds ?? durationSeconds.value;
  const fallback =
    currentMode === "upload"
      ? `单连接上传测速，最长运行 ${currentDuration} 秒或达到流量上限。`
      : `${current?.threads ?? threads.value} 线程下载测速，最长运行 ${currentDuration} 秒或达到流量上限。`;
  if (!current || current.status === "idle") return fallback;
  switch (current.stopReason) {
    case "sizeLimit":
      return currentMode === "upload"
        ? `达到 ${formatBytes(current.byteLimitBytes)} 上传流量上限，最终值取最后 ${current.stableWindowSeconds} 秒平均。`
        : `达到 ${formatBytes(current.byteLimitBytes)} 下载流量上限，最终值取最后 ${current.stableWindowSeconds} 秒平均。`;
    case "timeLimit":
      return `达到 ${currentDuration} 秒，最终值取最后 ${current.stableWindowSeconds} 秒平均。`;
    case "cancelled":
      return "任务已取消，当前结果仅供参考。";
    case "completed":
      return currentMode === "upload"
        ? "上传样本发送完成。"
        : current.transferredBytes < 256 * 1024
          ? "响应样本较小，结果波动可能较大。"
          : "目标响应已读取完毕。";
    default:
      return fallback;
  }
});
const footerSummary = computed<SpeedStateSummary>(() => {
  if (localError.value) return { running: false, text: `测速失败 · ${localError.value}`, tone: "err" };
  const current = state.value;
  const currentMode = current?.mode ?? mode.value;
  const ready =
    currentMode === "upload"
      ? "测速就绪 · 单连接上传"
      : `测速就绪 · ${current?.threads ?? threads.value} 线程下载`;
  if (!current) return { running: false, text: ready, tone: "muted" };
  if (
    current.status === "connecting" ||
    current.status === "downloading" ||
    current.status === "uploading" ||
    current.status === "cancelling"
  ) {
    return {
      running: true,
      text:
        current.status === "cancelling"
          ? "正在停止测速…"
          : `最近 5 秒 · ${formatMbps(displayMbps.value)} Mbps · ${formatMegabytesPerSecond(displayMbps.value)}`,
      tone: "muted",
    };
  }
  if (current.status === "completed") {
    const verb = currentMode === "upload" ? "上传" : "下载";
    return {
      running: false,
      text: `${verb}稳定速度 · ${formatMbps(displayMbps.value)} Mbps · ${formatMegabytesPerSecond(displayMbps.value)}`,
      tone: "ok",
    };
  }
  if (current.status === "failed") {
    return { running: false, text: `测速失败 · ${current.error ?? "请稍后重试"}`, tone: "err" };
  }
  if (current.status === "cancelled") return { running: false, text: "测速已取消", tone: "muted" };
  return { running: false, text: ready, tone: "muted" };
});

function selectDuration(next: SpeedTestDurationSeconds) {
  if (running.value || durationSeconds.value === next) return;
  durationSeconds.value = next;
  state.value = null;
  localError.value = "";
}

function selectThreads(next: SpeedTestThreads) {
  if (running.value || threads.value === next) return;
  threads.value = next;
  state.value = null;
  localError.value = "";
}

function selectMode(next: SpeedTestMode) {
  if (running.value || mode.value === next) return;
  mode.value = next;
  selectedProvider.value = next === "download" ? "tuna" : "cloudflare";
  state.value = null;
  localError.value = "";
}

function selectProvider(id: SpeedTestProvider) {
  if (running.value || selectedProvider.value === id) return;
  selectedProvider.value = id;
  state.value = null;
  localError.value = "";
}

function invalidateSpeedResult() {
  if (running.value) return;
  state.value = null;
  localError.value = "";
}

function publishState() {
  emit("state", footerSummary.value);
}

function clearPollTimer() {
  if (pollTimer !== undefined) {
    window.clearTimeout(pollTimer);
    pollTimer = undefined;
  }
}

function schedulePoll(delay = 250) {
  clearPollTimer();
  pollTimer = window.setTimeout(() => {
    void poll();
  }, delay);
}

async function poll() {
  if (pollInFlight) return;
  pollInFlight = true;
  try {
    const next = await api.pollSpeedTest();
    state.value = next;
    if (next.mode) mode.value = next.mode;
    if (next.durationSeconds === 10 || next.durationSeconds === 20 || next.durationSeconds === 30) {
      durationSeconds.value = next.durationSeconds;
    }
    if (next.threads === 1 || next.threads === 4 || next.threads === 8) {
      threads.value = next.threads;
    }
    if (next.provider) {
      selectedProvider.value = next.provider;
      if (next.provider === "custom" && next.requestedUrl) customUrl.value = next.requestedUrl;
    }
    localError.value = "";
    if (running.value) schedulePoll();
    else clearPollTimer();
  } catch (reason) {
    localError.value = errorText(reason);
    clearPollTimer();
  } finally {
    pollInFlight = false;
    publishState();
  }
}

async function start() {
  if (initialization) {
    await initialization;
    initialization = null;
  }
  if (running.value) return;
  if (selectedProvider.value === "custom" && customError.value) {
    localError.value = customError.value;
    return;
  }
  localError.value = "";
  try {
    state.value = await api.startSpeedTest(
      mode.value,
      selectedProvider.value,
      durationSeconds.value,
      selectedThreads.value,
      selectedProvider.value === "custom" ? customUrl.value.trim() : null,
    );
    schedulePoll(120);
  } catch (reason) {
    localError.value = errorText(reason);
  } finally {
    publishState();
  }
}

async function cancel() {
  if (!running.value) return;
  localError.value = "";
  try {
    state.value = await api.cancelSpeedTest();
    schedulePoll(120);
  } catch (reason) {
    localError.value = errorText(reason);
  } finally {
    publishState();
  }
}

watch([state, localError, running], publishState, { flush: "post" });
watch(mode, (value) => {
  try {
    sessionStorage.setItem("network-toolbox-speed-mode", value);
  } catch {
    // 隐私模式或存储不可用时仅影响本次记住模式。
  }
});
watch(durationSeconds, (value) => {
  try {
    sessionStorage.setItem("network-toolbox-speed-duration", String(value));
  } catch {
    // 隐私模式或存储不可用时仅影响本次记住时长。
  }
});
watch(threads, (value) => {
  try {
    sessionStorage.setItem("network-toolbox-speed-threads", String(value));
  } catch {
    // 隐私模式或存储不可用时仅影响本次记住线程数。
  }
});

onMounted(() => {
  initialization = poll();
  publishState();
});

onBeforeUnmount(() => {
  clearPollTimer();
});

defineExpose({ start, cancel });
</script>

<template>
  <section class="speed-page" aria-label="网络测速">
    <article class="speed-panel">
      <header class="speed-head">
        <div>
          <span class="eyebrow">{{ mode === "upload" ? "BOUNDED UPLOAD TEST" : "BOUNDED DOWNLOAD TEST" }}</span>
          <h1>网络测速</h1>
          <p>{{ mode === "upload" ? "测试当前线路到测速节点的单连接上传能力。" : `测试当前线路到目标节点的 ${selectedThreads} 线程下载能力与首字节延迟。` }}</p>
        </div>
        <button
          type="button"
          class="speed-action"
          :class="{ cancel: running }"
          :disabled="!running && !canStart"
          @click="running ? cancel() : start()"
        >
          <svg v-if="running" viewBox="0 0 20 20" aria-hidden="true">
            <rect x="5.5" y="5.5" width="9" height="9" rx="1" />
          </svg>
          <svg v-else viewBox="0 0 20 20" aria-hidden="true">
            <path d="M4 10h12M11.5 5.5 16 10l-4.5 4.5" />
          </svg>
          {{ cancelling ? "停止中…" : running ? "停止测速" : "开始测速" }}
        </button>
      </header>

      <div class="speed-mode-switch" role="tablist" aria-label="测速方向">
        <button
          type="button"
          role="tab"
          :aria-selected="mode === 'download'"
          :class="{ active: mode === 'download' }"
          :disabled="running"
          @click="selectMode('download')"
        >
          <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 3v12M5.5 10.5 10 15l4.5-4.5M4 17h12" /></svg>
          <span><strong>下载测速</strong><small>当前线路下载到本机</small></span>
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="mode === 'upload'"
          :class="{ active: mode === 'upload' }"
          :disabled="running"
          @click="selectMode('upload')"
        >
          <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 17V5M5.5 9.5 10 5l4.5 4.5M4 3h12" /></svg>
          <span><strong>上传测速</strong><small>本机发送到测速节点</small></span>
        </button>
      </div>

      <div class="speed-duration-row">
        <span>测试时长</span>
        <div class="speed-duration-group" role="radiogroup" aria-label="测试时长">
          <button
            v-for="item in DURATION_OPTIONS"
            :key="item.value"
            type="button"
            role="radio"
            :aria-checked="durationSeconds === item.value"
            :class="{ active: durationSeconds === item.value }"
            :disabled="running"
            @click="selectDuration(item.value)"
          >
            <strong>{{ item.label }}</strong>
            <small>{{ item.hint }}</small>
          </button>
        </div>
        <small>流量上限 {{ formatBytes(selectedByteLimit) }}</small>
      </div>

      <div v-if="mode === 'download'" class="speed-thread-row">
        <span>并发连接</span>
        <div class="speed-thread-group" role="radiogroup" aria-label="下载线程数">
          <button
            v-for="item in THREAD_OPTIONS"
            :key="item.value"
            type="button"
            role="radio"
            :aria-checked="threads === item.value"
            :class="{ active: threads === item.value }"
            :disabled="running"
            @click="selectThreads(item.value)"
          >
            <strong>{{ item.label }}</strong>
            <small>{{ item.hint }}</small>
          </button>
        </div>
        <small>多线程更接近线路峰值</small>
      </div>

      <div class="provider-group" role="radiogroup" aria-label="测速目标">
        <button
          v-for="item in providers"
          :key="item.id"
          type="button"
          role="radio"
          :aria-checked="selectedProvider === item.id"
          :class="{ active: selectedProvider === item.id }"
          :disabled="running"
          @click="selectProvider(item.id)"
        >
          <span class="provider-radio" aria-hidden="true" />
          <span class="provider-copy">
            <strong>{{ item.label }}</strong>
            <small>{{ item.host }}</small>
            <em>{{ item.caption }}</em>
          </span>
        </button>
      </div>

      <label v-if="mode === 'download' && selectedProvider === 'custom'" class="custom-speed-field">
        <span>测速文件网址</span>
        <input
          v-model="customUrl"
          type="url"
          class="input"
          placeholder="https://cdn.example.com/100mb.bin"
          spellcheck="false"
          :disabled="running"
          @input="invalidateSpeedResult"
        />
        <small :class="{ invalid: customError }">{{ customError || "建议使用支持 Range 的大文件直链" }}</small>
      </label>

      <div class="speed-stage" :class="statusTone">
        <div class="speed-dial" :style="dialStyle">
          <div class="speed-dial-core">
            <span>{{ mainSpeedCaption }}</span>
            <strong>{{ formatMbps(displayMbps) }}</strong>
            <small>Mbps</small>
            <em>≈ {{ formatMegabytesPerSecond(displayMbps) }}</em>
          </div>
        </div>

        <div class="speed-live" aria-live="polite">
          <div class="speed-status-row">
            <span class="status-dot" aria-hidden="true" />
            <div>
              <strong>{{ statusText }}</strong>
              <p>{{ resultHost }}</p>
            </div>
            <div class="speed-chips">
              <span v-if="state?.statusCode" class="status-code">HTTP {{ state.statusCode }}</span>
              <span v-if="mode === 'download'" class="status-code">
                {{ state?.threads ?? selectedThreads }} 线程
              </span>
              <span v-if="failedThreads" class="status-code failed">{{ failedThreads }} 失败</span>
              <span v-if="mode === 'download'" class="status-code">
                首字节 {{ formatDuration(state?.ttfbMs ?? null) }}
              </span>
            </div>
          </div>

          <div class="speed-track" :class="{ active: running, complete: timeProgress >= 100 }">
            <span :style="{ width: `${timeProgress}%` }" />
          </div>

          <div class="speed-facts speed-facts-primary">
            <div>
              <span>最近 5 秒</span>
              <strong>{{ formatMbps(instantMbps) }} Mbps</strong>
              <small>{{ formatMegabytesPerSecond(instantMbps) }}</small>
            </div>
            <div>
              <span>最后 {{ stableWindowSeconds }} 秒</span>
              <strong>{{ formatMbps(stableMbps) }} Mbps</strong>
              <small>{{ formatMegabytesPerSecond(stableMbps) }}</small>
            </div>
            <div>
              <span>全程平均</span>
              <strong>{{ formatMbps(averageMbps) }} Mbps</strong>
              <small>{{ formatMegabytesPerSecond(averageMbps) }}</small>
            </div>
            <div>
              <span>{{ mode === "upload" ? "已发送" : "已读取" }}</span>
              <strong>{{ formatBytes(state?.transferredBytes ?? 0) }}</strong>
              <small>{{ formatBytes(state?.byteLimitBytes ?? selectedByteLimit) }} 上限</small>
            </div>
          </div>

          <div class="speed-facts speed-facts-secondary">
            <div>
              <span>流量用量</span>
              <strong>{{ flowProgress.toFixed(1) }}%</strong>
              <small>{{ formatBytes(state?.transferredBytes ?? 0) }} / {{ formatBytes(state?.byteLimitBytes ?? selectedByteLimit) }}</small>
            </div>
            <div>
              <span>时间进度</span>
              <strong>{{ timeProgress.toFixed(0) }}%</strong>
              <small>{{ formatDuration(state?.elapsedMs ?? 0) }} / {{ durationSeconds }} s</small>
            </div>
            <div>
              <span>{{ mode === "upload" ? "方向" : "稳定采样" }}</span>
              <strong>{{ mode === "upload" ? "单连接上行" : `最后 ${stableWindowSeconds} 秒` }}</strong>
              <small>{{ mode === "upload" ? "Cloudflare 节点" : `${state?.threads ?? selectedThreads} 线程聚合` }}</small>
            </div>
            <div>
              <span>用时</span>
              <strong>{{ formatDuration(state?.elapsedMs ?? 0) }}</strong>
              <small>目标 {{ durationSeconds }} 秒</small>
            </div>
          </div>

          <p class="sample-note">{{ sampleNote }}</p>
        </div>
      </div>

      <div v-if="localError || state?.error" class="speed-error" role="alert">
        <span aria-hidden="true">!</span>
        <div>
          <strong>本次测速未完成</strong>
          <p>{{ localError || state?.error }}</p>
        </div>
        <button v-if="!running" type="button" @click="start">重试</button>
      </div>
    </article>

    <aside class="speed-explainer">
      <header>
        <span class="eyebrow">HOW TO READ</span>
        <h2>结果怎么看</h2>
        <p>它回答“当前设备此刻与该节点之间的{{ mode === "upload" ? "上传" : "下载" }}能力”，不等于运营商套餐标称带宽。</p>
      </header>

      <div class="explain-list">
        <div class="explain-item">
          <span class="explain-index">01</span>
          <div>
            <strong>节点不同，结果会不同</strong>
            <p>跨运营商、国际出口、CDN 命中率和本地 Wi-Fi 都会影响速度。</p>
          </div>
        </div>
        <div class="explain-item">
          <span class="explain-index">02</span>
          <div>
            <strong>{{ mode === "upload" ? "上传固定单连接" : "并发数决定测试上限" }}</strong>
            <p>{{ mode === "upload" ? "上传只使用一条连接，结果更接近单任务上传体验。" : "单线程反映真实下载体验；4 / 8 线程用于判断线路能否达到更高总吞吐。" }}</p>
          </div>
        </div>
        <div class="explain-item">
          <span class="explain-index">03</span>
          <div>
            <strong>{{ mode === "upload" ? "上传不会读取本地文件" : "下载不会保存文件" }}</strong>
            <p>{{ mode === "upload" ? "测试数据由内存生成，只发送到 Cloudflare 测速节点，不读取、不上传本地文件。" : "响应数据进入内存缓冲区后立即丢弃，不会写入磁盘。" }}</p>
          </div>
        </div>
      </div>

      <div class="speed-result-meta">
        <div>
          <span>本次目标</span>
          <code>{{ provider.host }}</code>
        </div>
        <div>
          <span>稳定速度</span>
          <strong>{{ formatMbps(stableMbps) }} Mbps · {{ formatMegabytesPerSecond(stableMbps) }}</strong>
        </div>
        <div>
          <span>稳定窗口</span>
          <strong>最后 {{ stableWindowSeconds }} 秒</strong>
        </div>
        <div>
          <span>结果状态</span>
          <strong>{{ state?.stopReason === "sizeLimit" ? (mode === "upload" ? "上传样本发送完成" : "下载样本读取完成") : sampleNote }}</strong>
        </div>
      </div>

      <div class="speed-boundary">
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <path d="M10 2.8 17.2 16H2.8L10 2.8Z" />
          <path d="M10 7v4.3M10 14.1v.1" />
        </svg>
        <p>{{ mode === "upload" ? `最长运行 ${durationSeconds} 秒、最多发送 ${formatBytes(selectedByteLimit)}。上传仅使用 Cloudflare 测速节点，测试数据由内存生成。` : `${selectedThreads} 线程下载，最长运行 ${durationSeconds} 秒、最多下载 ${formatBytes(selectedByteLimit)}。自定义网址的流量会计入你的网络套餐。` }}</p>
      </div>
    </aside>
  </section>
</template>

<style scoped>
.speed-page {
  min-height: 100%;
  display: grid;
  grid-template-columns: minmax(0, 1.45fr) minmax(320px, 0.75fr);
  gap: var(--kt-space-3);
}

.speed-panel,
.speed-explainer {
  min-width: 0;
  min-height: 560px;
  padding: var(--kt-space-5);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-card);
}

.speed-panel {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  background:
    radial-gradient(circle at 96% 0%, color-mix(in srgb, var(--kt-accent-soft) 55%, transparent), transparent 32%),
    var(--kt-surface);
}

.eyebrow {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  letter-spacing: 0.08em;
}

.speed-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-3);
}

.speed-head h1,
.speed-explainer h2 {
  margin: 2px 0 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-weight: 650;
  line-height: 1.25;
}

.speed-head p,
.speed-explainer header p {
  margin-top: 3px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.5;
}

.speed-action {
  min-height: 34px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 6px 12px;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid var(--kt-accent);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  font-weight: 650;
  white-space: nowrap;
}

.speed-action:hover:not(:disabled) {
  background: var(--kt-accent-hover);
  border-color: var(--kt-accent-hover);
}

.speed-action.cancel {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-color: color-mix(in srgb, var(--kt-danger) 40%, var(--kt-border));
}

.speed-action svg {
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.speed-action:disabled {
  cursor: not-allowed;
  opacity: 0.48;
}


.speed-mode-switch {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 5px;
  padding: 4px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.speed-mode-switch button {
  min-width: 0;
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  text-align: left;
  color: var(--kt-text-muted);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.speed-mode-switch button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.speed-mode-switch button.active {
  color: var(--kt-text);
  background: var(--kt-surface);
  border-color: var(--kt-border-strong);
  box-shadow: var(--kt-shadow-card);
}

.speed-mode-switch button:disabled {
  cursor: not-allowed;
  opacity: 0.62;
}

.speed-mode-switch svg {
  width: 17px;
  height: 17px;
  flex: 0 0 17px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.45;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.speed-mode-switch button > span {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.speed-mode-switch strong {
  font-size: var(--kt-fs-sm);
}

.speed-mode-switch small {
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}


.speed-duration-row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  gap: var(--kt-space-3);
  align-items: center;
  padding: 8px 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.speed-duration-row > span {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.speed-duration-row > small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.speed-duration-group {
  display: flex;
  gap: 5px;
}

.speed-duration-group button {
  min-width: 76px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 5px 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.speed-duration-group button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.speed-duration-group button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 44%, var(--kt-border));
}

.speed-duration-group button:disabled {
  cursor: not-allowed;
  opacity: 0.62;
}

.speed-duration-group strong {
  font-size: var(--kt-fs-xs);
}

.speed-duration-group small {
  color: inherit;
  font-size: var(--kt-fs-xs);
  opacity: 0.72;
}


.speed-thread-row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  gap: var(--kt-space-3);
  align-items: center;
  padding: 8px 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.speed-thread-row > span {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.speed-thread-row > small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.speed-thread-group {
  display: flex;
  gap: 5px;
}

.speed-thread-group button {
  min-width: 88px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 5px 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.speed-thread-group button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.speed-thread-group button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 44%, var(--kt-border));
}

.speed-thread-group button:disabled {
  cursor: not-allowed;
  opacity: 0.62;
}

.speed-thread-group strong {
  font-size: var(--kt-fs-xs);
}

.speed-thread-group small {
  color: inherit;
  font-size: var(--kt-fs-xs);
  opacity: 0.72;
}

.provider-group {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: 7px;
}

.provider-group button {
  min-width: 0;
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 9px 10px;
  text-align: left;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}

.provider-group button:hover:not(:disabled) {
  background: var(--kt-surface-hover);
  border-color: var(--kt-border-strong);
}

.provider-group button.active {
  color: var(--kt-text);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 48%, var(--kt-border));
}

.provider-group button:disabled {
  cursor: not-allowed;
  opacity: 0.62;
}

.provider-radio {
  width: 11px;
  height: 11px;
  flex: 0 0 11px;
  margin-top: 3px;
  border: 1px solid var(--kt-border-strong);
  border-radius: 50%;
}

.provider-group button.active .provider-radio {
  border: 3px solid var(--kt-accent);
  background: var(--kt-surface);
}

.provider-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.provider-copy strong,
.provider-copy small,
.provider-copy em {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.provider-copy strong {
  color: inherit;
  font-size: var(--kt-fs-sm);
}

.provider-copy small {
  margin-top: 1px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.provider-copy em {
  margin-top: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-style: normal;
}

.custom-speed-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.custom-speed-field > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.custom-speed-field .input {
  height: 32px;
}

.custom-speed-field small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.custom-speed-field small.invalid {
  color: var(--kt-danger);
}

.speed-stage {
  flex: 1;
  min-height: 300px;
  display: grid;
  grid-template-columns: 184px minmax(0, 1fr);
  align-items: center;
  gap: var(--kt-space-5);
  padding: var(--kt-space-4);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.speed-dial {
  --speed-progress: 0%;
  position: relative;
  width: 176px;
  height: 176px;
  display: grid;
  place-items: center;
  background: conic-gradient(var(--kt-accent) var(--speed-progress), var(--kt-surface-hover) 0);
  border-radius: 50%;
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--kt-border) 65%, transparent);
  transition: background var(--kt-dur-slow) var(--kt-ease);
}

.speed-dial::after {
  content: "";
  position: absolute;
  inset: 10px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 50%;
}

.speed-dial-core {
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
}

.speed-dial-core span {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.1em;
}

.speed-dial-core strong {
  margin-top: 3px;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: clamp(1.65rem, 4vw, 2.35rem);
  font-variant-numeric: tabular-nums;
  line-height: 1;
}

.speed-dial-core small {
  margin-top: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.speed-dial-core em {
  margin-top: 3px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-style: normal;
}

.speed-stage.ok .speed-dial {
  background: conic-gradient(var(--kt-success) var(--speed-progress), var(--kt-surface-hover) 0);
}

.speed-stage.err .speed-dial {
  background: conic-gradient(var(--kt-danger) var(--speed-progress), var(--kt-surface-hover) 0);
}

.speed-live {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}

.speed-status-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 9px;
}

.status-dot {
  width: 9px;
  height: 9px;
  flex: 0 0 9px;
  background: var(--kt-text-muted);
  border-radius: 50%;
}

.speed-stage.running .status-dot {
  background: var(--kt-accent);
  animation: speed-pulse 0.9s ease-in-out infinite alternate;
}

.speed-stage.ok .status-dot { background: var(--kt-success); }
.speed-stage.err .status-dot { background: var(--kt-danger); }

.speed-status-row > div {
  min-width: 0;
  flex: 1;
}

.speed-status-row strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
}

.speed-status-row p {
  overflow: hidden;
  margin-top: 2px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-chips {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 4px;
}

.status-code {
  padding: 3px 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.status-code.failed {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}

.speed-track {
  position: relative;
  height: 7px;
  overflow: hidden;
  background: var(--kt-surface-hover);
  border-radius: var(--kt-radius-full);
}

.speed-track > span {
  display: block;
  height: 100%;
  background: var(--kt-accent);
  border-radius: inherit;
  transition: width 180ms linear;
}

.speed-track.active > span {
  box-shadow: 0 0 12px color-mix(in srgb, var(--kt-accent) 55%, transparent);
}

.speed-track.complete > span {
  background: var(--kt-success);
}

.speed-facts {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 5px;
}

.speed-facts > div {
  min-width: 0;
  padding: 7px 8px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.speed-facts span,
.speed-facts strong {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-facts span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.speed-facts strong {
  margin-top: 3px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-variant-numeric: tabular-nums;
}

.speed-facts small {
  display: block;
  margin-top: 2px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.35;
  white-space: normal;
  overflow-wrap: anywhere;
}

.speed-facts-secondary {
  margin-top: 5px;
}

.sample-note {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.speed-error {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 9px 10px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 34%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
}

.speed-error > span {
  width: 20px;
  height: 20px;
  flex: 0 0 20px;
  display: grid;
  place-items: center;
  border: 1px solid currentColor;
  border-radius: 50%;
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.speed-error > div {
  min-width: 0;
  flex: 1;
}

.speed-error strong {
  font-size: var(--kt-fs-sm);
}

.speed-error p {
  overflow: hidden;
  color: inherit;
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-error button {
  padding: 4px 8px;
  color: currentColor;
  background: transparent;
  border: 1px solid currentColor;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.speed-explainer {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
}

.explain-list {
  display: flex;
  flex-direction: column;
  gap: 9px;
}

.explain-item {
  display: flex;
  gap: 10px;
  padding: 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.explain-index {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.explain-item > div {
  min-width: 0;
}

.explain-item strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.explain-item p {
  margin-top: 3px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.speed-result-meta {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}

.speed-result-meta > div {
  display: grid;
  grid-template-columns: 74px minmax(0, 1fr);
  gap: 8px;
  align-items: start;
}

.speed-result-meta span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.speed-result-meta code,
.speed-result-meta strong {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-result-meta code {
  padding: 0;
  background: transparent;
}

.speed-boundary {
  display: flex;
  gap: 8px;
  margin-top: auto;
  padding: 10px;
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 28%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
}

.speed-boundary svg {
  width: 17px;
  height: 17px;
  flex: 0 0 17px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.45;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.speed-boundary p {
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes speed-pulse {
  from { opacity: 0.42; transform: scale(0.8); }
  to { opacity: 1; transform: scale(1.1); }
}

@media (max-width: 1040px) {
  .speed-page {
    grid-template-columns: minmax(0, 1fr);
  }

  .speed-panel,
  .speed-explainer {
    min-height: auto;
  }
}

@media (max-width: 760px) {
  .speed-mode-switch,
  .provider-group,
  .speed-duration-row,
  .speed-thread-row {
    grid-template-columns: minmax(0, 1fr);
  }

  .speed-duration-row,
  .speed-thread-row {
    justify-items: stretch;
  }

  .speed-duration-row > small,
  .speed-thread-row > small {
    white-space: normal;
  }

  .speed-duration-group button,
  .speed-thread-group button {
    flex: 1;
  }

  .speed-chips {
    justify-content: flex-start;
  }

  .speed-stage {
    grid-template-columns: minmax(0, 1fr);
    justify-items: center;
  }

  .speed-live {
    width: 100%;
  }

  .speed-facts {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-height: 680px) {
  .speed-panel,
  .speed-explainer {
    padding: var(--kt-space-4);
  }

  .speed-stage {
    min-height: 260px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .speed-stage.running .status-dot,
  .speed-dial,
  .speed-track > span {
    animation: none;
    transition: none;
  }
}
</style>
