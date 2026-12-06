<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "./api";
import LauncherPanel from "./components/launcher/LauncherPanel.vue";
import { useLauncher } from "./composables/useLauncher";
import { useLauncherResults } from "./composables/useLauncherResults";
import { useHostEvents } from "./composables/useHostEvents";
import { useToast } from "./composables/useToast";
import type { PendingQuickInput } from "./lib/quickInput";
import type { LauncherItem, LauncherResult } from "./types/launcher";
import { EVENTS } from "./types/events";

const win = getCurrentWindow();
const { message: toast, type: toastType, show: showToast } = useToast();
const launcher = useLauncher();
const launcherResults = useLauncherResults();
const panel = useTemplateRef<InstanceType<typeof LauncherPanel>>("panel");
const track = useHostEvents();

let unlistenFocus: (() => void) | undefined;
let preparing = false;
let disposed = false;
let blurTimer: number | undefined;

async function preparePanel(forceApps = false) {
  if (preparing) return;
  preparing = true;
  try {
    panel.value?.reset();
    if (launcher.items.value.length === 0) {
      await launcher.refresh(forceApps);
      await nextTick();
      panel.value?.reset();
    } else {
      void launcher.refresh(forceApps);
    }
  } finally {
    preparing = false;
  }
}

async function hidePanel() {
  try {
    await launcherResults.clear();
  } finally {
    await win.hide();
  }
}

function onQueryChange(value: string) {
  launcherResults.query(value);
}

async function activate(item: LauncherItem, quickInput: PendingQuickInput | null = null) {
  if (launcherResults.activatingKey.value) {
    showToast("正在交给插件处理，请稍候", "err");
    return;
  }
  const result = await launcher.launch(item, quickInput);
  showToast(result.message, result.ok ? "ok" : "err");
  if (result.ok) await hidePanel();
}

async function activateResult(result: LauncherResult) {
  if (launcher.runningKey.value) {
    showToast("正在打开其他条目，请稍候", "err");
    return;
  }
  const action = await launcherResults.activate(result);
  showToast(action.message, action.ok ? "ok" : "err");
  if (action.ok) await hidePanel();
}

async function togglePin(item: LauncherItem) {
  const result = await launcher.togglePin(item);
  showToast(result.message, result.ok ? "ok" : "err");
}

async function refreshApps() {
  await launcher.refresh(true);
  showToast(
    launcher.error.value ||
      `已扫描 ${launcher.appCount.value} 个应用和 ${launcher.featureCount.value} 个工具`,
    launcher.error.value ? "err" : "ok",
  );
}

async function openMainPage() {
  try {
    const message = await api.openMainPage();
    showToast(message);
    await hidePanel();
  } catch (e) {
    showToast(String(e), "err");
  }
}

function onBlur() {
  window.clearTimeout(blurTimer);
  blurTimer = window.setTimeout(() => {
    blurTimer = undefined;
    if (!disposed && !document.hasFocus()) void hidePanel();
  }, 120);
}

function onWindowKey(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    void hidePanel();
  }
}

onMounted(async () => {
  track(await listen(EVENTS.PLUGINS_CHANGED, () => void launcher.refreshFeatures()));
  track(await listen(EVENTS.TOOLBOX_CHANGED, () => void launcher.refreshFeatures()));
  const focusUnlisten = await win.onFocusChanged(({ payload }) => {
    if (!disposed && payload) void preparePanel();
  });
  if (disposed) {
    focusUnlisten();
    return;
  }
  unlistenFocus = focusUnlisten;
  window.addEventListener("keydown", onWindowKey);
  window.addEventListener("blur", onBlur);
  if (disposed) return;
  await preparePanel();
});

onBeforeUnmount(() => {
  disposed = true;
  window.clearTimeout(blurTimer);
  window.removeEventListener("keydown", onWindowKey);
  window.removeEventListener("blur", onBlur);
  unlistenFocus?.();
  void launcherResults.clear();
});
</script>

<template>
  <LauncherPanel
    ref="panel"
    :items="launcher.items.value"
    :results="launcherResults.results.value"
    :loading="launcher.loading.value"
    :scanning="launcher.scanning.value"
    :running-key="launcher.runningKey.value"
    :result-loading="launcherResults.loading.value"
    :result-stale="launcherResults.stale.value"
    :result-running-key="launcherResults.activatingKey.value"
    :warning="launcher.warning.value"
    :error="launcher.error.value"
    :result-error="launcherResults.error.value"
    :result-errors="launcherResults.errors.value"
    @activate="activate"
    @activate-result="activateResult"
    @close="hidePanel"
    @open-main="openMainPage"
    @pin="togglePin"
    @query-change="onQueryChange"
    @refresh="refreshApps"
  />
  <div v-if="toast" class="launcher-toast" :class="toastType" role="status">{{ toast }}</div>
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
.launcher-toast {
  position: absolute;
  right: var(--kt-space-4);
  bottom: 50px;
  max-width: calc(100% - 32px);
  padding: 7px 10px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  box-shadow: var(--kt-shadow-pop);
  font-size: var(--kt-fs-xs);
}

.launcher-toast.err {
  color: var(--kt-danger);
  border-color: var(--kt-danger);
}
</style>
