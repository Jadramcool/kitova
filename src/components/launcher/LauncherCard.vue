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
    class="launcher-card"
    :class="{ selected, unavailable: !item.runnable }"
    type="button"
    role="option"
    :aria-selected="selected"
    :title="item.name"
    @click="emit('activate', item)"
  >
    <span v-if="item.kind === 'feature'" class="card-kind">{{ item.badge }}</span>
    <span class="card-icon">
      <img v-if="item.iconUrl" :src="item.iconUrl" alt="" draggable="false" />
      <span v-else-if="item.kind === 'feature'" class="card-glyph" aria-hidden="true">
        <ToolIcon
          :plugin-id="item.feature.source.pluginId"
          :feature-id="item.feature.source.featureId"
          :name="item.name"
          :glyph="item.icon"
        />
      </span>
      <span v-else class="card-glyph" aria-hidden="true">{{ item.icon }}</span>
      <span v-if="item.pinned" class="card-pin" title="已固定" aria-label="已固定"> &#xe840; </span>
      <span v-if="running" class="card-running" aria-label="正在启动">…</span>
    </span>
    <span class="card-name">{{ item.name }}</span>
  </button>
</template>

<style scoped>
.launcher-card {
  min-width: 0;
  min-height: 64px;
  position: relative;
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

.launcher-card:hover {
  background: var(--kt-surface-hover);
}

.launcher-card.selected {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.launcher-card.unavailable {
  opacity: 0.58;
}

.card-icon {
  width: 32px;
  height: 32px;
  position: relative;
  display: grid;
  place-items: center;
}

.card-icon img {
  max-width: 32px;
  max-height: 32px;
  object-fit: contain;
  filter: drop-shadow(0 1px 2px rgba(16, 20, 23, 0.16));
}

.card-glyph {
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
.card-glyph:has(> .tool-pictogram[data-icon-key]) {
  font-size: 28px;
  background: transparent;
  border-color: transparent;
}

.card-pin {
  position: absolute;
  right: -4px;
  bottom: -3px;
  width: 14px;
  height: 14px;
  display: grid;
  place-items: center;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 2px solid var(--kt-surface);
  border-radius: var(--kt-radius-full);
  font-family: var(--kt-font-icon);
  font-size: 7px;
  line-height: 1;
}

.selected .card-pin {
  background: var(--kt-accent);
}

.card-running {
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

.card-kind {
  position: absolute;
  top: 3px;
  right: 4px;
  padding: 0 3px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: 9px;
  line-height: 13px;
}

.selected .card-kind {
  color: var(--kt-accent);
  background: var(--kt-surface);
  border-color: var(--kt-accent);
}

.card-name {
  width: 100%;
  overflow: hidden;
  font-size: var(--kt-fs-xs);
  font-weight: 500;
  line-height: 1.15;
  text-align: center;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.selected .card-name {
  font-weight: 600;
}
</style>
