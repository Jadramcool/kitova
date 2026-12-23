<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import DuplicatesPanel from "./components/DuplicatesPanel.vue";
import FileQueue from "./components/FileQueue.vue";
import HashPanel from "./components/HashPanel.vue";
import RenamePanel from "./components/RenamePanel.vue";
import { useFileToolkit } from "./composables/useFileToolkit";
import { formatBytes } from "./lib/format";
import type { FileMode } from "./types";

const win = getCurrentWindow();
const kit = useFileToolkit();
let removeBeforeClose: (() => void) | undefined;

const modeMeta: Record<FileMode, { title: string; description: string; badge: string }> = {
  rename: {
    title: "批量重命名",
    description: "模板、正则替换、序号与大小写规则组合，执行前完整预览。",
    badge: "REN",
  },
  hash: {
    title: "文件哈希",
    description: "流式计算 SHA-256 / SHA-512，用于完整性校验与内容比对。",
    badge: "HASH",
  },
  duplicates: {
    title: "重复文件",
    description: "按大小预分组，再以 SHA-256 确认内容相同；只读扫描。",
    badge: "DUP",
  },
};

const currentMeta = computed(() => modeMeta[kit.mode.value]);
const footerStatus = computed(() => {
  if (kit.busy.value) return kit.busyLabel.value || "正在处理";
  if (kit.mode.value === "rename" && kit.renameRuleError.value) {
    return kit.renameRuleError.value;
  }
  if (kit.mode.value === "rename" && kit.conflictCount.value) {
    return `${kit.conflictCount.value} 个命名冲突`;
  }
  if (kit.mode.value === "duplicates" && kit.duplicateData.value) {
    return kit.duplicateData.value.groups.length
      ? `${kit.duplicateData.value.groups.length} 组重复 · ${formatBytes(kit.duplicateData.value.totalWastedBytes)}`
      : "未发现重复文件";
  }
  if (kit.mode.value === "hash" && kit.hashResults.value.length) {
    return kit.hashErrorCount.value
      ? `${kit.hashErrorCount.value} 个文件哈希失败`
      : `已计算 ${kit.hashResults.value.length} 个哈希`;
  }
  return kit.files.value.length
    ? `已选 ${kit.selectedCount.value}/${kit.files.value.length} · ${formatBytes(kit.selectedTotalSize.value)}`
    : "请选择文件或文件夹";
});
const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (kit.busy.value) return "muted";
  if (kit.renameRuleError.value || kit.conflictCount.value || kit.hashErrorCount.value) {
    return "err";
  }
  if (kit.duplicateData.value?.groups.length || kit.hashResults.value.length) return "ok";
  return "muted";
});

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "文件工具箱",
    badge: "本机文件",
    footerItems: [
      { keys: ["Ctrl", "O"], label: "添加文件" },
      { keys: ["Ctrl", "Shift", "O"], label: "添加文件夹" },
      { keys: ["Ctrl", "Enter"], label: currentMeta.value.title },
      ...(kit.mode.value === "rename" && kit.lastMoves.value.length
        ? [{ keys: ["Ctrl", "Z"], label: "撤销重命名" }]
        : []),
    ],
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

watch(
  [
    kit.mode,
    kit.files,
    kit.selectedCount,
    kit.busy,
    kit.busyLabel,
    kit.renameRuleError,
    kit.conflictCount,
    kit.hashResults,
    kit.duplicateData,
  ],
  syncChrome,
  { deep: true, immediate: true, flush: "post" },
);

function closeWindow() {
  if (kit.busy.value) {
    kit.showNotice(`${kit.busyLabel.value || "正在处理"}，完成后再关闭窗口`, "muted");
    return;
  }
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => {});
}

function setMode(mode: FileMode) {
  kit.setMode(mode);
}

function runPrimary() {
  if (kit.mode.value === "rename") void kit.renameSelected();
  else if (kit.mode.value === "hash") void kit.computeHashes();
  else void kit.scanDuplicates();
}

