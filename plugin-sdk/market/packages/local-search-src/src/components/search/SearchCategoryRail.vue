<script setup lang="ts">
import { SEARCH_CATEGORIES } from "../../lib/search";
import type { SearchCategory } from "../../types";

defineProps<{ activeCategory: SearchCategory }>();

const emit = defineEmits<{
  select: [category: SearchCategory];
  openSettings: [];
}>();
</script>

<template>
  <aside class="category-rail" aria-label="文件分类">
    <nav class="category-list">
      <button
        v-for="category in SEARCH_CATEGORIES"
        :key="category.id"
        class="category-button"
        :class="{ active: category.id === activeCategory }"
        type="button"
        :aria-pressed="category.id === activeCategory"
        @click="emit('select', category.id)"
      >
        {{ category.label }}
      </button>
    </nav>

    <button class="settings-button" type="button" title="设置" aria-label="打开设置" @click="emit('openSettings')">
      <span aria-hidden="true">&#xe713;</span>
    </button>
  </aside>
</template>

<style scoped>
.category-rail {
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
  border-right: 1px solid var(--kt-border);
}

.category-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: var(--kt-space-3) 0;
}

.category-button {
  position: relative;
  width: 100%;
  min-height: 36px;
  padding: 0 var(--kt-space-4);
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  text-align: left;
  font: inherit;
  font-size: var(--kt-fs-md);
  cursor: pointer;
}

.category-button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.category-button.active {
  color: var(--kt-accent);
  font-weight: 600;
  background: var(--kt-accent-soft);
}

.category-button.active::before {
  content: "";
  position: absolute;
  left: 0;
  top: 7px;
  bottom: 7px;
  width: 2px;
  background: var(--kt-accent);
  border-radius: 0 var(--kt-radius-full) var(--kt-radius-full) 0;
}

.category-button:focus-visible,
.settings-button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.settings-button {
  flex: 0 0 44px;
  width: 100%;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-top: 1px solid var(--kt-border);
  font-family: var(--kt-font-icon);
  font-size: 17px;
  cursor: pointer;
}

.settings-button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
</style>