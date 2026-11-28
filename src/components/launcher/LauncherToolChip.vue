<script setup lang="ts">
import type { FeatureLauncherItem } from "../../types/launcher";
import ToolIcon from "../ToolIcon.vue";

defineProps<{
  item: FeatureLauncherItem;
  selected: boolean;
  running: boolean;
}>();

const emit = defineEmits<{
  activate: [item: FeatureLauncherItem];
}>();
</script>

<template>
  <button
    class="tool-chip"
    :class="{ selected, unavailable: !item.runnable }"
    type="button"
    role="option"
    :aria-selected="selected"
    :title="item.notice ?? item.description"
    @click="emit('activate', item)"
  >
    <span class="tool-icon" aria-hidden="true">
      <ToolIcon
        :plugin-id="item.feature.source.pluginId"
        :feature-id="item.feature.source.featureId"
        :name="item.name"
        :glyph="item.icon"
      />
    </span>
    <span class="tool-name">{{ item.name }}</span>
    <span v-if="running" class="tool-running" aria-label="正在启动">…</span>
  </button>
</template>

<style scoped>
.tool-chip {
  min-width: 0;
  height: 36px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.tool-chip:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.tool-chip.selected {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.tool-chip.unavailable {
  opacity: 0.58;
}

.tool-icon {
  flex: 0 0 auto;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}
.tool-icon:has(> .tool-pictogram[data-icon-key]) {
  font-size: 18px;
}

.tool-name {
  min-width: 0;
  overflow: hidden;
  font-size: var(--kt-fs-sm);
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tool-running {
  margin-left: auto;
  color: var(--kt-running);
}
</style>
