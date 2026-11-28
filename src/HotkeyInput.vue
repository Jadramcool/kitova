<script setup lang="ts">
import { ref } from "vue";
import { formatHotkey, resolveHotkeyInput } from "./lib/hotkey";

defineProps<{ modelValue: string; label: string; hint?: string }>();
const emit = defineEmits<{ (e: "update:modelValue", v: string): void }>();

const focused = ref(false);

/** 判定与格式化都收在 `lib/hotkey.ts`（那边有单测；这里只管把结论写回 v-model） */
function onKeydown(e: KeyboardEvent) {
  e.preventDefault();
  e.stopPropagation();

  const r = resolveHotkeyInput(e);
  if (r.kind === "set") emit("update:modelValue", r.value);
  else if (r.kind === "clear") emit("update:modelValue", "");
}
</script>

<template>
  <div class="hk">
    <span class="hk-label">{{ label }}</span>
    <input
      class="hk-input"
      :class="{ focused }"
      :value="formatHotkey(modelValue)"
      readonly
      :aria-label="label"
      :placeholder="focused ? '按下组合键…' : '点击后按下快捷键，Backspace 清除'"
      @keydown="onKeydown"
      @focus="focused = true"
      @blur="focused = false"
    />
    <span v-if="hint" class="hk-hint">{{ hint }}</span>
  </div>
</template>

<style scoped>
.hk {
  display: grid;
  grid-template-columns: 96px 1fr;
  align-items: center;
  gap: var(--kt-space-1) var(--kt-space-3);
  margin-bottom: var(--kt-space-4);
}
.hk-label {
  font-size: var(--kt-fs-md);
  color: var(--kt-text);
}
.hk-input {
  min-width: 0;
  padding: 7px var(--kt-space-3);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  outline: none;
  cursor: pointer;
  user-select: none;
  transition:
    border-color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}
.hk-input::placeholder {
  font-family: var(--kt-font);
  color: var(--kt-text-muted);
}
.hk-input:hover {
  border-color: var(--kt-border-strong);
}
.hk-input.focused {
  border-color: var(--kt-accent);
  background: var(--kt-accent-soft);
}
/* 说明文字对齐到输入框下方 */
.hk-hint {
  grid-column: 2;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
</style>
