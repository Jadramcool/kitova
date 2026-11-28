<script setup lang="ts">
import type { TransformCategory, TransformDefinition, TransformId } from "../types";

defineProps<{
  groups: { category: string; items: TransformDefinition[] }[];
  selected: TransformId;
}>();

const emit = defineEmits<{
  select: [id: TransformId];
}>();

const categoryHint: Record<TransformCategory, string> = {
  编码: "Encode",
  解析: "Parse",
  生成: "Create",
  命名: "Naming",
};
</script>

<template>
  <nav class="transform-rail" aria-label="文本转换">
    <section v-for="group in groups" :key="group.category" class="transform-group">
      <div class="group-title">
        <span>{{ group.category }}</span>
        <small>{{ categoryHint[group.category as TransformCategory] }}</small>
      </div>
      <button
        v-for="item in group.items"
        :key="item.id"
        class="transform-item"
        :class="{ active: selected === item.id }"
        type="button"
        :aria-current="selected === item.id ? 'true' : undefined"
        @click="emit('select', item.id)"
      >
        <span class="item-badge" aria-hidden="true">{{ item.badge }}</span>
        <span class="item-name">{{ item.name }}</span>
      </button>
    </section>
  </nav>
</template>

<style scoped>
.transform-rail {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px 0 18px;
}

.transform-group + .transform-group {
  margin-top: 12px;
}

.group-title {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 12px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.group-title small {
  font-family: var(--kt-font-mono);
  font-size: 9px;
  font-weight: 400;
  letter-spacing: 0.04em;
  opacity: 0.72;
}

.transform-item {
  width: 100%;
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 4px 10px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.transform-item:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.transform-item.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
  font-weight: 600;
}

.item-badge {
  width: 28px;
  height: 24px;
  display: grid;
  flex: 0 0 28px;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: 10px;
}

.transform-item.active .item-badge {
  color: var(--kt-accent);
  background: var(--kt-surface);
  border-color: var(--kt-accent);
}

.item-name {
  min-width: 0;
  overflow: hidden;
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.transform-item:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}
</style>
