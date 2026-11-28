<script setup lang="ts">
import type { LauncherItem } from "../../types/launcher";
import ToolIcon from "../ToolIcon.vue";

defineProps<{
  item: LauncherItem;
  selected: boolean;
  running: boolean;
}>();

const emit = defineEmits<{
  activate: [item: LauncherItem];
}>();
</script>

<template>
  <button
    class="pinned-item"
    :class="{ selected, unavailable: !item.runnable }"
    type="button"
    role="option"
    :aria-selected="selected"
    :title="item.notice ?? item.name"
    @click="emit('activate', item)"
  >
    <span class="pinned-icon">
      <img v-if="item.iconUrl" :src="item.iconUrl" alt="" draggable="false" />
      <span v-else-if="item.kind === 'feature'" class="pinned-glyph" aria-hidden="true">
        <ToolIcon
          :plugin-id="item.feature.source.pluginId"
          :feature-id="item.feature.source.featureId"
          :name="item.name"
          :glyph="item.icon"
        />
      </span>
      <span v-else class="pinned-glyph" aria-hidden="true">{{ item.icon }}</span>
      <span v-if="running" class="pinned-running" aria-label="正在启动">…</span>
    </span>
    <span class="pinned-name">{{ item.name }}</span>
  </button>
</template>

<style scoped>
.pinned-item {
  min-width: 0;
  min-height: 64px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 4px;
  color: var(--kt-text);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}

.pinned-item:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.pinned-item.selected {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.pinned-item.unavailable {
  opacity: 0.58;
}

.pinned-icon {
  flex: 0 0 auto;
  width: 32px;
  height: 32px;
  position: relative;
  display: grid;
  place-items: center;
}

.pinned-icon img {
  max-width: 32px;
  max-height: 32px;
  object-fit: contain;
  filter: drop-shadow(0 1px 2px rgba(16, 20, 23, 0.16));
}

.pinned-glyph {
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}
.pinned-glyph:has(> .tool-pictogram[data-icon-key]) {
  font-size: 28px;
  background: transparent;
  border-color: transparent;
}

.pinned-name {
  width: 100%;
  min-width: 0;
  overflow: hidden;
  font-size: var(--kt-fs-xs);
  font-weight: 500;
  line-height: 1.15;
  text-align: center;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pinned-item.selected .pinned-name {
  font-weight: 600;
}

.pinned-running {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: var(--kt-accent-fg);
  background: rgba(16, 20, 23, 0.48);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xl);
  font-weight: 700;
}
</style>
