<script setup lang="ts">
import { computed } from "vue";
import type { ClipEntry } from "../../types/clipboard";
import {
  CLIP_KIND_LABEL,
  absoluteTime,
  formatBytes,
  textStats,
  usesMonospace,
} from "../../lib/clipboard";

/**
 * 剪贴板预览面板（辅助区）。
 *
 * 正文不在列表里：父组件按选中项 id 走 `clipboard_history_text` 拉全文，
 * 再把结果传进来。本组件只根据 `loading / error / text` 三态渲染，
 * **不保留上一条残留**（父组件切换选中时就会清空 text）。
 */

const props = defineProps<{
  /** 当前选中的记录；null = 未选中，显示引导空态 */
  entry: ClipEntry | null;
  /** 已拉到的全文（列表只带 preview） */
  text: string;
  /** 全文加载中 */
  loading: boolean;
  /** 全文加载失败原因（宿主原文） */
  error: string;
  /** 窄窗详情模式：显示返回列表入口 */
  compact?: boolean;
}>();

const emit = defineEmits<{
  copy: [id: number];
  "copy-stripped": [id: number];
  "toggle-pin": [id: number];
  remove: [id: number];
  retry: [];
  back: [];
}>();

const mono = computed(() => (props.entry ? usesMonospace(props.entry.kind) : false));
const stats = computed(() => textStats(props.text));
const copiedAt = computed(() => (props.entry ? absoluteTime(props.entry.copiedAt) : ""));
</script>

<template>
  <aside class="preview" aria-label="记录预览">
    <!-- 未选中：给下一步，不渲染上一条的残影 -->
    <div v-if="!entry" class="empty guide preview-empty">
      <div class="empty-ico" aria-hidden="true">&#xe8a5;</div>
      <div class="empty-title">选中一条记录</div>
      <div>这里会显示全文与元数据；Enter 直接复制</div>
    </div>

    <template v-else>
      <header class="prev-head">
        <div class="prev-headline">
          <button
            v-if="compact"
            class="prev-back"
            type="button"
            title="返回历史列表"
            aria-label="返回历史列表"
            @click="emit('back')"
          >
            <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m9.8 3.8-4.2 4.2 4.2 4.2" /></svg>
          </button>
          <span class="prev-kicker">记录详情</span>
        </div>
        <div class="prev-tags">
          <span class="tag">{{ CLIP_KIND_LABEL[entry.kind] }}</span>
          <span v-if="entry.pinned" class="tag pin-tag">
            <span class="pin-ico" aria-hidden="true">&#xe840;</span>已固定
          </span>
        </div>
        <div class="prev-actions">
          <button
            class="btn sm copy-primary"
            type="button"
            title="复制这条记录（Enter）"
            @click="emit('copy', entry.id)"
          >
            <span class="act-ico" aria-hidden="true">&#xe8c8;</span>复制
          </button>
          <button
            class="btn sm ghost strip-action"
            type="button"
            title="删除所有空格与换行后复制（Ctrl+Enter）"
            @click="emit('copy-stripped', entry.id)"
          >
            去空格
          </button>
          <button
            class="btn sm ghost icon-action"
            type="button"
            :title="entry.pinned ? '取消固定（Ctrl+P）' : '固定到「已固定」组（Ctrl+P）'"
            :aria-label="entry.pinned ? '取消固定' : '固定到已固定组'"
            @click="emit('toggle-pin', entry.id)"
          >
            <span class="act-ico" aria-hidden="true">{{ entry.pinned ? "\ue840" : "\ue718" }}</span>
          </button>
          <button
            class="btn sm ghost danger-ghost icon-action"
            type="button"
            title="删除这条记录（Delete）"
            aria-label="删除这条记录"
            @click="emit('remove', entry.id)"
          >
            <span class="act-ico" aria-hidden="true">&#xe74d;</span>
          </button>
        </div>
      </header>

      <div class="prev-body">
        <div v-if="loading" class="skeleton" role="status" aria-label="正在读取全文">
          <div v-for="i in 4" :key="i" class="skeleton-row" :class="{ short: i > 2 }" />
        </div>

        <div v-else-if="error" class="prev-error" role="alert">
          <div class="prev-error-text">{{ error }}</div>
          <button class="btn sm" type="button" @click="emit('retry')">重试</button>
        </div>

        <template v-else>
          <!-- 保留原始换行；长串折行，不出现横向滚动。code / JSON 用等宽 -->
          <pre class="prev-text" :class="{ mono }">{{ text || "（空内容）" }}</pre>
          <div v-if="entry.truncated" class="trunc-note">
            <span class="trunc-ico" aria-hidden="true">&#xe7ba;</span>
            <span>内容超过 100 KB，仅保留前一段</span>
          </div>
        </template>

        <dl class="meta">
          <div class="meta-row source-row">
            <dt>来源</dt>
            <dd :title="entry.source ?? undefined">{{ entry.source ?? "未知" }}</dd>
          </div>
          <div class="meta-row">
            <dt>字数</dt>
            <dd>{{ loading || error ? "—" : stats.chars }}</dd>
          </div>
          <div class="meta-row">
            <dt>行数</dt>
            <dd>{{ loading || error ? "—" : stats.lines }}</dd>
          </div>
          <div class="meta-row">
            <dt>大小</dt>
            <dd>{{ formatBytes(entry.textBytes) }}</dd>
          </div>
          <div class="meta-row time-row">
            <dt>复制时间</dt>
            <dd :title="copiedAt">{{ copiedAt }}</dd>
          </div>
          <div class="meta-row">
            <dt>次数</dt>
            <dd>{{ entry.hits }}</dd>
          </div>
        </dl>
      </div>
    </template>
  </aside>
