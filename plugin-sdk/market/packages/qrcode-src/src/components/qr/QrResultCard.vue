<script setup lang="ts">
import { computed, ref } from "vue";
import type { QrDecodeResult, QrPayloadType } from "../../types/qrcode";
import type { ParsedPayload } from "../../lib/qr/parse";
import { PARSED_KIND_LABEL } from "../../lib/qr/parse";
import type { RiskAssessment } from "../../lib/qr/risk";

/**
 * 识别结果卡片：结构化视图 + 风险条 + 动作。
 *
 * 安全边界（docs/modules/qrcode.md）：
 * - 只有 `http` / `https` 且 `risk.canOpen` 才允许点「打开链接」；
 * - 点击后**先在本卡片内确认**并展示**完整 URL**（不截断域名）；
 * - 危险链接（可执行文件 / javascript: 等）按钮直接禁用，并说明原因。
 *
 * 原始字符串永远保留在「原始内容」折叠区里 —— 结构化只是附加视图。
 */

const props = defineProps<{
  result: QrDecodeResult;
  parsed: ParsedPayload;
  risk: RiskAssessment;
  /** 当前结果在本图里的序号（0 基） */
  index: number;
  total: number;
}>();

const emit = defineEmits<{
  copy: [text: string];
  open: [url: string];
  reuse: [type: QrPayloadType, fields: Record<string, string | boolean>];
}>();

/** 默认全部打码，用户点「显示」才展开 */
const revealed = ref<Record<string, boolean>>({});
const confirming = ref(false);

const kindLabel = computed(() => PARSED_KIND_LABEL[props.parsed.kind]);
const sensitive = computed(() => props.parsed.kind === "wifi" || props.parsed.kind === "vcard");

const riskTag = computed(() => {
  if (props.risk.level === "danger") return { label: "风险", cls: "err" };
  if (props.risk.level === "warn") return { label: "注意", cls: "warn" };
  if (props.risk.level === "info") return { label: "提示", cls: "" };
  return null;
});

/** 是不是一个「链接」结果（非 URL 不显示打开按钮，复制即可） */
const isUrl = computed(() => props.parsed.kind === "url");

/** 打开按钮能否点击：可打开 + 没有 danger 项 */
const canOpen = computed(() => isUrl.value && props.risk.canOpen);

/** 不允许打开时的原因（按钮 title） */
const openHint = computed(() => {
  if (!isUrl.value) return "这不是 http/https 链接";
  if (!props.risk.canOpen) {
    const danger = props.risk.items.find((item) => item.level === "danger");
    return danger?.message ?? "该链接存在风险，已禁用打开";
  }
  return "确认后交给系统默认浏览器打开";
});

function toggleSecret(key: string) {
  revealed.value = { ...revealed.value, [key]: !revealed.value[key] };
}

function requestOpen() {
  if (!canOpen.value) return;
  confirming.value = true;
}

function confirmOpen() {
  confirming.value = false;
  if (props.risk.openUrl) emit("open", props.risk.openUrl);
}

function reuse() {
  if (!props.parsed.reuse) return;
  emit("reuse", props.parsed.reuse.type, props.parsed.reuse.fields);
}
</script>

