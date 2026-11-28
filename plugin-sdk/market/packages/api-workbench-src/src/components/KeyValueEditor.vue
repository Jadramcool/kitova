<script setup lang="ts">
import type { KeyValueRow } from "../types";

defineProps<{
  rows: KeyValueRow[];
  keyPlaceholder?: string;
  valuePlaceholder?: string;
  addLabel?: string;
}>();

const emit = defineEmits<{
  add: [];
  remove: [id: string];
}>();
</script>

<template>
  <div class="kv-editor">
    <div class="kv-head" aria-hidden="true">
      <span />
      <span>键</span>
      <span>值</span>
      <span />
    </div>
    <div class="kv-list">
      <div v-for="row in rows" :key="row.id" class="kv-row">
        <input v-model="row.enabled" type="checkbox" :aria-label="`启用 ${row.key || '条目'}`" />
        <input v-model="row.key" type="text" :placeholder="keyPlaceholder || 'key'" spellcheck="false" />
        <input v-model="row.value" type="text" :placeholder="valuePlaceholder || 'value'" spellcheck="false" />
        <button type="button" title="删除条目" aria-label="删除条目" @click="emit('remove', row.id)">×</button>
      </div>
    </div>
    <button type="button" class="add-row" @click="emit('add')">＋ {{ addLabel || "添加条目" }}</button>
  </div>
</template>

<style scoped>
.kv-editor {
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.kv-head,
.kv-row {
  display: grid;
  grid-template-columns: 20px minmax(110px, 0.8fr) minmax(150px, 1.4fr) 24px;
  align-items: center;
  gap: 6px;
}

.kv-head {
  padding: 0 2px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.kv-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.kv-row input[type="checkbox"] {
  margin: 0;
  accent-color: var(--kt-accent);
}

.kv-row input[type="text"] {
  width: 100%;
  min-width: 0;
  height: 28px;
  padding: 0 7px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.kv-row input[type="text"]:focus {
  outline: 2px solid var(--kt-accent);
  outline-offset: 0;
}

.kv-row:has(input[type="checkbox"]:not(:checked)) input[type="text"] {
  opacity: 0.5;
}

.kv-row button,
.add-row {
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.kv-row button {
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
}

.kv-row button:hover {
  color: var(--kt-danger, #c93c3c);
  background: var(--kt-surface-hover);
}

.add-row {
  align-self: flex-start;
  padding: 4px 6px;
}

.add-row:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
</style>
