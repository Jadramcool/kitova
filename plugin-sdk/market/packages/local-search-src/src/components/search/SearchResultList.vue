<script setup lang="ts">
import { extensionBadge, shortPath } from "../../lib/format";
import { highlightParts } from "../../lib/search";
import type { SearchItem } from "../../types";

const props = defineProps<{
  items: SearchItem[];
  selectedId: string | null;
  loading: boolean;
  query: string;
}>();

const emit = defineEmits<{
  select: [item: SearchItem];
  open: [item: SearchItem];
  reveal: [item: SearchItem];
}>();
</script>

<template>
  <div class="result-list" role="listbox" aria-label="搜索结果">
    <div v-if="loading && !items.length" class="skeleton-list" aria-hidden="true">
      <div v-for="index in 10" :key="index" class="skeleton-row">
        <span class="skeleton-icon" />
        <span class="skeleton-lines">
          <span class="skeleton-name" />
          <span class="skeleton-path" />
        </span>
      </div>
    </div>

    <button
      v-for="item in props.items"
      v-else
      :key="item.id"
      class="result-row"
      :class="{ selected: item.id === selectedId, unavailable: !item.available }"
      type="button"
      role="option"
      :aria-selected="item.id === selectedId"
      :title="item.path"
      @click="emit('select', item)"
      @dblclick="emit('open', item)"
      @contextmenu.prevent="emit('reveal', item)"
    >
      <span class="file-icon" :class="{ folder: item.kind === 'folder' }" aria-hidden="true">
        <span class="file-extension">{{ extensionBadge(item.extension, item.kind) }}</span>
      </span>
      <span class="result-copy">
        <span class="result-name">
          <template v-for="(part, index) in highlightParts(item.name, query)" :key="index">
            <mark v-if="part.match">{{ part.text }}</mark>
            <template v-else>{{ part.text }}</template>
          </template>
        </span>
        <span class="result-path">{{ shortPath(item.parentPath, 88) }}</span>
      </span>
      <span v-if="!item.available" class="unavailable-tag">已失效</span>
    </button>
  </div>
</template>

<style scoped>
.result-list {
  min-height: 0;
  height: 100%;
  overflow-y: auto;
  padding: var(--kt-space-2) 0;
  background: var(--kt-surface);
}

.result-row {
  position: relative;
  width: 100%;
  min-height: 58px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 12px 7px 14px;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  text-align: left;
  font: inherit;
  cursor: pointer;
}

.result-row:hover {
  background: var(--kt-surface-hover);
}

.result-row.selected {
  background: color-mix(in srgb, var(--kt-accent-soft) 58%, var(--kt-surface-2));
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--kt-accent) 15%, transparent);
}

.result-row.selected::before {
  content: "";
  position: absolute;
  left: 3px;
  top: 8px;
  bottom: 8px;
  width: 2px;
  background: var(--kt-accent);
  border-radius: var(--kt-radius-full);
}

.result-row:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.file-icon {
  position: relative;
  flex: 0 0 24px;
  height: 29px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border-strong);
  border-radius: 3px 6px 3px 3px;
}

.file-icon::before {
  content: "";
  position: absolute;
  right: -1px;
  top: -1px;
  width: 7px;
  height: 7px;
  background: var(--kt-surface-2);
  border-left: 1px solid var(--kt-border-strong);
  border-bottom: 1px solid var(--kt-border-strong);
  border-radius: 0 5px 0 2px;
}

.file-icon.folder {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-color: color-mix(in srgb, var(--kt-warning) 32%, var(--kt-border));
}

.file-icon.folder::before {
  display: none;
}

.file-extension {
  max-width: 20px;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: 0.5rem;
  font-weight: 700;
  line-height: 1;
  text-overflow: clip;
}

.result-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.result-name,
.result-path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.result-name {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-weight: 500;
}

.result-name mark {
  color: var(--kt-accent);
  background: transparent;
  font-weight: 600;
}

.result-path {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.unavailable-tag {
  flex: 0 0 auto;
  padding: 1px 6px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
}

.skeleton-list {
  padding-top: 2px;
}

.skeleton-row {
  min-height: 58px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 14px;
}

.skeleton-icon,
.skeleton-name,
.skeleton-path {
  display: block;
  background: var(--kt-surface-hover);
  animation: skeleton-pulse 1.2s ease-in-out infinite;
}

.skeleton-icon {
  width: 24px;
  height: 29px;
  border-radius: 3px;
}

.skeleton-lines {
  width: min(520px, calc(100% - 40px));
}

.skeleton-name {
  width: 38%;
  height: 12px;
  border-radius: var(--kt-radius-sm);
}

.skeleton-path {
  width: 74%;
  height: 9px;
  margin-top: 7px;
  border-radius: var(--kt-radius-sm);
}

@keyframes skeleton-pulse {
  0%,
  100% {
    opacity: 0.45;
  }
  50% {
    opacity: 1;
  }
}
</style>