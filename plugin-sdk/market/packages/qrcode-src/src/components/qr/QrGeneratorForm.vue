<script setup lang="ts">
import { computed } from "vue";
import type { QrPayloadType } from "../../types/qrcode";
import {
  PAYLOAD_FIELDS,
  PAYLOAD_LABEL,
  PAYLOAD_TYPES,
  hasHttpScheme,
  withHttps,
  type QrFieldSpec,
  type QrIssue,
} from "../../lib/qr/payload";

/**
 * 生成页左栏：内容类型 + 字段表单 + 校验 + 原始载荷。
 *
 * 只做绑定与展示：载荷拼装 / 校验都在 `lib/qr/payload.ts`（纯函数、有单测），
 * 编码在 `QrPreview`，本组件不碰宿主命令。
 */

const props = defineProps<{
  type: QrPayloadType;
  fields: Record<string, string | boolean>;
  /** 当前类型的载荷（含校验结果，父组件算好传进来） */
  payload: string;
  issues: QrIssue[];
}>();

const emit = defineEmits<{
  "update:type": [type: QrPayloadType];
  "update:fields": [fields: Record<string, string | boolean>];
  "copy-payload": [];
}>();

const fieldSpecs = computed<QrFieldSpec[]>(() => PAYLOAD_FIELDS[props.type]);

const typeHint = computed(
  () => PAYLOAD_TYPES.find((item) => item.value === props.type)?.hint ?? "",
);

/** 字段值读取（boolean 走 flag，其余按空串兜底） */
function textOf(key: string): string {
  const value = props.fields[key];
  return typeof value === "string" ? value : "";
}

function flagOf(key: string): boolean {
  return props.fields[key] === true;
}

function setField(key: string, value: string | boolean) {
  emit("update:fields", { ...props.fields, [key]: value });
}

function onText(key: string, event: Event) {
  setField(key, (event.target as HTMLInputElement | HTMLTextAreaElement).value);
}

function onFlag(key: string, event: Event) {
  setField(key, (event.target as HTMLInputElement).checked);
}

/** 字段级校验问题（整段内容级问题由 `globalIssues` 渲染在底部） */
function issuesOf(key: string): QrIssue[] {
  return props.issues.filter((issue) => issue.field === key);
}

/** 没有落到具体字段的问题（例如「先填点内容」这种整段提示） */
const globalIssues = computed(() => {
  const keys = new Set(fieldSpecs.value.map((spec) => spec.key));
  return props.issues.filter((issue) => !issue.field || !keys.has(issue.field));
});

/** 网址缺 scheme 时给一个一键补全按钮（设计文档的「补全 https://」） */
const canFixUrl = computed(
  () => props.type === "url" && !!textOf("url").trim() && !hasHttpScheme(textOf("url")),
);

function fixUrl() {
  setField("url", withHttps(textOf("url")));
}

/* ---------------- 焦点管理（父组件用快捷键 / 错误动作调用） ---------------- */

const inputs: Record<string, HTMLElement | null> = {};

function setInput(key: string, el: unknown) {
  inputs[key] = (el as HTMLElement | null) ?? null;
}

/** 聚焦指定字段；不传则聚焦第一个报错字段 */
function focusField(key?: string) {
  const target = key ?? props.issues.find((issue) => issue.field)?.field;
  if (!target) return;
  const el = inputs[target];
  if (!el) return;
  el.focus();
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) el.select();
}

defineExpose({ focusField });
</script>

