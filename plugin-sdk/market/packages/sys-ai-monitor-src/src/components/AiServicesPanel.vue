<script setup lang="ts">
import { computed } from "vue";
import {
  clampPercent,
  formatCurrency,
  formatPercent,
  formatResetAt,
  formatTime,
} from "../lib/format";
import type { AiSnapshot, ProviderSnapshotBase, UsageMeter } from "../types";
import AiProviderCard from "./AiProviderCard.vue";

const props = defineProps<{
  snapshot: AiSnapshot | null;
  loading: boolean;
}>();

const emit = defineEmits<{
  refresh: [];
  configure: [];
}>();

type StateTone = "ok" | "warn" | "err" | "muted";

function stateLabel(provider: ProviderSnapshotBase | undefined): string {
  if (!provider) return "读取中";
  if (provider.state === "connected") return "已连接";
  if (provider.state === "disabled") return "已停用";
  if (provider.state === "unconfigured") return "待配置";
  return "请求失败";
}

function stateTone(provider: ProviderSnapshotBase | undefined): StateTone {
  if (!provider) return "muted";
  if (provider.state === "connected") return "ok";
  if (provider.state === "disabled") return "muted";
  if (provider.state === "unconfigured") return "warn";
  return "err";
}

const deepseekTone = computed<StateTone>(() => {
  const provider = props.snapshot?.deepseek;
  if (
    provider?.state === "connected" &&
    provider.minimumBalance !== null &&
    provider.totalBalance !== null &&
    provider.totalBalance < provider.minimumBalance
  ) {
    return "warn";
  }
  return stateTone(provider);
});

const deepseekStateLabel = computed(() => {
  const provider = props.snapshot?.deepseek;
  if (
    provider?.state === "connected" &&
    provider.minimumBalance !== null &&
    provider.totalBalance !== null &&
    provider.totalBalance < provider.minimumBalance
  ) {
    return "余额偏低";
  }
  return stateLabel(provider);
});

const opencodePlanName = computed(() => {
  const plan = props.snapshot?.opencode.plan;
  if (plan === "go-plus") return "OpenCode Go Plus";
  if (plan === "go-teams") return "OpenCode Go Teams";
  return "OpenCode Go";
});

const antigravityMeters = computed(() => props.snapshot?.antigravity.meters.slice(0, 4) ?? []);
const deepseekBarWidth = computed(() => formatPercent(props.snapshot?.deepseek.balanceRatio ?? null));
const deepseekUpdated = computed(() => formatTime(props.snapshot?.deepseek.updatedAtMs));

function meterWidth(meter: UsageMeter): string {
  return String(clampPercent(meter.usedPercent)) + "%";
}

function meterLabel(meter: UsageMeter): string {
  return formatPercent(meter.usedPercent) + " 已用";
}

function refresh() {
  emit("refresh");
}

function configure() {
  emit("configure");
}
</script>

