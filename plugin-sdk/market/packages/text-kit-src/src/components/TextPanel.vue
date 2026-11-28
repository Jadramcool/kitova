<script setup lang="ts">
import { computed } from "vue";

withDefaults(
  defineProps<{
    title: string;
    badge?: string;
    disabled?: boolean;
    readonly?: boolean;
    placeholder?: string;
  }>(),
  {
    badge: "",
    disabled: false,
    readonly: false,
    placeholder: "",
  },
);

const emit = defineEmits<{
  clear: [];
}>();
const model = defineModel<string>({ default: "" });
const lineCount = computed(() => (model.value ? model.value.split(/\r?\n/).length : 0));
const charCount = computed(() => [...model.value].length);

function onInput(event: Event) {
  model.value = (event.target as HTMLTextAreaElement).value;
}
</script>

<template>
  <section class="text-panel">
    <header class="panel-head">
      <div class="panel-title">
        <span>{{ title }}</span>
        <span v-if="badge" class="panel-badge">{{ badge }}</span>
      </div>
      <div v-if="!readonly && !disabled" class="panel-actions">
        <button class="text-button" type="button" :disabled="!model" @click="emit('clear')">
          清空
        </button>
      </div>
    </header>
    <textarea
      class="text-area"
      :class="{ readonly }"
      :value="model"
      :readonly="readonly"
      :disabled="disabled"
      :placeholder="placeholder"
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
      @input="onInput"
    />
    <div class="panel-foot">
      <span>{{ lineCount }} 行</span>
      <span>{{ charCount }} 字符</span>
      <span class="panel-foot-spacer" />
      <slot name="foot-extra" />
    </div>
  </section>
</template>

<style scoped>
.text-panel {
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
  font-family: var(--kt-font-mono);
  font-size: 10px;
  font-weight: 400;
}

.panel-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.text-button {
  padding: 3px 6px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.text-button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.text-button:disabled {
  cursor: default;
  opacity: 0.45;
}

.text-area {
  flex: 1;
  min-height: 0;
  width: 100%;
  resize: none;
  padding: 14px;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  line-height: 1.65;
  tab-size: 2;
}

.text-area::placeholder {
  color: var(--kt-text-muted);
}

.text-area.readonly {
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
}

.text-area:disabled {
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  cursor: default;
}

.panel-foot {
  min-height: 28px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 12px;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

.panel-foot-spacer {
  flex: 1;
}
</style>
