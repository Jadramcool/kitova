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
  background: color-mix(in srgb, var(--kt-surface-2) 72%, transparent);
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  box-shadow:
    0 1px 4px color-mix(in srgb, var(--kt-text) 5%, transparent),
    inset 0 1px 0 color-mix(in srgb, #ffffff 34%, transparent);
  cursor: pointer;
  transition:
    color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease),
    border-color var(--kt-dur-fast) var(--kt-ease),
    box-shadow var(--kt-dur-fast) var(--kt-ease);
}

.tool-chip:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
  border-color: transparent;
  box-shadow:
    0 4px 12px -2px color-mix(in srgb, var(--kt-text) 7%, transparent),
    inset 0 1px 0 color-mix(in srgb, #ffffff 45%, transparent);
}

.tool-chip.selected {
  color: var(--kt-accent);
  background: linear-gradient(
    180deg,
    color-mix(in srgb, var(--kt-accent) 16%, transparent),
    color-mix(in srgb, var(--kt-accent) 9%, transparent)
  );
  border-color: transparent;
  box-shadow:
    0 6px 18px -4px color-mix(in srgb, var(--kt-accent) 24%, transparent),
    inset 0 1px 8px color-mix(in srgb, #ffffff 36%, transparent);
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
