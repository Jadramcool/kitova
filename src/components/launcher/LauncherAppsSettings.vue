<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useManualApps } from "../../composables/useManualApps";
import type { ToastType } from "../../composables/useToast";
import type { LauncherApp } from "../../types/launcher";
import LauncherAddAppDialog from "./LauncherAddAppDialog.vue";

const emit = defineEmits<{
  notify: [payload: { message: string; type: ToastType }];
}>();

const {
  apps,
  totalCount,
  appsFolderCount,
  loading,
  scanning,
  error,
  warning,
  refresh,
  pickManualApp,
  addManualApp,
  removeManualApp,
} = useManualApps();

const addDialogOpen = shallowRef(false);
const manualName = shallowRef("");
const manualPath = shallowRef("");
const addBusy = shallowRef(false);
const addError = shallowRef("");
const pickingApp = shallowRef(false);
const removingId = shallowRef("");
const draggingOver = shallowRef(false);
const dropBusy = shallowRef(false);
let unlistenDragDrop: UnlistenFn | undefined;
let draggedPaths: string[] = [];
let disposed = false;

function notify(message: string, type: ToastType = "ok") {
  emit("notify", { message, type });
}

function openAddDialog() {
  manualName.value = "";
  manualPath.value = "";
  addError.value = "";
  addDialogOpen.value = true;
}

function closeAddDialog() {
  if (addBusy.value) return;
  addDialogOpen.value = false;
  addError.value = "";
}

function nameFromPath(path: string) {
  const file = path.split(/[\\/]/).pop() ?? "";
  return file.replace(/\.(exe|lnk)$/i, "");
}

function isSupportedAppPath(path: string) {
  return /\.(exe|lnk)$/i.test(path.trim());
}

async function handleDroppedPaths(paths: string[]) {
  if (dropBusy.value) return;
  const supported = paths.filter(isSupportedAppPath);
  if (supported.length === 0) {
    notify("只能拖入 .exe 或 .lnk 文件", "err");
    return;
  }

  dropBusy.value = true;
  let added = 0;
  const errors: string[] = [];
  try {
    for (const path of supported) {
      const result = await addManualApp(nameFromPath(path), path);
      if (result.ok) added += 1;
      else errors.push(result.message);
    }
  } finally {
    dropBusy.value = false;
  }

  if (added > 0 && errors.length === 0) {
    notify(`已添加 ${added} 个应用`);
  } else if (added > 0) {
    notify(`已添加 ${added} 个应用，${errors.length} 个未添加`, "err");
  } else {
    notify(errors[0] ?? "拖入的应用添加失败", "err");
  }
}

async function browseManualApp() {
  if (pickingApp.value) return;
  pickingApp.value = true;
  addError.value = "";
  try {
    const result = await pickManualApp();
    if (!result.ok) {
      addError.value = result.message;
      return;
    }
    if (!result.path) return;
    manualPath.value = result.path;
    if (!manualName.value.trim()) manualName.value = nameFromPath(result.path);
  } finally {
    pickingApp.value = false;
  }
}

async function submitManualApp() {
  if (addBusy.value || !manualPath.value.trim()) return;
  addBusy.value = true;
  addError.value = "";
  try {
    const result = await addManualApp(manualName.value, manualPath.value);
    if (!result.ok) {
      addError.value = result.message;
      return;
    }
    addDialogOpen.value = false;
    notify(result.message);
  } finally {
    addBusy.value = false;
  }
}

async function removeApp(app: LauncherApp) {
  if (removingId.value) return;
  removingId.value = app.id;
  try {
    const result = await removeManualApp(app.id);
    notify(result.message, result.ok ? "ok" : "err");
  } finally {
    removingId.value = "";
  }
}

async function rescanApps() {
  await refresh(true);
  if (error.value) {
    notify(error.value, "err");
  } else if (warning.value) {
    notify(warning.value, "err");
  } else {
    notify(`已扫描 ${totalCount.value} 个 Windows 应用`);
  }
}

onMounted(async () => {
  void refresh(false);
  const unlisten = await getCurrentWindow().onDragDropEvent(({ payload }) => {
    if (payload.type === "leave") {
      draggedPaths = [];
      draggingOver.value = false;
      return;
    }
    if (payload.type === "enter") {
      draggedPaths = payload.paths;
      draggingOver.value = draggedPaths.some(isSupportedAppPath);
      return;
    }
    if (payload.type === "over") {
      draggingOver.value = draggedPaths.some(isSupportedAppPath);
      return;
    }

    draggingOver.value = false;
    draggedPaths = [];
    void handleDroppedPaths(payload.paths);
  });
  if (disposed) unlisten();
  else unlistenDragDrop = unlisten;
});

