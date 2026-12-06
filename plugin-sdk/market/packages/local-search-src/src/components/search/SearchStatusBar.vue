<script setup lang="ts">
defineProps<{
  sortLabel: string;
  previewEnabled: boolean;
  total: number;
  shown: number;
  elapsedMs: number;
  loading: boolean;
  truncated: boolean;
}>();

const emit = defineEmits<{
  cycleSort: [];
  togglePreview: [];
}>();
</script>

<template>
  <footer class="status-bar">
    <button class="sort-button" type="button" title="切换排序" @click="emit('cycleSort')">
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M3 4h8M3 8h6M3 12h4M12 5v6m0 0-2-2m2 2 2-2" />
      </svg>
      <span>{{ sortLabel }}</span>
    </button>

    <span class="status-spacer" />

    <label class="preview-toggle">
      <span>开启文件预览</span>
      <input :checked="previewEnabled" type="checkbox" @change="emit('togglePreview')" />
      <span class="switch" aria-hidden="true" />
    </label>

    <span class="result-count">
      <template v-if="loading">正在搜索…</template>
      <template v-else-if="total">
        共 {{ total.toLocaleString("zh-CN") }} 条结果
        <span v-if="truncated" class="shown-count">· 当前显示 {{ shown }}</span>
        <span v-if="elapsedMs" class="shown-count">· {{ elapsedMs }} ms</span>
      </template>
      <template v-else>未搜索</template>
    </span>
  </footer>
</template>

<style scoped>
.status-bar {
  flex: 0 0 34px;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 0 12px;
  color: var(--kt-text-muted);
  background: var(--kt-chrome-bg);
  border-top: 1px solid var(--kt-chrome-border);
  font-size: var(--kt-fs-xs);
  user-select: none;
}

.sort-button {
  height: 26px;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 0 5px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  font: inherit;
  cursor: pointer;
}

.sort-button:hover {
  color: var(--kt-text);
  background: var(--kt-chrome-hover);
}

.sort-button svg {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-linejoin: round;
  stroke-width: 1.2;
}

.sort-button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.status-spacer {
  flex: 1;
}

.preview-toggle {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
}

.preview-toggle input {
  position: absolute;
  opacity: 0;
  pointer-events: none;
}

.switch {
  position: relative;
  width: 30px;
  height: 16px;
  background: var(--kt-border-strong);
  border-radius: var(--kt-radius-full);
  transition: background var(--kt-dur-fast) var(--kt-ease);
}

.switch::after {
  content: "";
  position: absolute;
  left: 2px;
  top: 2px;
  width: 12px;
  height: 12px;
  background: var(--kt-surface);
  border-radius: var(--kt-radius-full);
  transition: transform var(--kt-dur-fast) var(--kt-ease);
}

.preview-toggle input:checked + .switch {
  background: var(--kt-accent);
}

.preview-toggle input:checked + .switch::after {
  transform: translateX(14px);
}

.preview-toggle input:focus-visible + .switch {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.result-count {
  flex: 0 0 auto;
  color: var(--kt-text-dim);
  font-variant-numeric: tabular-nums;
}

.shown-count {
  color: var(--kt-text-dim);
}
</style>