<template>
  <div class="form">
    <div class="types" role="tablist" aria-label="内容类型">
      <button
        v-for="item in PAYLOAD_TYPES"
        :key="item.value"
        class="type-btn"
        :class="{ active: item.value === type }"
        type="button"
        role="tab"
        :aria-selected="item.value === type"
        :title="item.hint"
        @click="emit('update:type', item.value)"
      >
        {{ item.label }}
      </button>
    </div>

    <p class="type-hint">{{ typeHint }}</p>

    <div class="fields">
      <div v-for="spec in fieldSpecs" :key="spec.key" class="field" :data-field="spec.key">
        <label class="label" :for="`qrf-${spec.key}`">
          <span>{{ spec.label }}</span>
          <span v-if="spec.hint" class="hint">{{ spec.hint }}</span>
        </label>

        <textarea
          v-if="spec.kind === 'textarea'"
          :id="`qrf-${spec.key}`"
          :ref="(el) => setInput(spec.key, el)"
          class="input ta"
          :rows="spec.rows ?? 3"
          :placeholder="spec.placeholder"
          :value="textOf(spec.key)"
          spellcheck="false"
          @input="onText(spec.key, $event)"
        />

        <select
          v-else-if="spec.kind === 'select'"
          :id="`qrf-${spec.key}`"
          :ref="(el) => setInput(spec.key, el)"
          class="input"
          :value="textOf(spec.key)"
          @change="onText(spec.key, $event)"
        >
          <option v-for="opt in spec.options" :key="opt.value" :value="opt.value">
            {{ opt.label }}
          </option>
        </select>

        <label v-else-if="spec.kind === 'switch'" class="switch">
          <input
            :id="`qrf-${spec.key}`"
            :ref="(el) => setInput(spec.key, el)"
            type="checkbox"
            :checked="flagOf(spec.key)"
            @change="onFlag(spec.key, $event)"
          />
          <span>{{ flagOf(spec.key) ? "是" : "否" }}</span>
        </label>

        <input
          v-else
          :id="`qrf-${spec.key}`"
          :ref="(el) => setInput(spec.key, el)"
          class="input"
          type="text"
          :inputmode="spec.kind === 'number' ? 'decimal' : 'text'"
          :placeholder="spec.placeholder"
          :value="textOf(spec.key)"
          :autocomplete="spec.kind === 'password' ? 'new-password' : 'off'"
          spellcheck="false"
          @input="onText(spec.key, $event)"
        />

        <p v-for="(issue, i) in issuesOf(spec.key)" :key="i" class="msg" :class="issue.level">
          {{ issue.message }}
        </p>

        <button
          v-if="spec.key === 'url' && canFixUrl"
          class="btn sm ghost inline-fix"
          type="button"
          @click="fixUrl"
        >
          补全 https://
        </button>
      </div>
    </div>

    <!-- 没有落到字段的问题（内容级）：直接摆出来，避免「按钮禁用了但不说为什么」 -->
    <div v-if="globalIssues.length" class="global-issues">
      <p v-for="(issue, i) in globalIssues" :key="i" class="msg" :class="issue.level">
        {{ issue.message }}
      </p>
    </div>

    <details class="payload">
      <summary>
        原始载荷
        <span class="payload-hint">写进二维码的最终字符串</span>
      </summary>
      <pre class="payload-text">{{ payload || "（还没有内容）" }}</pre>
      <button class="btn sm ghost" type="button" :disabled="!payload" @click="emit('copy-payload')">
        复制载荷
      </button>
    </details>

    <p class="foot-note">当前类型：{{ PAYLOAD_LABEL[type] }} · 全部本地处理，不上传任何内容</p>
  </div>
</template>

<style scoped>
.form {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  min-width: 0;
}

/* ---------- 类型 tab（文字，不造图标） ---------- */
.types {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--kt-space-1);
  padding: 3px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.type-btn {
  padding: 5px 0;
  font-size: var(--kt-fs-sm);
  line-height: 1.4;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    color var(--kt-dur-fast) var(--kt-ease);
}
.type-btn:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.type-btn.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  font-weight: 600;
}
.type-btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.type-hint {
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  color: var(--kt-text-muted);
}

/* ---------- 字段 ---------- */
.fields {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}
.field {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
  min-width: 0;
}
.label {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--kt-space-2);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  color: var(--kt-text);
}
.hint {
  font-weight: 400;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  text-align: right;
}
.input {
  width: 100%;
}
.ta {
  height: auto;
  min-height: 64px;
  padding: var(--kt-space-2) var(--kt-space-3);
  line-height: 1.5;
  resize: vertical;
  font-family: inherit;
}
.input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 0;
}

.switch {
  display: inline-flex;
  align-items: center;
  gap: var(--kt-space-2);
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
  cursor: pointer;
  user-select: none;
}
.switch input {
  width: 15px;
  height: 15px;
  accent-color: var(--kt-accent);
}

.msg {
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}
.msg.error {
  color: var(--kt-danger);
}
.msg.warning {
  color: var(--kt-warning);
}

.inline-fix {
  align-self: flex-start;
  margin-top: 2px;
}

.global-issues {
  padding: var(--kt-space-2) var(--kt-space-3);
  background: var(--kt-danger-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

/* ---------- 原始载荷 ---------- */
.payload {
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  padding: var(--kt-space-2) var(--kt-space-3);
  background: var(--kt-surface-2);
}
.payload summary {
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  cursor: pointer;
  user-select: none;
}
.payload summary:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.payload-hint {
  font-weight: 400;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.payload-text {
  margin: var(--kt-space-2) 0;
  padding: var(--kt-space-2);
  max-height: 160px;
  overflow: auto;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  white-space: pre-wrap;
  word-break: break-all;
}

.foot-note {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
</style>
