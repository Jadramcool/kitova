<script setup lang="ts">
import { computed } from "vue";
import { formatBytes, formatDate, isSensitiveExtension } from "../../lib/format";
import type { FilePreview, SearchItem } from "../../types";

const props = defineProps<{
  item: SearchItem | null;
  preview: FilePreview | null;
  loading: boolean;
  error: string;
}>();

const emit = defineEmits<{
  open: [item: SearchItem];
  reveal: [item: SearchItem];
  copy: [item: SearchItem];
}>();

const previewLabel = computed(() => {
  if (!props.item) return "文件详情";
  if (props.preview?.kind === "text") return `文本预览 · ${formatBytes(props.preview.size)}`;
  if (props.preview?.kind === "image") return `图片预览 · ${formatBytes(props.preview.size)}`;
  return props.item.kind === "folder" ? "文件夹详情" : "文件详情";
});
</script>

<template>
  <aside class="preview-pane" aria-label="文件预览">
    <header class="preview-header">
      <span class="preview-title">{{ previewLabel }}</span>
      <span v-if="item" class="preview-meta">{{ preview?.mime ?? item.extension ?? "文件" }}</span>
    </header>

    <div v-if="!item" class="preview-empty">
      <span class="empty-mark" aria-hidden="true">&#xe7c3;</span>
      <strong>选择文件查看预览</strong>
      <p>文本和常见图片可以在这里直接预览，其他格式显示文件详情。</p>
    </div>

    <div v-else-if="loading" class="preview-loading" aria-label="正在加载预览">
      <span class="loading-line wide" />
      <span class="loading-line" />
      <span class="loading-line short" />
      <span class="loading-line wide" />
      <span class="loading-line" />
    </div>

    <div v-else-if="error" class="preview-message error" role="alert">
      <span class="message-mark">!</span>
      <strong>预览加载失败</strong>
      <p>{{ error }}</p>
    </div>

    <pre v-else-if="preview?.kind === 'text'" class="text-preview">{{ preview.text }}</pre>
    <div v-else-if="preview?.kind === 'image'" class="image-preview">
      <img :src="preview.dataUrl ?? ''" :alt="item.name" />
    </div>

    <div v-else class="preview-message">
      <span class="message-mark unsupported" aria-hidden="true">&#xe7c3;</span>
      <strong>{{ item.name }}</strong>
      <p>{{ preview?.message ?? "当前格式暂不提供内嵌预览。" }}</p>
      <dl class="detail-list">
        <div><dt>路径</dt><dd>{{ item.parentPath }}</dd></div>
        <div><dt>大小</dt><dd>{{ item.kind === "folder" ? "—" : formatBytes(item.size) }}</dd></div>
        <div><dt>修改时间</dt><dd>{{ formatDate(item.modifiedAt) }}</dd></div>
      </dl>
    </div>

    <footer v-if="item" class="preview-actions">
      <button
        class="primary"
        type="button"
        @click="emit('open', item)"
      >
        {{ isSensitiveExtension(item.extension) ? "确认打开" : "打开" }}
      </button>
      <button type="button" @click="emit('reveal', item)">定位</button>
      <button type="button" @click="emit('copy', item)">复制路径</button>
    </footer>
  </aside>
</template>

<style scoped>
.preview-pane {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
  border-left: 1px solid var(--kt-border);
}

.preview-header {
  flex: 0 0 38px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
  padding: 0 12px;
  color: var(--kt-text-muted);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.preview-title {
  color: var(--kt-text);
  font-weight: 600;
}

.preview-meta {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-empty,
.preview-message {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: var(--kt-space-6);
  color: var(--kt-text-muted);
  text-align: center;
}

.preview-empty strong,
.preview-message strong {
  max-width: 100%;
  margin-top: var(--kt-space-3);
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  overflow-wrap: anywhere;
}

.preview-empty p,
.preview-message p {
  max-width: 380px;
  margin: var(--kt-space-2) 0 0;
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
}

.empty-mark,
.message-mark {
  display: grid;
  place-items: center;
  font-family: var(--kt-font-icon);
}

.empty-mark {
  color: var(--kt-text-dim);
  font-size: 34px;
}

.message-mark {
  width: 36px;
  height: 36px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-radius: var(--kt-radius-md);
  font-size: 18px;
}

.message-mark.unsupported {
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
}

.text-preview {
  min-height: 0;
  flex: 1;
  margin: 0;
  padding: 14px 16px;
  overflow: auto;
  color: var(--kt-text);
  background: var(--kt-surface);
  font-family: var(--kt-font-mono);
  font-size: 12px;
  line-height: 1.6;
  tab-size: 2;
  white-space: pre-wrap;
  word-break: break-word;
}

.image-preview {
  min-height: 0;
  flex: 1;
  display: grid;
  place-items: center;
  padding: var(--kt-space-4);
  overflow: auto;
  background:
    linear-gradient(45deg, var(--kt-surface-2) 25%, transparent 25%) 0 0 / 16px 16px,
    linear-gradient(-45deg, var(--kt-surface-2) 25%, transparent 25%) 0 8px / 16px 16px,
    linear-gradient(45deg, transparent 75%, var(--kt-surface-2) 75%) 8px -8px / 16px 16px,
    linear-gradient(-45deg, transparent 75%, var(--kt-surface-2) 75%) -8px 0 / 16px 16px,
    var(--kt-surface);
}

.image-preview img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
  border: 1px solid var(--kt-border);
  background: var(--kt-surface);
}

.detail-list {
  width: min(100%, 460px);
  margin: var(--kt-space-5) 0 0;
  text-align: left;
}

.detail-list > div {
  display: grid;
  grid-template-columns: 76px minmax(0, 1fr);
  gap: var(--kt-space-2);
  padding: 7px 0;
  border-top: 1px solid var(--kt-border);
}

.detail-list dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.detail-list dd {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xs);
  overflow-wrap: anywhere;
}

.preview-actions {
  flex: 0 0 42px;
  display: grid;
  grid-template-columns: 1fr 88px 96px;
  border-top: 1px solid var(--kt-border);
}

.preview-actions button {
  color: var(--kt-text);
  background: transparent;
  border: 0;
  border-left: 1px solid var(--kt-border);
  font: inherit;
  font-size: var(--kt-fs-xs);
  cursor: pointer;
}

.preview-actions button:first-child {
  border-left: 0;
}

.preview-actions button:hover {
  background: var(--kt-surface-hover);
}

.preview-actions .primary {
  color: var(--kt-accent);
  font-weight: 600;
}

.preview-loading {
  min-height: 0;
  flex: 1;
  padding: 18px 16px;
}

.loading-line {
  display: block;
  width: 62%;
  height: 10px;
  margin-top: 10px;
  background: var(--kt-surface-hover);
  border-radius: var(--kt-radius-sm);
  animation: preview-pulse 1.2s ease-in-out infinite;
}

.loading-line.wide {
  width: 88%;
}

.loading-line.short {
  width: 34%;
}

@keyframes preview-pulse {
  0%,
  100% {
    opacity: 0.45;
  }
  50% {
    opacity: 1;
  }
}
</style>