<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef } from "vue";
import { api } from "../../api";
import {
  formatBytes,
  formatClock,
  formatDuration,
  formatLatency,
  formatMbps,
} from "../../lib/systemInfo";
import type { NetworkSpeedProvider, NetworkSpeedTestResult } from "../../types/systemInfo";

const providers: ReadonlyArray<{
  id: NetworkSpeedProvider;
  label: string;
  host: string;
}> = [
  { id: "baidu", label: "百度", host: "www.baidu.com" },
  { id: "github", label: "GitHub", host: "github.com" },
  { id: "youtube", label: "YouTube", host: "www.youtube.com" },
  { id: "custom", label: "临时网址", host: "自定义目标" },
];

const selectedProvider = shallowRef<NetworkSpeedProvider>("baidu");
const customUrl = shallowRef("");
const testing = shallowRef(false);
const error = shallowRef("");
const results = shallowRef<Partial<Record<NetworkSpeedProvider, NetworkSpeedTestResult>>>({});

const provider = computed(
  () => providers.find((item) => item.id === selectedProvider.value) ?? providers[0],
);
const result = computed(() => results.value[selectedProvider.value] ?? null);
const customError = computed(() => {
  if (selectedProvider.value !== "custom") return "";
  const value = customUrl.value.trim();
  if (!value) return "请输入要测速的网址";
  try {
    const parsed = new URL(value);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return "只支持 http:// 或 https:// 网址";
    }
    return "";
  } catch {
    return "网址格式不正确";
  }
});
const canStart = computed(
  () => !testing.value && (selectedProvider.value !== "custom" || customError.value === ""),
);
const speedScale = computed(() => {
  const speed = result.value?.downloadMbps ?? 0;
  if (speed <= 100) return 100;
  if (speed <= 250) return 250;
  if (speed <= 500) return 500;
  if (speed <= 1_000) return 1_000;
  return Math.ceil(speed / 1_000) * 1_000;
});
const speedPercent = computed(() => {
  const speed = result.value?.downloadMbps ?? 0;
  return Math.min(100, Math.max(0, (speed / speedScale.value) * 100));
});
const finalUrlLabel = computed(() => {
  if (!result.value) return "";
  try {
    return new URL(result.value.finalUrl).host;
  } catch {
    return result.value.finalUrl;
  }
});
const sampleNote = computed(() => {
  const current = result.value;
  if (!current) return "";
  if (current.stopReason === "timeLimit") return "已达到 8 秒测速上限";
  if (current.stopReason === "sizeLimit") return "已达到 16 MiB 下载上限";
  if (current.downloadedBytes < 256 * 1024) return "响应样本较小，结果波动可能较大";
  return "目标站点单连接下载测试";
});

function selectProvider(providerId: NetworkSpeedProvider) {
  if (testing.value) return;
  selectedProvider.value = providerId;
  error.value = "";
}

let disposed = false;

onBeforeUnmount(() => {
  disposed = true;
});

async function startTest() {
  if (!canStart.value) return;
  testing.value = true;
  error.value = "";
  const providerId = selectedProvider.value;
  try {
    const next = await api.networkSpeedTest(
      providerId,
      providerId === "custom" ? customUrl.value.trim() : null,
    );
    if (disposed) return;
    results.value = { ...results.value, [providerId]: next };
  } catch (reason) {
    if (!disposed) error.value = errorMessage(reason);
  } finally {
    if (!disposed) testing.value = false;
  }
}

function errorMessage(reason: unknown): string {
  const text = reason instanceof Error ? reason.message : String(reason);
  return text.replace(/^Error:\s*/i, "").trim() || "测速失败，请稍后重试";
}
</script>