<template>
  <section class="ai-section" aria-labelledby="ai-title">
    <header class="section-head">
      <div>
        <p class="eyebrow">MULTI-AI SERVICES</p>
        <h2 id="ai-title">AI 订阅监控</h2>
      </div>
      <div class="section-actions">
        <span v-if="snapshot?.refreshedAtMs" class="updated-at">
          {{ formatTime(snapshot.refreshedAtMs) }} 更新
        </span>
        <button class="text-button" type="button" :disabled="loading" @click="refresh">
          {{ loading ? "刷新中…" : "刷新额度" }}
        </button>
      </div>
    </header>

    <div class="provider-grid">
      <AiProviderCard
        title="DeepSeek API"
        subtitle="余额与预算安全线"
        mark="DS"
        tone="deepseek"
        :state-label="deepseekStateLabel"
        :state-tone="deepseekTone"
        :busy="loading"
      >
        <template v-if="snapshot?.deepseek.state === 'connected'">
          <div class="primary-metric">
            <strong>
              {{ formatCurrency(snapshot.deepseek.totalBalance, snapshot.deepseek.currency) }}
            </strong>
            <span>账户余额</span>
          </div>
          <div class="detail-grid">
            <span>赠送余额</span>
            <strong>
              {{ formatCurrency(snapshot.deepseek.grantedBalance, snapshot.deepseek.currency) }}
            </strong>
            <span>充值余额</span>
            <strong>
              {{ formatCurrency(snapshot.deepseek.toppedUpBalance, snapshot.deepseek.currency) }}
            </strong>
          </div>
          <div v-if="snapshot.deepseek.monthlyBudget" class="meter-block">
            <div class="meter-copy">
              <span>余额 / 月预算</span>
              <strong>{{ deepseekBarWidth }}</strong>
            </div>
            <div class="meter-track" aria-label="DeepSeek 余额覆盖月预算比例">
              <span class="meter-fill deepseek-fill" :style="{ width: deepseekBarWidth }" />
            </div>
            <p>
              当前余额可覆盖
              {{ formatCurrency(snapshot.deepseek.monthlyBudget, snapshot.deepseek.currency) }}
              月预算；该比例不是官方用量。
            </p>
          </div>
          <p v-else class="empty-copy">配置月度预算后可显示余额覆盖比例。</p>
        </template>
        <div v-else class="provider-empty">
          <strong>{{ snapshot?.deepseek.message || "正在读取 DeepSeek 余额" }}</strong>
          <span>在“AI 服务”页填入 API Key 后即可自动查询官方余额接口。</span>
        </div>

        <template #footer>
          <div class="provider-foot-row">
            <span>{{ snapshot ? deepseekUpdated : "尚未刷新" }}</span>
            <button type="button" @click="configure">配置服务</button>
          </div>
        </template>
      </AiProviderCard>

      <AiProviderCard
        :title="opencodePlanName"
        subtitle="5 小时、每周与每月额度"
        mark="OC"
        tone="opencode"
        :state-label="stateLabel(snapshot?.opencode)"
        :state-tone="stateTone(snapshot?.opencode)"
        :busy="loading"
      >
        <template v-if="snapshot?.opencode.state === 'connected' && snapshot.opencode.meters.length">
          <div class="plan-head">
            <strong>US$ {{ snapshot.opencode.planPriceUsd }}</strong>
            <span>订阅 / 月</span>
          </div>
          <div class="meter-list">
            <div v-for="meter in snapshot.opencode.meters" :key="meter.key" class="meter-row">
              <div class="meter-copy">
                <span>{{ meter.label }}</span>
                <strong>{{ meterLabel(meter) }}</strong>
              </div>
              <div class="meter-track" :aria-label="meter.label + ' 配额使用率'">
                <span class="meter-fill opencode-fill" :style="{ width: meterWidth(meter) }" />
              </div>
              <span class="reset-label">{{ formatResetAt(meter.resetsAt) }}</span>
            </div>
          </div>
        </template>
        <div v-else class="provider-empty">
          <strong>{{ snapshot?.opencode.message || "正在读取 OpenCode 配额" }}</strong>
          <span>支持官方 OpenCode Console API Key；读取的是 Go 套餐实时限额。</span>
        </div>

        <template #footer>
          <div class="provider-foot-row">
            <span v-if="snapshot?.opencode.meters.length">
              {{ snapshot.opencode.meters.length }} 个限额窗口
            </span>
            <span v-else>OpenCode Console</span>
            <button type="button" @click="configure">配置服务</button>
          </div>
        </template>
      </AiProviderCard>

      <AiProviderCard
        title="Gemini Anti-gravity"
        subtitle="通过 agy CLI 读取模型配额"
        mark="AG"
        tone="antigravity"
        :state-label="stateLabel(snapshot?.antigravity)"
        :state-tone="stateTone(snapshot?.antigravity)"
        :busy="loading"
      >
        <template v-if="snapshot?.antigravity.state === 'connected' && antigravityMeters.length">
          <div class="antigravity-list">
            <div v-for="meter in antigravityMeters" :key="meter.key" class="antigravity-row">
              <div class="meter-copy">
                <span>{{ meter.label }}</span>
                <strong>{{ formatPercent(meter.remainingPercent) }} 剩余</strong>
              </div>
              <div class="meter-track" :aria-label="meter.label + ' 配额剩余'">
                <span
                  class="meter-fill antigravity-fill"
                  :style="{ width: formatPercent(meter.remainingPercent) }"
                />
              </div>
              <span class="reset-label">{{ formatResetAt(meter.resetsAt) }}</span>
            </div>
          </div>
        </template>
        <div v-else class="provider-empty">
          <strong>{{ snapshot?.antigravity.message || "正在检测 Antigravity CLI" }}</strong>
          <span>
            安装 Antigravity CLI 并登录后，插件会执行只读命令
            <code>agy usage --json</code>。
          </span>
        </div>

        <template #footer>
          <div class="provider-foot-row">
            <span class="command-hint">{{ snapshot?.antigravity.command || "agy 自动检测" }}</span>
            <button type="button" @click="configure">配置服务</button>
          </div>
        </template>
      </AiProviderCard>
    </div>
  </section>
</template>

<style scoped>
.ai-section {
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

.section-actions {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
}

.updated-at,
.reset-label,
.command-hint {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.text-button,
.provider-foot-row button {
  padding: 0;
  color: var(--kt-accent);
  background: transparent;
  border: 0;
  font: inherit;
  font-size: var(--kt-fs-sm);
  cursor: pointer;
}

.text-button:disabled {
  color: var(--kt-text-muted);
  cursor: wait;
}

.provider-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-3);
}

.primary-metric,
.plan-head {
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
}

.primary-metric strong {
  color: var(--kt-text);
  font-size: 1.75rem;
  font-variant-numeric: tabular-nums;
  letter-spacing: -0.06em;
}

.primary-metric span,
.plan-head span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.detail-grid {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 5px var(--kt-space-3);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.detail-grid strong {
  color: var(--kt-text);
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.meter-block,
.meter-row,
.antigravity-row {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.meter-block p {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.meter-copy {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.meter-copy strong {
  color: var(--kt-text);
  font-variant-numeric: tabular-nums;
}

.meter-track {
  position: relative;
  overflow: hidden;
  block-size: 7px;
  background: color-mix(in srgb, var(--kt-border) 75%, transparent);
  border-radius: var(--kt-radius-full);
}

.meter-fill {
  display: block;
  block-size: 100%;
  border-radius: inherit;
  transition: width var(--kt-dur) var(--kt-ease);
}

.deepseek-fill {
  background: linear-gradient(90deg, #267bd8, #2eb6d2);
}

.opencode-fill {
  background: linear-gradient(90deg, #855cf0, #cf7bed);
}

.antigravity-fill {
  background: linear-gradient(90deg, #7468ed, #4bb7d5);
}

.plan-head strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-2xl);
  letter-spacing: -0.05em;
}

.meter-list,
.antigravity-list {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}

.provider-empty {
  min-block-size: 116px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 5px;
  padding: var(--kt-space-3);
  background: var(--kt-surface-subtle);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.provider-empty strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.provider-empty span,
.empty-copy {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.provider-empty code {
  padding: 1px 4px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
}

.provider-foot-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.command-hint {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 1180px) {
  .provider-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 680px) {
  .section-head {
    align-items: flex-start;
    flex-direction: column;
  }
}

@media (prefers-reduced-motion: reduce) {
  .meter-fill {
    transition: none;
  }
}
</style>