<template>
  <article class="result" :class="{ risky: risk.level === 'danger' }">
    <header class="result-head">
      <span class="kind">{{ kindLabel }}</span>
      <span v-if="total > 1" class="count">{{ index + 1 }} / {{ total }}</span>
      <span v-if="sensitive" class="tag warn">含敏感信息</span>
      <span v-if="riskTag" class="tag" :class="riskTag.cls">{{ riskTag.label }}</span>
      <span class="spacer" />
      <span v-if="result.version" class="meta"
        >V{{ result.version }}<template v-if="result.ecc"> · {{ result.ecc }}</template></span
      >
    </header>

    <!-- 风险条：不只靠颜色，带文字标签 -->
    <ul v-if="risk.items.length" class="risks">
      <li v-for="item in risk.items" :key="item.code" class="risk" :class="item.level">
        <span class="risk-tag" :class="item.level">
          {{ item.level === "danger" ? "禁止" : item.level === "warn" ? "警告" : "提示" }}
        </span>
        {{ item.message }}
      </li>
    </ul>

    <!-- 结构化字段 -->
    <dl class="fields">
      <div v-for="field in parsed.fields" :key="field.key" class="field">
        <dt class="field-label">{{ field.label }}</dt>
        <dd class="field-value">
          <span v-if="field.secret && !revealed[field.key]" class="masked">••••••</span>
          <span v-else class="value-text">{{ field.value || "（空）" }}</span>
          <button
            v-if="field.secret"
            class="link-btn"
            type="button"
            @click="toggleSecret(field.key)"
          >
            {{ revealed[field.key] ? "隐藏" : "显示" }}
          </button>
        </dd>
      </div>
    </dl>

    <p v-for="(note, i) in parsed.notes" :key="`note-${i}`" class="note">{{ note }}</p>

    <!-- 打开确认：展示完整 URL，确认后才交给系统浏览器 -->
    <div v-if="confirming" class="confirm">
      <p class="confirm-title">确认要打开这个链接吗？</p>
      <code class="confirm-url">{{ risk.openUrl }}</code>
      <p class="confirm-note">
        本工具不会自动打开链接，也不会在后台请求它；打开后由系统默认浏览器处理。
      </p>
      <div class="confirm-actions">
        <button class="btn sm" type="button" @click="confirmOpen">确认打开</button>
        <button class="btn sm ghost" type="button" @click="confirming = false">取消</button>
      </div>
    </div>

    <div class="actions">
      <button class="btn sm subtle-primary" type="button" @click="emit('copy', result.text)">
        复制
      </button>
      <button
        v-if="isUrl"
        class="btn sm ghost"
        type="button"
        :disabled="!canOpen"
        :title="openHint"
        @click="requestOpen"
      >
        打开链接
      </button>
      <button
        v-if="parsed.reuse"
        class="btn sm ghost"
        type="button"
        title="带着这些字段回到生成页，改完再导出"
        @click="reuse"
      >
        改一改再生成
      </button>
    </div>

    <details class="raw">
      <summary>原始内容</summary>
      <pre>{{ parsed.raw }}</pre>
    </details>
  </article>
</template>

<style scoped>
.result {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
  padding: var(--kt-space-3);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  min-width: 0;
}
.result.risky {
  border-color: var(--kt-danger);
}

.result-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-width: 0;
}
.kind {
  font-size: var(--kt-fs-md);
  font-weight: 600;
  color: var(--kt-text);
}
.count,
.meta {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}
.spacer {
  flex: 1;
}

/* ---------- 风险 ---------- */
.risks {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
}
.risk {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  padding: var(--kt-space-1) var(--kt-space-2);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  border-radius: var(--kt-radius-sm);
  border: 1px solid var(--kt-border);
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
}
.risk.warn {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
}
.risk.danger {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.risk-tag {
  flex-shrink: 0;
  padding: 0 5px;
  font-size: 10px;
  line-height: 1.6;
  border: 1px solid currentColor;
  border-radius: var(--kt-radius-xs);
}
.risk-tag.info {
  color: var(--kt-text-muted);
}

/* ---------- 字段 ---------- */
.fields {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
  margin: 0;
}
.field {
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-3);
  min-width: 0;
}
.field-label {
  flex-shrink: 0;
  width: 64px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.field-value {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
  margin: 0;
  font-size: var(--kt-fs-sm);
  color: var(--kt-text);
}
.value-text {
  min-width: 0;
  overflow-wrap: anywhere;
}
.masked {
  letter-spacing: 0.1em;
  color: var(--kt-text-muted);
}
.link-btn {
  flex-shrink: 0;
  padding: 0;
  font-size: var(--kt-fs-xs);
  color: var(--kt-accent);
  background: transparent;
  border: 0;
  cursor: pointer;
  text-decoration: underline;
}
.link-btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.note {
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  color: var(--kt-text-muted);
}

/* ---------- 打开确认 ---------- */
.confirm {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2) var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-md);
}
.confirm-title {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}
.confirm-url {
  display: block;
  padding: var(--kt-space-2);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  word-break: break-all;
  max-height: 96px;
  overflow: auto;
}
.confirm-note {
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  color: var(--kt-text-muted);
}
.confirm-actions {
  display: flex;
  gap: var(--kt-space-2);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--kt-space-2);
  padding-top: var(--kt-space-1);
  border-top: 1px solid var(--kt-border);
}

/* ---------- 原始内容 ---------- */
.raw {
  font-size: var(--kt-fs-xs);
}
.raw summary {
  color: var(--kt-text-dim);
  cursor: pointer;
  user-select: none;
}
.raw summary:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.raw pre {
  margin: var(--kt-space-2) 0 0;
  padding: var(--kt-space-2);
  max-height: 160px;
  overflow: auto;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-all;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
</style>