<template>
  <div class="speed-embed" aria-labelledby="speed-heading">
    <header class="speed-head">
      <span class="speed-head-ico" aria-hidden="true">
        <svg viewBox="0 0 20 20">
          <path d="M2.8 13.2a8 8 0 0 1 14.4 0" />
          <path d="M10 11.9 13.2 7.8" />
          <circle cx="10" cy="12.2" r="1.4" />
        </svg>
      </span>
      <div>
        <h4 id="speed-heading">网络测速</h4>
        <p>单连接 · ≤8 秒</p>
      </div>
      <span class="speed-mode">
        <span aria-hidden="true" />
        有界
      </span>
    </header>

    <div class="speed-controls">
      <div class="provider-group" role="group" aria-label="测速目标">
        <button
          v-for="item in providers"
          :key="item.id"
          type="button"
          class="provider-tab"
          :class="{ active: selectedProvider === item.id }"
          :aria-pressed="selectedProvider === item.id"
          :disabled="testing"
          @click="selectProvider(item.id)"
        >
          <strong>{{ item.label }}</strong>
          <span>{{ item.host }}</span>
        </button>
      </div>

      <div class="speed-action">
        <p>
          目标
          <strong>{{ provider.host }}</strong>
        </p>
        <button
          class="btn primary speed-start"
          type="button"
          :disabled="!canStart"
          @click="startTest"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 2.2v3.1M8 10.7v3.1M2.2 8h3.1M10.7 8h3.1" />
            <circle cx="8" cy="8" r="2.4" />
          </svg>
          {{ testing ? "测速中…" : "开始测速" }}
        </button>
      </div>
    </div>

    <div v-if="selectedProvider === 'custom'" class="custom-target">
      <label for="custom-speed-url">临时网址</label>
      <div class="custom-field" :class="{ invalid: customError && customUrl }">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r="5.8" />
          <path
            d="M2.5 8h11M8 2.2c1.7 1.8 2.5 3.7 2.5 5.8S9.7 12 8 13.8C6.3 12 5.5 10.1 5.5 8S6.3 4 8 2.2Z"
          />
        </svg>
        <input
          id="custom-speed-url"
          v-model.trim="customUrl"
          type="url"
          inputmode="url"
          spellcheck="false"
          :disabled="testing"
          placeholder="https://example.com/large-file.bin"
          :aria-invalid="Boolean(customError && customUrl)"
          aria-describedby="custom-speed-help"
          @input="error = ''"
          @keydown.enter.prevent="startTest"
        />
      </div>
      <p id="custom-speed-help" class="custom-help" :class="{ error: customError && customUrl }">
        {{ customError && customUrl ? customError : "仅发起本次 GET 请求，不会保存网址" }}
      </p>
    </div>

    <div
      v-if="testing || result"
      class="speed-stage"
      :class="{ testing }"
      :aria-busy="testing"
      aria-live="polite"
    >
      <div v-if="testing" class="speed-progress">
        <span class="speed-spinner" aria-hidden="true" />
        <div>
          <strong>正在连接 {{ provider.label }}</strong>
          <p>读取首字节后测速，最长等待约 8 秒。</p>
        </div>
        <span class="speed-wave" aria-hidden="true"><i /><i /><i /><i /><i /></span>
      </div>

      <div v-else-if="result" class="speed-result">
        <div
          class="speed-gauge"
          role="progressbar"
          :aria-label="`${provider.label} 下载速度`"
          :aria-valuenow="result.downloadMbps"
          :aria-valuemin="0"
          :aria-valuemax="speedScale"
          :aria-valuetext="formatMbps(result.downloadMbps)"
        >
          <svg viewBox="0 0 112 112" aria-hidden="true">
            <circle class="speed-gauge-track" cx="56" cy="56" r="46" />
            <circle
              class="speed-gauge-progress"
              cx="56"
              cy="56"
              r="46"
              pathLength="100"
              :style="{ strokeDashoffset: 100 - speedPercent }"
            />
          </svg>
          <span class="speed-gauge-copy">
            <strong>{{ formatMbps(result.downloadMbps).replace(" Mbps", "") }}</strong>
            <small>Mbps 下载</small>
          </span>
        </div>

        <div class="speed-result-detail">
          <header>
            <div>
              <strong>{{ finalUrlLabel }}</strong>
              <p>{{ formatClock(result.finishedAtMs) }}</p>
            </div>
          </header>
          <dl class="speed-facts">
            <div>
              <dt>首字节延迟</dt>
              <dd>{{ formatLatency(result.ttfbMs) }}</dd>
            </div>
            <div>
              <dt>下载数据</dt>
              <dd>{{ formatBytes(result.downloadedBytes) }}</dd>
            </div>
            <div>
              <dt>传输耗时</dt>
              <dd>{{ formatDuration(result.elapsedMs) }}</dd>
            </div>
            <div>
              <dt>HTTP 状态</dt>
              <dd>{{ result.statusCode }}</dd>
            </div>
          </dl>
          <p class="speed-note">{{ sampleNote }}</p>
        </div>
      </div>
    </div>

    <div v-else class="speed-empty">
      <span class="speed-empty-ico" aria-hidden="true">
        <svg viewBox="0 0 32 32">
          <path d="M5 21.5a12.5 12.5 0 0 1 22 0" />
          <path d="M9 21.5a8 8 0 0 1 14 0M13 21.5a3.6 3.6 0 0 1 6 0" />
          <circle cx="16" cy="24.5" r="1.3" />
        </svg>
      </span>
      <div>
        <strong>选择目标后开始测速</strong>
        <p>结果反映目标站点与当前网络路径，不等同于宽带套餐速率。</p>
      </div>
    </div>

    <div v-if="error" class="speed-error" role="alert">
      <span aria-hidden="true">!</span>
      <div>
        <strong>{{ provider.label }} 测速失败</strong>
        <p>{{ error }}</p>
      </div>
      <button type="button" class="btn sm ghost" :disabled="testing" @click="startTest">
        重试
      </button>
    </div>
  </div>
