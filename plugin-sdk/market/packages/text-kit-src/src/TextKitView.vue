<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import TextPanel from "./components/TextPanel.vue";
import NamingResultsPanel from "./components/NamingResultsPanel.vue";
import TransformRail from "./components/TransformRail.vue";
import { useTextKit } from "./composables/useTextKit";
import { TRANSFORMS, TRANSFORM_GROUPS } from "./lib/transforms";

const win = getCurrentWindow();
const kit = useTextKit();

const activeDescription = computed(() => kit.activeTransform.value.description);
const isNaming = computed(() => kit.activeId.value === "naming");
const footerStatus = computed(() => {
  if (kit.running.value) return "正在转换";
  if (kit.error.value) return "转换失败";
  return kit.status.value || "就绪";
});
const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (kit.error.value) return "err";
  return /完成|复制|读取/.test(kit.status.value) ? "ok" : "muted";
});

function closeWindow() {
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => {});
}

function onKeydown(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (event.key === "Escape") {
    event.preventDefault();
    closeWindow();
    return;
  }
  if (command && event.key === "Enter") {
    event.preventDefault();
    void kit.run();
    return;
  }
  if (command && event.shiftKey && event.key.toLocaleLowerCase() === "c") {
    event.preventDefault();
    if (!isNaming.value) void kit.copyResult();
    return;
  }
}

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "文本工具",
    badge: "仅本机处理",
    footerItems: [
      { keys: ["Ctrl", "V"], label: "粘贴" },
      { keys: ["Ctrl", "Enter"], label: "重新转换" },
      ...(isNaming.value
        ? []
        : [{ keys: ["Ctrl", "Shift", "C"], label: "复制结果" }]),
      { keys: ["Esc"], label: "关闭" },
    ],
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

watch([kit.activeTransform, kit.error, kit.running, kit.status], syncChrome, {
  immediate: true,
  flush: "post",
});

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.KitovaAction?.onRun((featureId) => void kit.runAction(featureId));
  window.KitovaFeature?.onOpen((featureId) => {
    if (featureId === "workspace") syncChrome();
  });
  window.KitovaQuickInput?.onAvailable((item) => void kit.loadQuickInput(item.id));
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <div class="textkit-view">
    <aside class="rail">
      <div class="rail-brand">
        <span class="rail-mark" aria-hidden="true">TK</span>
        <div class="rail-brand-copy">
          <strong>TEXTKIT</strong>
          <span>{{ TRANSFORMS.length }} 个本地文本操作</span>
        </div>
      </div>
      <TransformRail
        :groups="TRANSFORM_GROUPS"
        :selected="kit.activeId.value"
        @select="kit.select"
      />
    </aside>

    <main class="workspace">
      <header class="workspace-head">
        <span class="transform-mark" aria-hidden="true">{{ kit.activeTransform.value.badge }}</span>
        <div class="transform-copy">
          <h1>{{ kit.activeTransform.value.name }}</h1>
          <p>{{ activeDescription }}</p>
        </div>
        <span class="privacy-note">
          <span class="privacy-dot" aria-hidden="true" />
          仅本机处理 · 不读取剪贴板
        </span>
      </header>

      <div v-if="kit.error.value" class="error-banner" role="alert">
        <span class="error-mark" aria-hidden="true">!</span>
        <span>{{ kit.error.value }}</span>
        <button type="button" @click="kit.error.value = ''">关闭</button>
      </div>

      <div class="editor-grid">
        <TextPanel
          v-model="kit.input.value"
          title="输入"
          :badge="kit.activeTransform.value.generates ? '无需输入' : 'Ctrl V 粘贴'"
          :disabled="kit.activeTransform.value.generates"
          :placeholder="kit.activeTransform.value.placeholder"
          @clear="kit.clearAll"
        />
        <NamingResultsPanel
          v-if="isNaming"
          :variants="kit.namingResults.value"
          @copy="kit.copyText"
        />
        <TextPanel
          v-else
          v-model="kit.output.value"
          title="输出"
          :badge="kit.activeTransform.value.outputLabel"
          readonly
          placeholder="转换结果会显示在这里"
        />
      </div>

      <div class="action-bar">
        <div class="run-state" aria-live="polite">
          <span
            class="state-dot"
            :class="{ running: kit.running.value, error: kit.error.value }"
            aria-hidden="true"
          />
          <span>{{ footerStatus }}</span>
          <span class="state-separator" />
          <span v-if="isNaming">
            {{ kit.namingResults.value.length }} 种格式
          </span>
          <span v-else>{{ kit.inputCount.value }} → {{ kit.outputCount.value }} 字符</span>
        </div>
        <button
          v-if="kit.activeTransform.value.generates"
          class="btn ghost"
          type="button"
          :disabled="kit.running.value"
          @click="kit.run()"
        >
          重新生成
        </button>
        <button
          v-else
          class="btn ghost"
          type="button"
          :disabled="kit.running.value || !kit.input.value"
          @click="kit.run()"
        >
          重新转换
        </button>
        <button
          v-if="!isNaming"
          class="btn primary"
          type="button"
          :disabled="!kit.canCopy.value"
          @click="kit.copyResult"
        >
          复制结果
        </button>
      </div>
    </main>

    <transition name="toast-fade">
      <div
        v-if="kit.notice.value"
        class="toast"
        :class="kit.noticeType.value"
        role="status"
        aria-live="polite"
      >
        {{ kit.notice.value }}
      </div>
    </transition>
  </div>