function onKeydown(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (command && event.key.toLocaleLowerCase() === "o") {
    event.preventDefault();
    if (event.shiftKey) void kit.addFolder();
    else void kit.addFiles();
  } else if (command && event.key === "Enter") {
    event.preventDefault();
    runPrimary();
  } else if (command && !event.shiftKey && event.key.toLocaleLowerCase() === "z") {
    if (kit.mode.value === "rename" && kit.lastMoves.value.length) {
      event.preventDefault();
      void kit.undoRename();
    }
  } else if (command && ["1", "2", "3"].includes(event.key)) {
    const mode = (["rename", "hash", "duplicates"] as FileMode[])[Number(event.key) - 1];
    if (mode) {
      event.preventDefault();
      setMode(mode);
    }
  } else if (event.key === "Escape") {
    closeWindow();
  }
}

function useAction(featureId: string) {
  kit.applyAction(featureId);
  syncChrome();
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  syncChrome();
  removeBeforeClose = window.KitovaChrome?.onBeforeClose(() => {
    if (!kit.busy.value) return true;
    kit.showNotice(`${kit.busyLabel.value || "正在处理"}，完成后再关闭窗口`, "muted");
    return false;
  });
  window.KitovaAction?.onRun((featureId) => useAction(featureId));
  window.KitovaFeature?.onOpen((featureId) => {
    if (featureId === "workspace") syncChrome();
  });
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  removeBeforeClose?.();
});
</script>

<template>
  <div class="file-toolkit" :aria-busy="kit.busy.value">
    <header class="workspace-head">
      <div class="brand-mark" aria-hidden="true"><span>FILE</span></div>
      <div class="head-copy">
        <div class="title-line">
          <h1>文件工具箱</h1>
          <span class="local-badge">NATIVE · LOCAL</span>
          <span v-if="kit.busy.value" class="busy-badge" role="status" aria-live="polite">
            <i aria-hidden="true" />
            {{ kit.busyLabel.value || "正在处理" }}
          </span>
        </div>
        <p>批量重命名、哈希校验与重复文件扫描，所有文件操作仅在确认后执行</p>
      </div>
      <div class="head-actions">
        <button type="button" class="secondary-add" :disabled="kit.busy.value" @click="kit.addFolder">
          ＋ 文件夹
        </button>
        <button type="button" class="primary-add" :disabled="kit.busy.value" @click="kit.addFiles">
          ＋ 文件
        </button>
      </div>
    </header>

    <div class="workspace-grid">
      <aside class="mode-rail" aria-label="文件工具">
        <div class="mode-brand">
          <span class="mode-mark" aria-hidden="true">FILE</span>
          <div>
            <strong>FILE TOOLS</strong>
            <span>3 个本地文件工作流</span>
          </div>
        </div>
        <nav class="mode-list">
          <button
            v-for="mode in (['rename', 'hash', 'duplicates'] as FileMode[])"
            :key="mode"
            type="button"
            :class="{ active: kit.mode.value === mode }"
            :disabled="kit.busy.value"
            @click="setMode(mode)"
          >
            <span class="mode-badge" aria-hidden="true">{{ modeMeta[mode].badge }}</span>
            <span>
              <strong>{{ modeMeta[mode].title }}</strong>
              <small>{{ modeMeta[mode].description.split("，")[0] }}</small>
            </span>
          </button>
        </nav>

        <section class="scan-card">
          <h3>扫描范围</h3>
          <label class="check-line">
            <input v-model="kit.recursive.value" type="checkbox" />
            递归子文件夹
          </label>
          <label class="filter-field">
            <span>扩展名筛选</span>
            <input
              v-model="kit.extensionFilter.value"
              type="text"
              placeholder="如 jpg, png, pdf"
              spellcheck="false"
            />
          </label>
          <div class="root-line">
            <span>{{ kit.roots.value.length }} 个根目录</span>
            <button type="button" :disabled="kit.busy.value" @click="kit.rescan">刷新</button>
          </div>
          <p v-if="kit.scanState.value?.truncated" class="scan-warning" role="status">
            已达到 10,000 个文件上限，请缩小目录或追加扩展名筛选。
          </p>
          <p v-else-if="kit.scanState.value?.skipped" class="scan-warning muted" role="status">
            本次扫描跳过 {{ kit.scanState.value.skipped }} 个无法读取的项目。
          </p>
        </section>

        <div class="rail-tip">
          <strong>只读优先</strong>
          <p>哈希与重复查找不会修改文件；批量重命名会先预检并在失败时自动回滚。</p>
        </div>
      </aside>

      <FileQueue
        :files="kit.files.value"
        :selected-paths="kit.selectedPaths.value"
        :selected-count="kit.selectedCount.value"
        :selected-total-size="kit.selectedTotalSize.value"
        :all-selected="kit.allSelected.value"
        :busy="kit.busy.value"
        @toggle="kit.toggle"
        @select-all="kit.selectAll"
        @reveal="kit.reveal"
        @remove="kit.removeSelected"
        @clear="kit.clearAll"
      />

      <RenamePanel
        v-if="kit.mode.value === 'rename'"
        v-model="kit.renameSettings"
        :plan="kit.renamePlan.value"
        :conflict-count="kit.conflictCount.value"
        :dirty-count="kit.dirtyRenameCount.value"
        :last-moves="kit.lastMoves.value"
        :busy="kit.busy.value"
        :rule-error="kit.renameRuleError.value"
        @rename="kit.renameSelected"
        @undo="kit.undoRename"
        @reset="kit.resetRenameSettings"
      />
      <HashPanel
        v-else-if="kit.mode.value === 'hash'"
        :model-value="kit.hashAlgorithm.value"
        @update:model-value="kit.hashAlgorithm.value = $event"
        :results="kit.hashResults.value"
        :selected-count="kit.selectedCount.value"
        :busy="kit.busy.value"
        @compute="kit.computeHashes"
        @copy="kit.copyHashes"
      />
      <DuplicatesPanel
        v-else
        :data="kit.duplicateData.value"
        :busy="kit.busy.value"
        :can-scan="kit.files.value.length > 0"
        @scan="kit.scanDuplicates"
        @reveal="kit.reveal"
        @copy="kit.copyText"
      />
    </div>

    <transition name="toast-fade">
      <div v-if="kit.notice.value" class="toast" :class="kit.noticeTone.value" role="status" aria-live="polite">
        {{ kit.notice.value }}
      </div>
    </transition>
  </div>