</template>

<style scoped>
.preview {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  min-width: 0;
  background: var(--kt-surface-2);
}

/* 未选中：在辅助区里垂直居中，避免一块虚线框孤零零贴在顶部 */
.preview-empty {
  margin: auto var(--kt-space-3);
  padding: var(--kt-space-5) var(--kt-space-3);
}

.prev-head {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
  padding: var(--kt-space-3) var(--kt-space-3) 10px;
  background: var(--kt-surface);
  border-bottom: 1px solid var(--kt-border);
}
.prev-headline {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-height: 24px;
}
.prev-kicker {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}
.prev-back {
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  margin-left: -6px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}
.prev-back:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.prev-back svg {
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.prev-tags {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-1);
}
.pin-tag {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.pin-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-xs);
  line-height: 1;
}
.prev-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-1);
}
.copy-primary {
  background: var(--kt-text);
  border-color: var(--kt-text);
  color: var(--kt-text-inverse);
}
.copy-primary:hover:not(:disabled) {
  background: var(--kt-text-dim);
  border-color: var(--kt-text-dim);
}
.icon-action {
  width: 30px;
  padding-right: 0;
  padding-left: 0;
}
.act-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-xs);
  line-height: 1;
}
/* 删除是破坏性操作：文字走 danger，hover 才铺 danger-soft，不做成常驻红块 */
.btn.ghost.danger-ghost {
  color: var(--kt-danger);
}
.btn.ghost.danger-ghost:hover:not(:disabled) {
  background: var(--kt-danger-soft);
  border-color: var(--kt-danger);
}

.prev-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  padding: var(--kt-space-3);
}

/* 骨架行按正文密度压矮：68px 的列表骨架放进预览区会像四块砖 */
.skeleton-row {
  height: 14px;
  border-radius: var(--kt-radius-xs);
}
.skeleton-row.short {
  width: 62%;
}
.skeleton-row:last-child {
  margin-bottom: 0;
}

.prev-error {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--kt-space-2);
  padding: var(--kt-space-3);
  font-size: var(--kt-fs-sm);
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.prev-error-text {
  word-break: break-word;
}

/* 正文是「舞台」：中性底 + 细边框，内容自身颜色不叠主题效果 */
.prev-text {
  margin: 0;
  padding: var(--kt-space-3);
  font-family: var(--kt-font);
  font-size: var(--kt-fs-md);
  line-height: 1.55;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  white-space: pre-wrap;
  word-break: break-word;
  overflow-wrap: anywhere;
  user-select: text;
}
.prev-text.mono {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
}

/* 截断提示：warning-soft 底 + 明确文案，不把旧内容当完整内容展示 */
.trunc-note {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2) var(--kt-space-3);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-radius: var(--kt-radius-sm);
}
.trunc-ico {
  flex-shrink: 0;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
  line-height: 1.5;
}

.meta {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 12px;
  margin: 0;
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}
.meta-row {
  min-width: 0;
  font-size: var(--kt-fs-xs);
}
.meta-row dt {
  color: var(--kt-text-muted);
  margin-bottom: 2px;
}
.meta-row dd {
  margin: 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--kt-text-dim);
  font-variant-numeric: tabular-nums;
}
.source-row,
.time-row {
  grid-column: 1 / -1;
}

/* 焦点可见：base.css 没给 .btn 统一的 :focus-visible，这里补上（同 accent 描边） */
.btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.prev-back:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
</style>