onBeforeUnmount(() => {
  disposed = true;
  unlistenDragDrop?.();
});
</script>

<template>
  <div class="launcher-settings">
    <div class="card launcher-card">
      <header class="launcher-head">
        <div class="launcher-heading">
          <h2 class="launcher-title">
            <span class="launcher-title-icon" aria-hidden="true">&#xe7c4;</span>
            快捷面板应用
          </h2>
          <p>
            自动索引 Windows 开始菜单和 AppsFolder；Start Menu 与 MSIX/UWP 找不到的程序可手动添加。
          </p>
        </div>
        <div class="launcher-actions">
          <button
            class="btn ghost"
            type="button"
            :disabled="loading || scanning"
            @click="rescanApps"
          >
            {{ scanning ? "扫描中…" : "重新扫描" }}
          </button>
          <button class="btn" type="button" @click="openAddDialog">
            <span aria-hidden="true">+</span>
            添加应用
          </button>
        </div>
      </header>

      <div class="launcher-metrics" aria-live="polite">
        <span
          ><strong>{{ totalCount }}</strong> 个已索引应用</span
        >
        <span
          ><strong>{{ appsFolderCount }}</strong> 个来自 AppsFolder</span
        >
        <span
          ><strong>{{ apps.length }}</strong> 个手动添加</span
        >
      </div>

      <div v-if="warning" class="launcher-alert" role="status">{{ warning }}</div>
      <div v-if="error" class="launcher-alert err" role="alert">
        <span>{{ error }}</span>
        <button class="btn ghost sm" type="button" @click="refresh(false)">重试</button>
      </div>

      <section
        class="manual-section"
        :class="{ 'drag-over': draggingOver, 'drop-busy': dropBusy }"
        aria-labelledby="manual-apps-title"
        aria-describedby="manual-drop-hint"
      >
        <div class="manual-head">
          <div>
            <h3 id="manual-apps-title">手动添加的应用</h3>
            <p id="manual-drop-hint">
              这些入口只保存在 Kitova 中；也可以直接把 .exe / .lnk 拖到这里。
            </p>
          </div>
          <span class="manual-count">{{ apps.length }}</span>
        </div>

        <div v-if="loading" class="manual-loading" role="status">
          <span class="loading-dot" aria-hidden="true" />
          正在读取应用列表…
        </div>

        <ul v-else-if="apps.length" class="manual-list">
          <li v-for="app in apps" :key="app.id" class="manual-row">
            <span class="manual-icon" aria-hidden="true">
              <img v-if="app.icon" :src="app.icon" alt="" draggable="false" />
              <span v-else>&#xe7c4;</span>
            </span>
            <span class="manual-copy">
              <strong>{{ app.name }}</strong>
              <span :title="app.path">{{ app.path }}</span>
            </span>
            <button
              class="btn ghost sm remove-button"
              type="button"
              :disabled="removingId === app.id"
              @click="removeApp(app)"
            >
              {{ removingId === app.id ? "移除中…" : "移除" }}
            </button>
          </li>
        </ul>

        <div v-else class="manual-empty">
          <span class="manual-empty-icon" aria-hidden="true">&#xe7c4;</span>
          <strong>还没有手动添加的应用</strong>
          <span>点击“添加应用”选择文件，或把 .exe / .lnk 直接拖到这里。</span>
          <button class="btn ghost" type="button" @click="openAddDialog">添加第一个应用</button>
        </div>

        <div v-if="draggingOver || dropBusy" class="drop-overlay" role="status">
          <span class="drop-overlay-icon" aria-hidden="true">&#xe896;</span>
          <strong>{{ dropBusy ? "正在添加…" : "松开即可添加应用" }}</strong>
          <span>支持 .exe 和 .lnk，可一次拖入多个</span>
        </div>
      </section>
    </div>

    <p class="launcher-note">
      AppsFolder 会自动覆盖 Microsoft Store、MSIX/UWP 和已注册的 Win32
      应用；索引十分钟内复用本地缓存。
    </p>

    <LauncherAddAppDialog
      v-model:name="manualName"
      v-model:path="manualPath"
      :open="addDialogOpen"
      :busy="addBusy"
      :picking="pickingApp"
      :error="addError"
      @browse="browseManualApp"
      @add="submitManualApp"
      @close="closeAddDialog"
    />
  </div>