</template>

<style scoped>
.speed-embed {
  min-width: 0;
  margin-top: var(--kt-space-3);
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}

.speed-head,
.speed-action,
.custom-field,
.speed-progress,
.speed-result,
.speed-result-detail > header,
.speed-error {
  display: flex;
  align-items: center;
}

.speed-head,
.speed-action,
.speed-result-detail > header,
.speed-error {
  justify-content: space-between;
}

.speed-head h4 {
  margin: 0;
  font-size: var(--kt-fs-sm);
  font-weight: 650;
}

.speed-head > div {
  min-width: 0;
  flex: 1;
}

.speed-head-ico {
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

.speed-head-ico svg {
  width: 17px;
  height: 17px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.speed-head {
  gap: var(--kt-space-2);
  padding-bottom: var(--kt-space-2);
  border-bottom: 1px solid var(--kt-border);
}

.speed-head p,
.speed-action p,
.speed-result-detail p,
.speed-note,
.speed-error p,
.speed-progress p,
.custom-help {
  margin: 2px 0 0;
  color: var(--kt-text-muted);
  font-size: 11px;
}

.speed-mode {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex: 0 0 auto;
  padding: 2px 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: 9px;
}

.speed-mode > span {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}

.speed-controls {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: end;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-3);
}

.provider-group {
  min-width: 0;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 6px;
}

.provider-tab {
  min-width: 0;
  padding: 6px 8px;
  color: var(--kt-text-dim);
  text-align: left;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: none;
  cursor: pointer;
}

.provider-tab strong,
.provider-tab span {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.provider-tab strong {
  font-size: var(--kt-fs-xs);
}

.provider-tab span {
  margin-top: 2px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: 9px;
}

.provider-tab:hover:not(:disabled) {
  background: var(--kt-surface-hover);
}

.provider-tab.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 48%, var(--kt-border));
}