</template>

<style>
html,
body {
  overflow: hidden;
  background: transparent;
}

html[data-skin="acrylic"] .file-toolkit {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="liquid-glass"] .file-toolkit {
  background:
    var(--kt-lg-mesh, none),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="custom"] .file-toolkit {
  background: color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}
</style>

<style scoped>
.file-toolkit {
  position: relative;
  height: 100vh;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 12px 14px;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-bg);
}

.workspace-head {
  min-height: 44px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
}

.brand-mark {
  width: 38px;
  height: 38px;
  display: grid;
  flex: 0 0 38px;
  place-items: center;
  color: #fff;
  background:
    linear-gradient(145deg, rgba(255, 255, 255, 0.24), transparent 42%),
    linear-gradient(145deg, #0b7f74, #245ca6 58%, #473991);
  border-radius: 10px;
  box-shadow: 0 5px 16px rgba(27, 73, 114, 0.2);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 800;
  letter-spacing: 0.04em;
}

.head-copy {
  min-width: 0;
  flex: 1;
}

.title-line {
  display: flex;
  align-items: center;
  gap: 8px;
}

.title-line h1 {
  margin: 0;
  font-size: 16px;
  line-height: 1.2;
  letter-spacing: -0.02em;
}

.local-badge {
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.05em;
}

.busy-badge {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 1px 6px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.busy-badge i {
  width: 6px;
  height: 6px;
  background: currentColor;
  border-radius: 50%;
  animation: busy-pulse 0.9s ease-in-out infinite alternate;
}

.head-copy p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.head-actions {
  display: flex;
  gap: 6px;
}

.secondary-add,
.primary-add {
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.secondary-add {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.primary-add {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
  font-weight: 650;
}

.secondary-add:disabled,
.primary-add:disabled {
  cursor: default;
  opacity: 0.5;
}

.workspace-grid {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: clamp(174px, 10.875rem, 220px) clamp(272px, 17rem, 340px) minmax(0, 1fr);
  gap: 9px;
  overflow: hidden;
}

.mode-rail {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-side-bg);
  border: 1px solid var(--kt-side-border);
  border-radius: var(--kt-radius-lg);
}

.mode-brand {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 14px 10px 10px;
}

.mode-mark {
  width: 31px;
  height: 31px;
  display: grid;
  flex: 0 0 31px;
  place-items: center;
  color: #fff;
  background: #1a7775;
  border-radius: 8px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.mode-brand > div {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.mode-brand strong {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.06em;
}

.mode-brand span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.mode-list {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 5px 7px 10px;
}

.mode-list button {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.mode-list button:hover {
  background: var(--kt-surface-hover);
}

.mode-list button:disabled {
  cursor: default;
  opacity: 0.58;
}

.mode-list button:disabled:hover {
  background: transparent;
}

.mode-list button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.mode-badge {
  width: 31px;
  height: 27px;
  display: grid;
  flex: 0 0 31px;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 5px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.mode-list button.active .mode-badge {
  color: var(--kt-accent);
  background: var(--kt-surface);
  border-color: var(--kt-accent);
}

.mode-list button > span:last-child {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.mode-list strong {
  overflow: hidden;
  color: inherit;
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mode-list small {
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.scan-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0 8px;
  padding: 10px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.scan-card h3 {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.check-line {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.check-line input {
  accent-color: var(--kt-accent);
}

.filter-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.filter-field span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.filter-field input {
  width: 100%;
  min-width: 0;
  height: 27px;
  padding: 0 6px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.root-line {
  min-width: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.root-line > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.root-line button {
  min-width: 46px;
  flex: 0 0 auto;
  padding: 3px 7px;
  white-space: nowrap;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.root-line button:hover {
  color: var(--kt-accent);
}

.scan-warning {
  margin: 0;
  padding: 6px 7px;
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 34%, var(--kt-border));
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.scan-warning.muted {
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-color: var(--kt-border);
}

.rail-tip {
  margin: auto 10px 12px;
  padding: 9px;
  color: var(--kt-text-muted);
  background: color-mix(in srgb, var(--kt-accent-soft) 58%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.rail-tip strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
}

.rail-tip p {
  margin: 4px 0 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 18px;
  z-index: 30;
  max-width: min(460px, calc(100% - 40px));
  transform: translateX(-50%);
  padding: 6px 11px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-surface) 94%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.16);
  font-size: var(--kt-fs-sm);
  text-align: center;
  backdrop-filter: blur(10px);
  pointer-events: none;
}

.toast.ok {
  border-color: color-mix(in srgb, var(--kt-success, #268b62) 52%, var(--kt-border));
}

.toast.err {
  border-color: color-mix(in srgb, var(--kt-danger, #c93c3c) 58%, var(--kt-border));
}

.toast-fade-enter-active,
.toast-fade-leave-active {
  transition: opacity 0.14s ease;
}

.toast-fade-enter-from,
.toast-fade-leave-to {
  opacity: 0;
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes busy-pulse {
  from {
    opacity: 0.36;
  }
  to {
    opacity: 1;
  }
}


:global(html[data-screen-scale="high"] .mode-list small),
:global(html[data-screen-scale="high"] .mode-brand span),
:global(html[data-screen-scale="ultra"] .mode-list small),
:global(html[data-screen-scale="ultra"] .mode-brand span) {
  display: none;
}

:global(html[data-screen-scale="high"] .rail-tip),
:global(html[data-screen-scale="ultra"] .rail-tip) {
  display: none;
}

@media (max-width: 1040px) {
  .workspace-grid {
    grid-template-columns: clamp(132px, 8.25rem, 164px) clamp(218px, 13.625rem, 270px) minmax(0, 1fr);
  }

  .head-copy p,
  .mode-brand > div,
  .mode-list small,
  .rail-tip {
    display: none;
  }

  .mode-brand {
    justify-content: center;
    padding: 10px 6px 7px;
  }

  .mode-list {
    padding: 4px 5px 8px;
  }

  .mode-list button {
    gap: 5px;
    padding: 5px;
  }

  .mode-badge {
    width: 27px;
    flex-basis: 27px;
  }

  .mode-list strong {
    font-size: var(--kt-fs-xs);
  }

  .scan-card {
    margin: 0 6px;
    padding: 8px;
  }

  .root-line {
    gap: 5px;
  }
}

@media (max-height: 680px) {
  .file-toolkit {
    padding-top: 8px;
    padding-bottom: 8px;
    gap: 7px;
  }

  .workspace-head {
    min-height: 36px;
  }

  .brand-mark {
    width: 33px;
    height: 33px;
    flex-basis: 33px;
    font-size: var(--kt-fs-xs);
  }

}

@media (prefers-reduced-motion: reduce) {
  .busy-badge i,
  .toast-fade-enter-active,
  .toast-fade-leave-active {
    animation: none;
    transition: none;
  }
}
</style>