</template>

<style scoped>
.launcher-settings {
  width: 100%;
  max-width: 760px;
}

.launcher-card {
  overflow: hidden;
  padding: 0;
}

.launcher-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-4);
  padding: var(--kt-space-5);
  border-bottom: 1px solid var(--kt-border);
}

.launcher-heading {
  min-width: 0;
}

.launcher-title {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin: 0;
  font-size: var(--kt-fs-lg);
  font-weight: 700;
}

.launcher-title-icon {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
}

.launcher-heading p {
  max-width: 470px;
  margin: 6px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
}

.launcher-actions {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.launcher-actions .btn span {
  font-size: 17px;
  line-height: 1;
}

.launcher-metrics {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 1px;
  background: var(--kt-border);
  border-bottom: 1px solid var(--kt-border);
}

.launcher-metrics span {
  padding: 11px var(--kt-space-4);
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  font-size: var(--kt-fs-xs);
}

.launcher-metrics strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-weight: 650;
}

.launcher-alert {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
  padding: 9px var(--kt-space-5);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.launcher-alert.err {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}

.manual-section {
  position: relative;
  padding: var(--kt-space-5);
  transition:
    background var(--kt-dur-fast) linear,
    box-shadow var(--kt-dur-fast) linear;
}

.manual-section.drag-over {
  background: color-mix(in srgb, var(--kt-accent-soft) 62%, var(--kt-surface));
  box-shadow: inset 0 0 0 1px var(--kt-accent);
}

.manual-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-4);
  margin-bottom: var(--kt-space-3);
}

.manual-head h3 {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 650;
}

.manual-head p {
  margin: 4px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.manual-count {
  flex: 0 0 auto;
  min-width: 24px;
  height: 20px;
  display: grid;
  place-items: center;
  padding: 0 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
}

.manual-list {
  margin: 0;
  padding: 0;
  list-style: none;
  overflow: hidden;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.manual-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  min-height: 58px;
  padding: 9px var(--kt-space-3);
  background: var(--kt-surface);
}

.manual-row + .manual-row {
  border-top: 1px solid var(--kt-border);
}

.manual-icon {
  flex: 0 0 auto;
  width: 32px;
  height: 32px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}

.manual-icon img {
  max-width: 30px;
  max-height: 30px;
  object-fit: contain;
}

.manual-copy {
  min-width: 0;
  flex: 1;
  display: grid;
  gap: 2px;
}

.manual-copy strong {
  overflow: hidden;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.manual-copy span {
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remove-button {
  flex: 0 0 auto;
}

.manual-loading,
.manual-empty {
  min-height: 132px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-4);
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.manual-empty {
  flex-direction: column;
  text-align: center;
}

.manual-empty strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
}

.manual-empty > span:not(.manual-empty-icon) {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.manual-empty .btn {
  margin-top: var(--kt-space-2);
}

.manual-empty-icon {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-xl);
  line-height: 1;
  opacity: 0.55;
}

.drop-overlay {
  position: absolute;
  inset: 8px;
  z-index: 2;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-1);
  color: var(--kt-text);
  text-align: center;
  background: color-mix(in srgb, var(--kt-surface) 92%, transparent);
  border: 1px dashed var(--kt-accent);
  border-radius: var(--kt-radius-md);
  box-shadow: var(--kt-shadow-card-hover);
  backdrop-filter: blur(2px);
  pointer-events: none;
}

.drop-overlay strong {
  font-size: var(--kt-fs-md);
  font-weight: 650;
}

.drop-overlay > span:not(.drop-overlay-icon) {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.drop-overlay-icon {
  color: var(--kt-accent);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-xl);
  line-height: 1;
}

.loading-dot {
  width: 7px;
  height: 7px;
  border-radius: var(--kt-radius-full);
  background: var(--kt-running);
  animation: settings-pulse 1.2s ease-in-out infinite;
}

.launcher-note {
  margin: var(--kt-space-3) 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
}

@keyframes settings-pulse {
  50% {
    opacity: 0.35;
  }
}

@media (max-width: 720px) {
  .launcher-head {
    flex-direction: column;
  }

  .launcher-actions {
    width: 100%;
  }

  .launcher-actions .btn {
    flex: 1;
  }

  .launcher-metrics {
    grid-template-columns: 1fr;
  }
}

@media (prefers-reduced-motion: reduce) {
  .loading-dot {
    animation: none;
  }
}
</style>
