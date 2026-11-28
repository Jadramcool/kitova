<script setup lang="ts">
import type { NamingVariant } from "../lib/transforms";

defineProps<{
  variants: NamingVariant[];
}>();

const emit = defineEmits<{
  copy: [value: string, label: string];
}>();
</script>

<template>
  <section class="naming-panel" aria-label="命名转换结果">
    <header class="panel-head">
      <div class="panel-title">
        <span>输出</span>
        <span class="panel-badge">{{ variants.length || 5 }} 种格式</span>
      </div>
      <span class="panel-hint">分别复制</span>
    </header>

    <div v-if="variants.length" class="variant-list">
      <article v-for="variant in variants" :key="variant.id" class="variant-row">
        <div class="variant-copy">
          <span class="variant-label">{{ variant.label }}</span>
          <code class="variant-value">{{ variant.value }}</code>
        </div>
        <button
          class="copy-button"
          type="button"
          :title="`复制 ${variant.label}`"
          :aria-label="`复制 ${variant.label}`"
          @click="emit('copy', variant.value, variant.label)"
        >
          复制
        </button>
      </article>
    </div>

    <div v-else class="variant-empty">
      <span>输入名称后，这里会分别生成 5 种格式。</span>
    </div>

    <footer class="panel-foot">每个结果独立复制，不会混在一起</footer>
  </section>
</template>

<style scoped>
.naming-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.panel-head {
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 12px;
  border-bottom: 1px solid var(--kt-border);
}

.panel-title {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.panel-badge {
  padding: 1px 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: 10px;
  font-weight: 400;
}

.panel-hint {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.variant-list {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  overflow-y: auto;
}

.variant-row {
  min-height: 58px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 9px 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.variant-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.variant-label {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: 10px;
}

.variant-value {
  overflow: hidden;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.copy-button {
  flex: 0 0 auto;
  padding: 4px 9px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.copy-button:hover {
  color: var(--kt-accent);
  border-color: var(--kt-accent);
}

.copy-button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.variant-empty {
  flex: 1;
  display: grid;
  place-items: center;
  padding: 24px;
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-sm);
}

.panel-foot {
  min-height: 28px;
  display: flex;
  align-items: center;
  padding: 0 12px;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: 10px;
}
</style>
