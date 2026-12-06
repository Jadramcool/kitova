<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import ToolIcon from "../ToolIcon.vue";

withDefaults(
  defineProps<{
    title: string;
    subtitle?: string;
    icon?: string;
    pluginId?: string;
    featureId?: string;
  }>(),
  {
    subtitle: "",
    icon: "",
    pluginId: "",
    featureId: "",
  },
);

const win = getCurrentWindow();
const maximized = ref(false);

async function syncMaximized() {
  try {
    maximized.value = await win.isMaximized();
  } catch {
    /* 窗口 API 不可用时保持「最大化」图标 */
  }
}

function minimize() {
  win.minimize().catch(() => {});
}

function toggleMaximize() {
  win.toggleMaximize().catch(() => {});
}

function close() {
  win.close().catch(() => {});
}

let unlistenResize: (() => void) | undefined;
let disposed = false;
onMounted(async () => {
  await syncMaximized();
  if (disposed) return;
  const stopResize = await win.onResized(() => {
    if (!disposed) void syncMaximized();
  });
  if (disposed) {
    stopResize();
    return;
  }
  unlistenResize = stopResize;
});
onUnmounted(() => {
  disposed = true;
  unlistenResize?.();
});
</script>

<template>
  <div class="tool-window">
    <header class="tool-titlebar" data-tauri-drag-region>
      <div class="tool-identity" data-tauri-drag-region>
        <span v-if="icon || pluginId" class="tool-ico" aria-hidden="true">
          <ToolIcon :plugin-id="pluginId" :feature-id="featureId" :glyph="icon" />
        </span>
        <span class="tool-title" data-tauri-drag-region>{{ title }}</span>
        <span v-if="subtitle" class="tool-sub" data-tauri-drag-region>{{ subtitle }}</span>
      </div>

      <div class="tool-head-extra">
        <slot name="head-extra" />
      </div>

      <div class="tool-window-controls">
        <button class="win-btn" type="button" aria-label="最小化" title="最小化" @click="minimize">
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8h9" /></svg>
        </button>
        <button
          class="win-btn"
          type="button"
          :aria-label="maximized ? '还原' : '最大化'"
          :title="maximized ? '还原' : '最大化'"
          @click="toggleMaximize"
        >
          <svg v-if="!maximized" viewBox="0 0 16 16" aria-hidden="true">
            <rect x="3.5" y="3.5" width="9" height="9" rx="1.2" />
          </svg>
          <svg v-else viewBox="0 0 16 16" aria-hidden="true">
            <rect x="3" y="5.5" width="7.5" height="7.5" rx="1.2" />
            <path
              d="M5.8 5.5V4.2a1.2 1.2 0 0 1 1.2-1.2h5.8a1.2 1.2 0 0 1 1.2 1.2v5.8a1.2 1.2 0 0 1-1.2 1.2h-1.3"
            />
          </svg>
        </button>
        <button class="win-btn close" type="button" aria-label="关闭" title="关闭" @click="close">
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8" /></svg>
        </button>
      </div>
    </header>

    <main class="tool-content">
      <slot />
    </main>

    <footer v-if="$slots.footer" class="tool-footer">
      <slot name="footer" />
    </footer>
  </div>
</template>

<style>
html body {
  background: transparent;
}

body {
  overflow: hidden;
}
</style>

<style scoped>
.tool-window {
  height: 100vh;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-bg);
  color: var(--kt-text);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-lg);
}

.tool-titlebar {
  flex: 0 0 36px;
  min-width: 0;
  display: flex;
  align-items: center;
  background: var(--kt-chrome-bg);
  border-bottom: 1px solid var(--kt-chrome-border);
  user-select: none;
}

.tool-identity {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 var(--kt-space-3);
  color: var(--kt-chrome-fg-strong);
}

.tool-ico {
  flex: 0 0 auto;
  color: var(--kt-chrome-active-fg);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}
.tool-ico:has(> .tool-pictogram[data-icon-key]) {
  font-size: 22px;
}

.tool-title {
  flex: 0 0 auto;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.tool-sub {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tool-head-extra {
  min-width: 0;
  flex: 1;
  display: flex;
  justify-content: flex-end;
  align-items: center;
  padding: 0 var(--kt-space-2);
}

.tool-window-controls {
  flex: 0 0 auto;
  align-self: stretch;
  display: flex;
}

.win-btn {
  width: 42px;
  height: 100%;
  display: grid;
  place-items: center;
  border: 0;
  background: transparent;
  color: var(--kt-chrome-fg);
  cursor: pointer;
}

.win-btn:hover {
  background: var(--kt-chrome-hover-bg);
  color: var(--kt-chrome-fg-strong);
}

.win-btn.close:hover {
  background: var(--kt-chrome-close-hover);
  color: #fff;
}

.win-btn svg {
  width: 12px;
  height: 12px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.2;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.win-btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -3px;
}

.tool-content {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.tool-footer {
  flex: 0 0 auto;
  min-height: 32px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-4);
  padding: var(--kt-space-2) var(--kt-space-3);
  overflow: auto;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

@media (max-width: 680px) {
  .tool-sub {
    display: none;
  }
}
</style>
