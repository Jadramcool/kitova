<script setup lang="ts">
import { formatBytes } from "../lib/format";
import type { FileEntry } from "../types";

defineProps<{
  files: FileEntry[];
  selectedPaths: Set<string>;
  selectedCount: number;
  selectedTotalSize: number;
  allSelected: boolean;
  busy: boolean;
}>();

const emit = defineEmits<{
  toggle: [path: string];
  selectAll: [value: boolean];
  reveal: [path: string];
  remove: [];
  clear: [];
}>();
</script>

<template>
  <aside class="file-queue" aria-label="文件队列">
    <header class="queue-head">
      <div>
        <strong>文件队列</strong>
        <span>{{ files.length }} 个</span>
      </div>
      <button
        v-if="files.length"
        type="button"
        title="清空队列"
        :disabled="busy"
        @click="emit('clear')"
      >
        清空
      </button>
    </header>

    <div v-if="!files.length" class="queue-empty">
      <span class="empty-mark" aria-hidden="true">FILE</span>
      <strong>还没有文件</strong>
      <p>选择文件或文件夹后，在这里预览与筛选</p>
    </div>

    <div v-else class="file-list">
      <article
        v-for="file in files"
        :key="file.path"
        class="file-row"
        :class="{ active: selectedPaths.has(file.path) }"
      >
        <input
          type="checkbox"
          :checked="selectedPaths.has(file.path)"
          :aria-label="`选择 ${file.name}`"
          :disabled="busy"
          @change="emit('toggle', file.path)"
        />
        <span class="type-badge" :title="file.extension || 'file'">
          {{ (file.extension || "FILE").slice(0, 4).toUpperCase() }}
        </span>
        <div class="file-copy">
          <strong :title="file.name">{{ file.name }}</strong>
          <span :title="file.path">{{ file.path }}</span>
          <small>{{ formatBytes(file.size) }} · {{ new Date(file.modifiedMs).toLocaleDateString() }}</small>
        </div>
        <button
          type="button"
          class="row-action"
          title="在资源管理器中定位"
          :aria-label="`定位 ${file.name}`"
          @click="emit('reveal', file.path)"
        >
          ↗
        </button>
      </article>
    </div>

    <footer v-if="files.length" class="queue-foot">
      <label>
        <input
          type="checkbox"
          :checked="allSelected"
          :indeterminate.prop="selectedCount > 0 && !allSelected"
          :disabled="busy"
          @change="emit('selectAll', ($event.target as HTMLInputElement).checked)"
        />
        已选 {{ selectedCount }} / {{ files.length }}
      </label>
      <span>{{ formatBytes(selectedTotalSize) }}</span>
      <button type="button" :disabled="busy || !selectedCount" @click="emit('remove')">移除</button>
    </footer>
  </aside>
</template>

<style scoped>
.file-queue {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-side-bg);
  border: 1px solid var(--kt-side-border);
  border-radius: var(--kt-radius-lg);
}

.queue-head {
  min-height: 44px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 9px 0 13px;
  border-bottom: 1px solid var(--kt-border);
}

.queue-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 6px;
}

.queue-head strong {
  font-size: var(--kt-fs-sm);
}

.queue-head span,
.queue-foot {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.queue-head button,
.queue-foot button {
  padding: 3px 5px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.queue-head button:hover,
.queue-foot button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.queue-head button:disabled,
.queue-foot button:disabled {
  cursor: default;
  opacity: 0.45;
  background: transparent;
}

.queue-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 18px;
  text-align: center;
}

.empty-mark {
  width: 58px;
  height: 44px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed color-mix(in srgb, var(--kt-accent) 55%, var(--kt-border));
  border-radius: 10px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  letter-spacing: 0.08em;
}

.queue-empty strong {
  font-size: var(--kt-fs-sm);
}

.queue-empty p {
  max-width: 180px;
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.file-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 6px;
}

.file-row {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
}

.file-row:hover {
  background: var(--kt-surface-hover);
}

.file-row.active {
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.file-row > input {
  flex: 0 0 auto;
  margin: 0;
  accent-color: var(--kt-accent);
}

.type-badge {
  width: 36px;
  height: 34px;
  display: grid;
  flex: 0 0 36px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 7px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
  letter-spacing: -0.02em;
}

.file-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.file-copy strong,
.file-copy span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.file-copy strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.file-copy span,
.file-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}

.row-action {
  width: 21px;
  height: 21px;
  display: grid;
  flex: 0 0 21px;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 4px;
  cursor: pointer;
  opacity: 0;
}

.file-row:hover .row-action,
.row-action:focus-visible {
  opacity: 1;
}

.row-action:hover {
  color: var(--kt-accent);
  background: var(--kt-surface);
}

.queue-foot {
  min-height: 32px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 8px 0 11px;
  border-top: 1px solid var(--kt-border);
}

.queue-foot label {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 5px;
  cursor: pointer;
}

.queue-foot input {
  accent-color: var(--kt-accent);
}

.queue-foot button:disabled {
  cursor: default;
  opacity: 0.4;
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
</style>
