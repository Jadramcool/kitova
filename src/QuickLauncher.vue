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
let panelVisible = false;
let featuresDirty = false;
let blurTimer: number | undefined;

async function preparePanel(forceApps = false) {
  if (preparing) return;
  preparing = true;
  panelVisible = true;
  try {
    panel.value?.reset();
    if (featuresDirty) {
      featuresDirty = false;
      void launcher.refreshFeatures();
    }
    if (launcher.items.value.length === 0) {
      await launcher.refresh(forceApps);
      await nextTick();
    } else {
      void launcher.refresh(forceApps);
    }
  } finally {
    preparing = false;
  }
}

async function hidePanel() {
  panelVisible = false;
  try {
    await launcherResults.clear();
  } finally {
    try {
      await win.hide();
    } catch {
      /* 窗口已关闭时忽略 */
    }
  }
}

function onQueryChange(value: string) {
  launcherResults.query(value);
}

async function activate(item: LauncherItem, quickInput: PendingQuickInput | null = null) {
  if (launcherResults.activatingKey.value) return;
  const result = await launcher.launch(item, quickInput);
  if (result.ok) await hidePanel();
  else showToast(result.message, "err");
}

async function activateResult(result: LauncherResult) {
  if (launcher.runningKey.value) return;
  const action = await launcherResults.activate(result);
  if (action.ok) await hidePanel();
  else showToast(action.message, "err");
}

async function togglePin(item: LauncherItem) {
  const result = await launcher.togglePin(item);
  if (!result.ok) showToast(result.message, "err");
}

async function refreshApps() {
  await launcher.refresh(true);
  if (launcher.error.value) showToast(launcher.error.value, "err");
}

async function openMainPage() {
  try {
    await api.openMainPage();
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
  if (event.isComposing) return;
  if (event.key === "Escape") {
    event.preventDefault();
    void hidePanel();
  }
}

function markFeaturesDirtyOrRefresh() {
  if (!panelVisible) {
    featuresDirty = true;
    return;
  }
  void launcher.refreshFeatures();
}

onMounted(async () => {
  track(await listen(EVENTS.PLUGINS_CHANGED, markFeaturesDirtyOrRefresh));
  track(await listen(EVENTS.TOOLBOX_CHANGED, markFeaturesDirtyOrRefresh));
  const focusUnlisten = await win.onFocusChanged(({ payload }) => {
    if (!disposed && payload) {
      window.clearTimeout(blurTimer);
      blurTimer = undefined;
      void preparePanel();
    }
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
    :icon-epoch="launcher.iconEpoch.value"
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
  border: 0;
  border-radius: var(--kt-radius-md);
  box-shadow:
    inset 0 1px 6px color-mix(in srgb, #ffffff 28%, transparent),
    var(--kt-shadow-pop);
  font-size: var(--kt-fs-xs);
}

.launcher-toast.err {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger-soft) 92%, var(--kt-surface));
}
</style>
