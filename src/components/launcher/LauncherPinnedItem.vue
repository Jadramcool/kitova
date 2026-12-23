<script setup lang="ts">
import { shallowRef, watch } from "vue";
import type { LauncherItem } from "../../types/launcher";
import ToolIcon from "../ToolIcon.vue";

const props = withDefaults(
  defineProps<{
    item: LauncherItem;
    selected: boolean;
    running: boolean;
    iconEpoch?: number;
  }>(),
  {
    iconEpoch: 0,
  },
);

const emit = defineEmits<{
  activate: [item: LauncherItem];
}>();

const iconFailed = shallowRef(false);
const iconRetry = shallowRef(0);

watch(
  () => props.item.iconUrl,
  () => {
    iconFailed.value = false;
  },
);

watch(
  () => props.iconEpoch,
  () => {
    if (iconFailed.value) {
      iconFailed.value = false;
      iconRetry.value += 1;
    }
  },
);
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
      <img
        v-if="item.iconUrl && !iconFailed"
        :key="iconRetry"
        :src="item.iconUrl"
        alt=""
        draggable="false"
        @error="iconFailed = true"
      />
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
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    border-color var(--kt-dur-fast) var(--kt-ease),
    box-shadow var(--kt-dur-fast) var(--kt-ease);
}

.pinned-item:hover {
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-surface-hover) 82%, transparent);
  border-color: transparent;
  box-shadow: 0 4px 12px -2px color-mix(in srgb, var(--kt-text) 6%, transparent);
}

.pinned-item.selected {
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
  border: 1px solid transparent;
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
