<script setup lang="ts">
import { computed } from "vue";
import type { QrHistoryEntry, QrHistoryKind } from "../../types/qrcode";
import { PAYLOAD_LABEL, isPayloadType, isSensitivePayload } from "../../lib/qr/payload";

/**
 * 历史列表（生成 / 识别各一段）。
 *
 * 只负责展示与动作派发：读写历史、确认清空、复用回填都在 `QrView`，
 * 这样「生成/识别两段」可以共用一份组件，也不会出现两个组件各自调命令。
 */

const props = defineProps<{
  entries: QrHistoryEntry[];
  kind: QrHistoryKind;
  loading: boolean;
}>();

const emit = defineEmits<{
  reuse: [entry: QrHistoryEntry];
  copy: [entry: QrHistoryEntry];
  remove: [entry: QrHistoryEntry];
  create: [];
}>();

const title = computed(() => (props.kind === "generated" ? "生成记录" : "识别记录"));
const emptyTitle = computed(() =>
  props.kind === "generated" ? "还没有生成记录" : "还没有识别记录",
);
const emptyText = computed(() =>
  props.kind === "generated"
    ? "生成并导出一次二维码后，记录会出现在这里"
    : "识别一张图片后，结果会出现在这里",
);
const emptyAction = computed(() => (props.kind === "generated" ? "去生成一个" : "去识别一张"));

function typeLabel(entry: QrHistoryEntry): string {
  return isPayloadType(entry.payloadType) ? PAYLOAD_LABEL[entry.payloadType] : "文本";
}

function sensitive(entry: QrHistoryEntry): boolean {
  return isSensitivePayload(entry.payloadType);
}

/** 单行预览：换行压平，超长交给 CSS 省略 */
function preview(entry: QrHistoryEntry): string {
  return entry.text.replace(/\s+/g, " ").trim() || "（空）";
}

/** 绝对时间（YYYY-MM-DD HH:mm）：历史是用来回找的，相对时间反而不便 */
function formatTime(ts: number): string {
  if (!Number.isFinite(ts)) return "";
  const date = new Date(ts);
  if (Number.isNaN(date.getTime())) return "";
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
</script>

<template>
  <section class="history-section">
    <header class="section-head">
      <h2 class="section-title">
        {{ title }}<span class="count">{{ entries.length }}</span>
      </h2>
    </header>

    <div v-if="loading" class="skeleton">
      <div v-for="i in 3" :key="i" class="skeleton-row" />
    </div>

    <div v-else-if="entries.length" class="list">
      <article v-for="entry in entries" :key="entry.id" class="row">
        <div class="row-main">
          <div class="row-title">
            <span class="tag">{{ typeLabel(entry) }}</span>
            <span class="preview" :title="entry.text">{{ preview(entry) }}</span>
            <span v-if="sensitive(entry)" class="tag warn">含敏感信息</span>
          </div>
          <div class="row-meta">
            <span>{{ formatTime(entry.createdAt) }}</span>
            <template v-if="entry.kind === 'decoded' && entry.source">
              <span class="dot-sep">·</span>
              <span class="source" :title="entry.source">{{ entry.source }}</span>
            </template>
          </div>
        </div>
        <div class="row-actions">
          <button
            class="btn sm subtle-primary"
            type="button"
            title="带着这条记录回到对应页面继续处理"
            @click="emit('reuse', entry)"
          >
            复用
          </button>
          <button class="btn sm ghost" type="button" @click="emit('copy', entry)">复制</button>
          <button class="btn sm ghost" type="button" @click="emit('remove', entry)">删除</button>
        </div>
      </article>
    </div>

    <!-- 空态：给下一步动作，不只说「没有」 -->
    <div v-else class="empty guide">
      <div class="empty-title">{{ emptyTitle }}</div>
      <div>{{ emptyText }}</div>
      <div class="empty-actions">
        <button class="btn sm" type="button" @click="emit('create')">{{ emptyAction }}</button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.history-section {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
  min-width: 0;
}
.section-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-width: 0;
}
.section-head .section-title {
  margin: 0;
}
.spacer {
  flex: 1;
}
.confirm-text {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}

.list {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
}
.row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-3);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  min-width: 0;
}
.row:hover {
  border-color: var(--kt-border-strong);
  box-shadow: var(--kt-shadow-card);
}
.row-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.row-title {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-width: 0;
}
.preview {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-md);
  color: var(--kt-text);
}
.row-meta {
  display: flex;
  align-items: center;
  gap: var(--kt-space-1);
  min-width: 0;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}
.dot-sep {
  opacity: 0.6;
}
.source {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row-actions {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-1);
}
</style>