</template>

<style>
html,
body {
  overflow: hidden;
}
</style>

<style scoped>
.textkit-view {
  height: 100vh;
  min-height: 0;
  display: grid;
  grid-template-columns: 218px minmax(0, 1fr);
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-bg);
}

.rail {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-side-bg);
  border-right: 1px solid var(--kt-side-border);
}

.rail-brand {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 16px 12px 10px;
}

.rail-mark {
  width: 32px;
  height: 32px;
  display: grid;
  flex: 0 0 32px;
  place-items: center;
  color: #fff;
  background: #5264d9;
  border-radius: 9px;
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: -0.04em;
}

.rail-brand-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.rail-brand-copy strong {
  font-family: var(--kt-font-mono);
  font-size: 11px;
  letter-spacing: 0.08em;
}

.rail-brand-copy span {
  color: var(--kt-text-muted);
  font-size: 10px;
}

.workspace {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 16px 18px 14px;
  overflow: hidden;
}

.workspace-head {
  flex: 0 0 auto;
  min-height: 46px;
  display: flex;
  align-items: center;
  gap: 12px;
}

.transform-mark {
  width: 38px;
  height: 38px;
  display: grid;
  flex: 0 0 38px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-weight: 700;
}

.transform-copy {
  min-width: 0;
  flex: 1;
}

.transform-copy h1 {
  margin: 0;
  font-size: var(--kt-fs-xl);
  line-height: 1.25;
}

.transform-copy p {
  margin-top: 2px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.privacy-note {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.privacy-dot {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}

.error-banner {
  flex: 0 0 auto;
  min-height: 36px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 10px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid var(--kt-danger);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.error-banner > span:nth-child(2) {
  flex: 1;
}

.error-mark {
  width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  border: 1px solid currentColor;
  border-radius: 50%;
  font-size: 11px;
  font-weight: 700;
}

.error-banner button {
  padding: 2px 6px;
  color: inherit;
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.editor-grid {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
}

.action-bar {
  flex: 0 0 44px;
  display: flex;
  align-items: center;
  gap: 8px;
}

.run-state {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.run-state > span:not(.state-dot, .state-separator) {
  overflow: hidden;
  text-overflow: ellipsis;
}

.state-dot {
  width: 6px;
  height: 6px;
  flex: 0 0 6px;
  background: var(--kt-success);
  border-radius: 50%;
}

.state-dot.running {
  background: var(--kt-running);
  animation: state-pulse 0.9s ease-in-out infinite;
}

.state-dot.error {
  background: var(--kt-danger);
  animation: none;
}

.state-separator {
  width: 1px;
  height: 12px;
  flex: 0 0 1px;
  background: var(--kt-border);
}

.btn.primary {
  min-width: 92px;
}

.btn:focus-visible,
.error-banner button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.toast {
  position: fixed;
  right: 18px;
  bottom: 54px;
  z-index: var(--kt-z-toast);
}

.toast-fade-enter-active,
.toast-fade-leave-active {
  transition: opacity var(--kt-dur-fast) var(--kt-ease);
}

.toast-fade-enter-from,
.toast-fade-leave-to {
  opacity: 0;
}

@keyframes state-pulse {
  50% {
    opacity: 0.35;
  }
}

@media (max-width: 900px) {
  .textkit-view {
    grid-template-columns: 188px minmax(0, 1fr);
  }

  .workspace {
    padding-right: 14px;
    padding-left: 14px;
  }

  .privacy-note {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .state-dot.running {
    animation: none;
  }
}
</style>
