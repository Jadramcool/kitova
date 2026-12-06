<script setup lang="ts">
import { nextTick, onMounted, shallowRef, useTemplateRef } from "vue";
import {
  closePluginWindow,
  isPluginAlwaysOnTop,
  isPluginMaximized,
  minimizePluginWindow,
  setPluginAlwaysOnTop,
  togglePluginMaximize,
} from "../../lib/window";

defineProps<{ placeholder: string }>();
const query = defineModel<string>("query", { required: true });
const emit = defineEmits<{ openSettings: [] }>();

const inputRef = useTemplateRef<HTMLInputElement>("queryInput");
const pinned = shallowRef(false);
const maximized = shallowRef(false);

function focus() {
  inputRef.value?.focus();
  inputRef.value?.select();
}

function clear() {
  query.value = "";
  void nextTick(focus);
}

function minimize() {
  void minimizePluginWindow();
}

function toggleMaximize() {
  maximized.value = !maximized.value;
  void togglePluginMaximize();
}

function togglePin() {
  pinned.value = !pinned.value;
  const value = pinned.value;
  void setPluginAlwaysOnTop(value);
}

function close() {
  void closePluginWindow();
}

onMounted(() => {
  void nextTick(focus);
  void Promise.all([isPluginMaximized(), isPluginAlwaysOnTop()]).then(([max, top]) => {
    maximized.value = max;
    pinned.value = top;
  });
});

defineExpose({ focus });
</script>

<template>
  <header class="command-bar" data-tauri-drag-region>
    <div class="plugin-chip" data-tauri-drag-region>
      <span class="plugin-mark" aria-hidden="true">&#xe721;</span>
      <span class="plugin-name">本地搜索</span>
      <span class="plugin-close" aria-hidden="true">×</span>
    </div>

    <label class="search-line">
      <input
        ref="queryInput"
        v-model="query"
        type="search"
        :placeholder="placeholder"
        spellcheck="false"
        autocomplete="off"
      />
      <button v-if="query" class="clear-button" type="button" aria-label="清空搜索" @click="clear">
        &#xe711;
      </button>
      <kbd>Tab</kbd>
    </label>

    <button class="bar-button" type="button" title="搜索设置" aria-label="搜索设置" @click="emit('openSettings')">
      ⋯
    </button>

    <span class="window-separator" aria-hidden="true" />

    <button
      class="window-button"
      :class="{ active: pinned }"
      type="button"
      :aria-pressed="pinned"
      :title="pinned ? '取消置顶' : '置顶'"
      @click="togglePin"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M6 2.8h4M7 2.8v3.1L4.8 8.4v1.2h6.4V8.4L9 5.9V2.8M8 9.6v3.2" />
      </svg>
    </button>
    <button class="window-button" type="button" title="最小化" aria-label="最小化" @click="minimize">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8h9" /></svg>
    </button>
    <button
      class="window-button"
      type="button"
      :title="maximized ? '还原' : '最大化'"
      :aria-label="maximized ? '还原' : '最大化'"
      @click="toggleMaximize"
    >
      <svg v-if="!maximized" viewBox="0 0 16 16" aria-hidden="true">
        <rect x="3.5" y="3.5" width="9" height="9" rx="1" />
      </svg>
      <svg v-else viewBox="0 0 16 16" aria-hidden="true">
        <rect x="3" y="5.5" width="7.5" height="7.5" rx="1" />
        <path d="M5.8 5.5V4.2A1.2 1.2 0 0 1 7 3h5.8A1.2 1.2 0 0 1 14 4.2v5.8a1.2 1.2 0 0 1-1.2 1.2h-1.3" />
      </svg>
    </button>
    <button class="window-button close" type="button" title="关闭" aria-label="关闭" @click="close">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" /></svg>
    </button>
  </header>
</template>

<style scoped>
.command-bar {
  flex: 0 0 52px;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-left: var(--kt-space-3);
  background: var(--kt-chrome-bg);
  border-bottom: 1px solid var(--kt-chrome-border);
  user-select: none;
}

.plugin-chip {
  flex: 0 0 auto;
  height: 30px;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 0 9px 0 7px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-accent-soft) 76%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--kt-accent) 16%, var(--kt-border));
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.plugin-mark {
  color: var(--kt-accent);
  font-family: var(--kt-font-icon);
  font-size: 16px;
}

.plugin-close {
  margin-left: 2px;
  color: var(--kt-text-dim);
  font-size: 14px;
  font-weight: 400;
}

.search-line {
  flex: 1;
  min-width: 0;
  height: 36px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 3px 0 4px;
}

.search-line input {
  flex: 1;
  min-width: 0;
  height: 34px;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font: inherit;
  font-size: 18px;
  font-weight: 400;
}

.search-line input::placeholder {
  color: var(--kt-text-muted);
}

.search-line input::-webkit-search-cancel-button {
  display: none;
}

.search-line kbd {
  flex: 0 0 auto;
  opacity: 0;
  transition: opacity var(--kt-dur-fast) var(--kt-ease);
}

.search-line:focus-within kbd {
  opacity: 1;
}

.clear-button,
.bar-button,
.window-button {
  display: grid;
  place-items: center;
  color: var(--kt-chrome-fg);
  background: transparent;
  border: 0;
  cursor: pointer;
}

.clear-button {
  width: 26px;
  height: 26px;
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-icon);
  font-size: 13px;
}

.clear-button:hover,
.bar-button:hover,
.window-button:hover {
  background: var(--kt-chrome-hover);
  color: var(--kt-chrome-fg-strong);
}

.bar-button {
  flex: 0 0 28px;
  height: 28px;
  border-radius: var(--kt-radius-sm);
  font-size: 21px;
  line-height: 1;
}

.window-separator {
  width: 1px;
  height: 22px;
  margin-left: 2px;
  background: var(--kt-chrome-border);
}

.window-button {
  flex: 0 0 34px;
  align-self: stretch;
}

.window-button svg {
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-linejoin: round;
  stroke-width: 1.2;
}

.window-button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.window-button.close:hover {
  color: #fff;
  background: var(--kt-danger);
}
</style>