.provider-tab:focus-visible,
.speed-start:focus-visible,
.custom-field:focus-within {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.provider-tab:disabled {
  cursor: not-allowed;
  opacity: 0.58;
}

.speed-action {
  min-width: 0;
  gap: var(--kt-space-3);
}

.speed-action p {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-action strong {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: 10px;
}

.speed-start {
  min-width: 92px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
}

.speed-start svg {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
}

.custom-target {
  margin-top: var(--kt-space-3);
}

.custom-target label {
  display: block;
  margin-bottom: 4px;
  color: var(--kt-text-muted);
  font-size: 11px;
}

.custom-field {
  gap: 7px;
  padding: 0 9px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.custom-field.invalid {
  border-color: var(--kt-danger);
}

.custom-field svg {
  width: 14px;
  height: 14px;
  flex: 0 0 14px;
  fill: none;
  stroke: var(--kt-text-muted);
  stroke-width: 1.25;
}

.custom-field input {
  width: 100%;
  height: 32px;
  min-width: 0;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: none;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.custom-field input::placeholder {
  color: var(--kt-text-muted);
}

.custom-help.error {
  color: var(--kt-danger);
}

.speed-stage {
  min-height: 108px;
  display: grid;
  place-items: center;
  margin-top: var(--kt-space-3);
  padding: 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.speed-progress {
  width: min(100%, 560px);
  gap: var(--kt-space-3);
}

.speed-progress > div {
  min-width: 0;
  flex: 1;
}

.speed-progress strong {
  font-size: var(--kt-fs-sm);
}

.speed-spinner {
  width: 30px;
  height: 30px;
  flex: 0 0 30px;
  border: 3px solid var(--kt-surface-hover);
  border-top-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

.speed-wave {
  height: 28px;
  display: flex;
  align-items: center;
  gap: 3px;
}

.speed-wave i {
  width: 3px;
  height: 8px;
  background: var(--kt-accent);
  border-radius: var(--kt-radius-full);
  animation: speed-wave 0.9s ease-in-out infinite alternate;
}

.speed-wave i:nth-child(2) {
  animation-delay: 0.1s;
}

.speed-wave i:nth-child(3) {
  animation-delay: 0.2s;
}

.speed-wave i:nth-child(4) {
  animation-delay: 0.3s;
}

.speed-wave i:nth-child(5) {
  animation-delay: 0.4s;
}

.speed-result {
  width: 100%;
  align-items: flex-start;
  gap: 10px;
}

.speed-result-detail {
  min-width: 0;
  flex: 1;
}

.speed-result-detail > header {
  gap: 6px;
}

.speed-result-detail > header > div {
  min-width: 0;
}

.speed-result-detail > header strong {
  display: block;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-result-detail > header p {
  font-size: 10px;
}

.speed-gauge {
  position: relative;
  width: 82px;
  height: 82px;
  flex: 0 0 82px;
  display: grid;
  place-items: center;
}

.speed-gauge svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  transform: rotate(-90deg);
}

.speed-gauge-track,
.speed-gauge-progress {
  fill: none;
  stroke-width: 9;
}

.speed-gauge-track {
  stroke: var(--kt-surface-hover);
}

.speed-gauge-progress {
  stroke: var(--kt-accent);
  stroke-dasharray: 100;
  stroke-linecap: round;
  transition: stroke-dashoffset var(--kt-dur-slow) var(--kt-ease);
}

.speed-gauge-copy {
  text-align: center;
}

.speed-gauge-copy strong,
.speed-gauge-copy small {
  display: block;
}

.speed-gauge-copy strong {
  font-family: var(--kt-font-mono);
  font-size: 0.95rem;
  font-variant-numeric: tabular-nums;
}

.speed-gauge-copy small {
  margin-top: 2px;
  color: var(--kt-text-muted);
  font-size: 8px;
}

.speed-facts {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 4px;
  margin: 8px 0 0;
}

.speed-facts > div {
  min-width: 0;
  padding: 5px 6px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.speed-facts dt {
  color: var(--kt-text-muted);
  font-size: 9px;
}

.speed-facts dd {
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.speed-note {
  margin-top: 7px;
}

.speed-empty {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-3);
  max-width: 560px;
}

.speed-empty-ico {
  width: 38px;
  height: 38px;
  flex: 0 0 38px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.speed-empty-ico svg {
  width: 22px;
  height: 22px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.speed-empty strong {
  font-size: var(--kt-fs-sm);
}

.speed-empty p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: 11px;
}

.speed-error {
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-2);
  padding: 8px 10px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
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
  font-size: 11px;
  font-weight: 700;
}

.speed-error > div {
  min-width: 0;
  flex: 1;
}

.speed-error strong {
  font-size: var(--kt-fs-xs);
}

.speed-error p {
  overflow: hidden;
  color: inherit;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.provider-tab:disabled,
.speed-start:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

@keyframes speed-wave {
  to {
    height: 24px;
  }
}

@media (max-width: 860px) {
  .speed-controls {
    grid-template-columns: minmax(0, 1fr);
  }

  .speed-action {
    justify-content: space-between;
  }

  .speed-facts {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 620px) {
  .provider-group {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .speed-result {
    align-items: flex-start;
  }

  .speed-gauge {
    width: 92px;
    height: 92px;
    flex-basis: 92px;
  }
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .speed-spinner,
  .speed-wave i,
  .speed-gauge-progress {
    animation: none;
    transition: none;
  }
}
</style>
