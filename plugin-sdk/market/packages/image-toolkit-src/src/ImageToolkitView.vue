<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import ImagePreview from "./components/ImagePreview.vue";
import ImageQueue from "./components/ImageQueue.vue";
import ProcessSettings from "./components/ProcessSettings.vue";
import { useImageToolkit } from "./composables/useImageToolkit";
import { useImagePreviewMode } from "./composables/useImagePreviewMode";
import { formatBytes } from "./lib/image-utils";
import { takeQuickInputFiles } from "./lib/quick-input";

const win = getCurrentWindow();
const kit = useImageToolkit();
const fileInput = ref<HTMLInputElement | null>(null);
const previewView = useImagePreviewMode({
  settings: kit.settings,
  imageId: () => kit.selected.value?.id ?? "",
  hasResult: () => Boolean(kit.selectedDisplayResult.value),
});
const { mode: previewMode, spacePeeking } = previewView;
const dragActive = ref(false);
let dragDepth = 0;

const selectedName = computed(() => kit.selected.value?.name ?? "未选择图片");
const progressPercent = computed(() =>
  kit.progress.total ? Math.round((kit.progress.done / kit.progress.total) * 100) : 0,
);
const selectedChange = computed(() => {
  const item = kit.selected.value;
  const result = kit.selectedDisplayResult.value;
  if (!item || !result || kit.selectedDisplayIsStale.value) return null;
  return ((result.size - item.size) / item.size) * 100;
});
const footerStatus = computed(() => {
  if (kit.processing.value) return `正在处理 ${kit.progress.done}/${kit.progress.total}`;
  if (kit.errorCount.value) return `${kit.errorCount.value} 张处理失败`;
  if (kit.dirty.value && kit.doneCount.value) return "设置已修改，需要重新处理";
  if (kit.doneCount.value) return `已处理 ${kit.doneCount.value} 张 · ${formatBytes(kit.totalOutputSize.value)}`;
  if (kit.images.value.length) return `已导入 ${kit.images.value.length} 张 · 等待处理`;
  return kit.importing.value ? "正在导入图片" : "就绪";
});
const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (kit.errorCount.value) return "err";
  if (kit.doneCount.value && !kit.dirty.value) return "ok";
  return "muted";
});

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "图片工具箱",
    badge: "仅本机处理",
    footerItems: [
      { keys: ["Ctrl", "O"], label: "添加图片" },
      { keys: ["Ctrl", "Enter"], label: "处理全部" },
      { keys: ["Ctrl", "Shift", "Enter"], label: "处理选中" },
      { keys: ["Ctrl", "S"], label: "导出" },
      { keys: ["Del"], label: "移除" },
      { keys: ["Ctrl", "A"], label: "全选" },
      { keys: ["Space"], label: "长按看原图" },
    ],
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

watch(
  [kit.images, kit.processing, kit.progress, kit.dirty, kit.errorCount, kit.doneCount],
  () => {
    syncChrome();
  },
  { deep: true, immediate: true, flush: "post" },
);

function closeWindow() {
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => {});
}

function openFilePicker() {
  if (!kit.canAdd.value) return;
  fileInput.value?.click();
}

function onFileInput(event: Event) {
  const input = event.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  input.value = "";
  if (files.length) void kit.addFiles(files);
}

function onDrop(event: DragEvent) {
  const handledByChild = event.defaultPrevented;
  event.preventDefault();
  dragDepth = 0;
  dragActive.value = false;
  if (handledByChild) return;
  const files = Array.from(event.dataTransfer?.files ?? []);
  if (files.length) void kit.addFiles(files);
}

function onDragEnter(event: DragEvent) {
  if (!kit.canAdd.value || !event.dataTransfer?.types.includes("Files")) return;
  event.preventDefault();
  dragDepth += 1;
  dragActive.value = true;
}

function onDragLeave(event: DragEvent) {
  event.preventDefault();
  dragDepth = Math.max(0, dragDepth - 1);
  if (!dragDepth) dragActive.value = false;
}

function onPaste(event: ClipboardEvent) {
  const items = Array.from(event.clipboardData?.items ?? []);
  const files = items
    .filter((item) => item.kind === "file" && item.type.startsWith("image/"))
    .map((item) => item.getAsFile())
    .filter((file): file is File => Boolean(file));
  if (files.length) {
    event.preventDefault();
    void kit.addFiles(files);
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.code === "Space") {
    const target = event.target as HTMLElement | null;
    if (
      target?.closest("input, textarea, select, button, [contenteditable='true']")
    ) {
      return;
    }
    if (!event.repeat && !previewView.beginPeek()) return;
    if (event.repeat && !spacePeeking.value) return;
    event.preventDefault();
    return;
  }
  const command = event.ctrlKey || event.metaKey;
  if (command && event.key.toLocaleLowerCase() === "o") {
    event.preventDefault();
    openFilePicker();
  } else if (command && event.key === "Enter") {
    event.preventDefault();
    void kit.processImages(event.shiftKey ? "selected" : "all");
  } else if (command && event.key.toLocaleLowerCase() === "s") {
    event.preventDefault();
    void kit.exportSelected();
  } else if (command && event.key.toLocaleLowerCase() === "a") {
    const target = event.target as HTMLElement | null;
    if (target?.matches("input, textarea, select")) return;
    event.preventDefault();
    kit.selectAll(true);
  } else if (event.key === "Delete" || event.key === "Backspace") {
    const target = event.target as HTMLElement | null;
    if (target?.matches("input, textarea, select")) return;
    if (kit.selected.value) {
      event.preventDefault();
      kit.removeImage(kit.selected.value.id);
    }
  } else if (event.key === "Escape") {
    closeWindow();
  }
}

function onKeyup(event: KeyboardEvent) {
  if (event.code === "Space" && spacePeeking.value) {
    event.preventDefault();
    previewView.endPeek();
  }
}

function resetSpacePeek() {
  previewView.endPeek();
}

function chooseResultMode(mode: "before" | "result") {
  previewView.chooseMode(mode);
}

function toggleCompare() {
  previewView.toggleCompare();
}

function finishCropEdit() {
  previewView.finishCrop();
}

function usePreset(featureId: string) {
  previewView.applyPreset(() => kit.applyActionPreset(featureId));
}

function resetSettings() {
  kit.resetSettings();
}

async function importQuickInput(id: string) {
  try {
    const files = await takeQuickInputFiles(id);
    if (!files.length) {
      kit.showNotice("快捷面板中没有可导入的图片", "err");
      return;
    }
    await kit.addFiles(files);
  } catch (error) {
    kit.showNotice(`读取快捷面板图片失败：${String(error)}`, "err", 5000);
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("keyup", onKeyup);
  window.addEventListener("blur", resetSpacePeek);
  window.addEventListener("paste", onPaste);
  syncChrome();
  void kit.hydrateSettings().then(() => {
    // 动作通道会补发窗口打开时到达的 action，必须等设置恢复后再应用预设。
    window.KitovaAction?.onRun((featureId) => usePreset(featureId));
    window.KitovaFeature?.onOpen((featureId) => {
      if (featureId === "workspace") syncChrome();
    });
    window.KitovaQuickInput?.onAvailable((input) => importQuickInput(input.id));
    syncChrome();
  });
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("keyup", onKeyup);
  window.removeEventListener("blur", resetSpacePeek);
  window.removeEventListener("paste", onPaste);
});
</script>

<template>
  <div
    class="image-toolkit"
    @dragenter="onDragEnter"
    @dragover.prevent
    @dragleave="onDragLeave"
    @drop="onDrop"
  >
    <input
      ref="fileInput"
      class="hidden-input"
      type="file"
      :accept="kit.accept"
      multiple
      :disabled="!kit.canAdd.value"
      @change="onFileInput"
    />

    <header class="workspace-head" aria-label="图片处理快捷操作">
      <div class="head-copy">
        <strong>批量图片处理</strong>
        <p>图片仅在本机处理，不读取云端或上传文件</p>
      </div>
      <div class="head-actions">
        <button class="quick-action" type="button" @click="usePreset('convert-images')">
          转 WebP
        </button>
        <button class="primary-add" type="button" :disabled="!kit.canAdd.value" @click="openFilePicker">
          <span aria-hidden="true">＋</span>
          {{ kit.importing.value ? "导入中" : kit.processing.value ? "处理中" : "添加图片" }}
        </button>
      </div>
    </header>

    <div class="workspace-grid">
      <ImageQueue
        :images="kit.images.value"
        :selected-id="kit.selectedId.value"
        :importing="kit.importing.value"
        :locked="kit.queueLocked.value"
        :accept="kit.accept"
        @add="kit.addFiles"
        @select="kit.selectImage"
        @toggle="kit.toggleSelected"
        @remove="kit.removeImage"
        @clear="kit.clearAll"
      />

      <section class="preview-panel" aria-label="图片预览">
        <header class="preview-head">
          <div class="preview-title">
            <strong :title="selectedName">{{ selectedName }}</strong>
            <span v-if="kit.selected.value">
              {{ kit.selected.value.width }} × {{ kit.selected.value.height }} ·
              {{ formatBytes(kit.selected.value.size) }}
            </span>
            <span v-else>导入图片后可查看处理结果</span>
          </div>
          <span v-if="spacePeeking" class="peek-pill">正在查看原图</span>
          <div class="preview-mode-tools">
            <div class="preview-switch" role="group" aria-label="原图与结果">
              <button
                id="preview-tab-before"
                type="button"
                :aria-pressed="previewMode === 'before'"
                aria-controls="preview-content"
                :class="{ active: previewMode === 'before' }"
                title="查看原图；在结果或对比中可按住 Space 临时查看"
                @click="chooseResultMode('before')"
              >
                原图
              </button>
              <button
                id="preview-tab-result"
                type="button"
                :aria-pressed="previewMode === 'result'"
                aria-controls="preview-content"
                :class="{ active: previewMode === 'result' }"
                :disabled="!kit.selectedDisplayResult.value"
                @click="chooseResultMode('result')"
              >
                结果
              </button>
            </div>
            <button
              class="compare-button"
              :class="{ active: previewMode === 'split' }"
              type="button"
              :aria-pressed="previewMode === 'split'"
              aria-controls="preview-content"
              :disabled="!kit.selectedDisplayResult.value"
              title="切换滑动对比"
              @click="toggleCompare"
            >
              <svg class="compare-icon" viewBox="0 0 16 16" aria-hidden="true">
                <rect x="1.5" y="2.5" width="13" height="11" rx="1.5" />
                <path d="M8 2.5v11M4.5 5.5h1.5M10 8.5h1.5" />
              </svg>
              对比
            </button>
          </div>
        </header>

        <div
          id="preview-content"
          class="preview-content"
          role="region"
          aria-label="图片预览画布"
          tabindex="0"
        >
          <ImagePreview
            :image="kit.selected.value"
            :mode="previewMode"
            :crop-enabled="kit.settings.cropEnabled"
            :crop="kit.settings.crop"
            :display-result="kit.selectedDisplayResult.value"
            :show-original="spacePeeking"
            @update:crop="kit.updateCrop"
            @crop-start="previewView.beginCropEdit"
            @crop-commit="finishCropEdit"
          />
        </div>

        <footer class="preview-foot">
          <template v-if="kit.selectedDisplayResult.value">
            <template v-if="kit.selectedDisplayIsLivePreview.value">
              <span class="live-pill">
                {{ kit.livePreviewing.value ? "实时预览更新中" : "实时预览" }}
              </span>
              <span class="foot-separator" />
              <span>
                {{ kit.selectedDisplayResult.value.width }} ×
                {{ kit.selectedDisplayResult.value.height }}
              </span>
              <span class="preview-tip">最终尺寸与体积以手动处理结果为准</span>
            </template>
            <template v-else>
              <span>
                {{ formatBytes(kit.selected.value?.size ?? 0) }} →
                {{ formatBytes(kit.selectedDisplayResult.value.size) }}
              </span>
              <span
                class="change-pill"
                :class="{ down: (selectedChange ?? 0) < 0, up: (selectedChange ?? 0) > 0 }"
              >
                {{ (selectedChange ?? 0) > 0 ? "+" : "" }}{{ (selectedChange ?? 0).toFixed(1) }}%
              </span>
              <span class="foot-separator" />
              <span>
                {{ kit.selectedDisplayResult.value.width }} ×
                {{ kit.selectedDisplayResult.value.height }}
              </span>
              <span
                v-if="kit.selectedDisplayIsStale.value"
                class="stale-result-pill"
              >
                旧结果待更新
              </span>
              <span
                class="result-name"
                :title="kit.selectedDisplayResult.value.name"
              >
                {{ kit.selectedDisplayResult.value.name }}
              </span>
            </template>
          </template>
          <span v-else class="preview-tip">
            {{
              kit.livePreviewing.value
                ? "实时预览生成中…"
                : kit.settings.cropEnabled
                  ? "左侧原图区域可直接拖拽裁剪"
                  : "修改设置后将自动生成实时预览"
            }}
          </span>
        </footer>
      </section>

      <ProcessSettings
        v-model="kit.settings"
        :quality-enabled="kit.qualityEnabled.value"
        @crop-aspect="kit.chooseCropAspect"
        @reset-crop="kit.resetCrop"
        @reset-settings="resetSettings"
      />
    </div>

    <footer class="action-bar">
      <div class="selection-area">
        <label class="select-all">
          <input
            type="checkbox"
            :checked="kit.images.value.length > 0 && kit.selectedCount.value === kit.images.value.length"
            :indeterminate.prop="kit.selectedCount.value > 0 && kit.selectedCount.value < kit.images.value.length"
            :disabled="!kit.images.value.length"
            @change="kit.selectAll(($event.target as HTMLInputElement).checked)"
          />
          已选 {{ kit.selectedCount.value }} / {{ kit.images.value.length }}
        </label>
        <span class="foot-separator" />
        <span>原图 {{ formatBytes(kit.totalInputSize.value) }}</span>
        <span>输出 {{ formatBytes(kit.totalOutputSize.value) }}</span>
        <span v-if="kit.doneCount.value" class="total-change" :class="{ down: kit.resultChange.value < 0 }">
          {{ kit.resultChange.value > 0 ? "+" : "" }}{{ kit.resultChange.value.toFixed(1) }}%
        </span>
        <span v-if="kit.dirty.value && kit.doneCount.value" class="stale-hint">设置已修改</span>
      </div>

      <div class="action-buttons">
        <div v-if="kit.processing.value" class="progress-box" aria-live="polite">
          <span class="progress-track"><span :style="{ width: progressPercent + '%' }" /></span>
          <b>{{ kit.progress.done }}/{{ kit.progress.total }}</b>
        </div>
        <button
          class="btn ghost"
          type="button"
          :disabled="!kit.canProcess.value || !kit.selectedCount.value"
          @click="kit.processImages('selected')"
        >
          处理选中
        </button>
        <button
          class="btn primary"
          type="button"
          :disabled="!kit.canProcess.value"
          @click="kit.processImages('all')"
        >
          {{ kit.processing.value ? "正在处理" : "处理全部" }}
        </button>
        <button
          class="btn export"
          type="button"
          :disabled="!kit.canExport.value"
          @click="kit.exportSelected"
        >
          导出 {{ kit.selectedResults.value.length || "" }}
        </button>
      </div>
    </footer>

    <transition name="drop-fade">
      <div v-if="dragActive" class="drop-overlay" aria-hidden="true">
        <div>
          <span>＋</span>
          <strong>释放即可添加图片</strong>
          <p>图片只在本机处理</p>
        </div>
      </div>
    </transition>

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

html[data-skin="acrylic"] .image-toolkit {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="liquid-glass"] .image-toolkit {
  background:
    var(--kt-lg-mesh, none),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="custom"] .image-toolkit {
  background: color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}
</style>

<style scoped>
.image-toolkit {
  position: relative;
  height: 100vh;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 14px;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-bg);
}

.hidden-input {
  position: fixed;
  left: -9999px;
  width: 1px;
  height: 1px;
  opacity: 0;
}

.workspace-head {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 11px;
  min-height: 42px;
}

.head-copy {
  min-width: 0;
  flex: 1;
}

.head-copy strong {
  display: block;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  line-height: 1.25;
}

.head-copy p {
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

.quick-action,
.primary-add {
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.quick-action {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.quick-action:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.primary-add {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: #fff;
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
  font-weight: 650;
}

.primary-add:hover {
  filter: brightness(1.06);
}

.primary-add:disabled {
  cursor: default;
  opacity: 0.55;
}

.workspace-grid {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns:
    clamp(
      calc(222px * var(--kt-screen-scale, 1)),
      13.875rem,
      calc(274px * var(--kt-screen-scale, 1))
    )
    minmax(0, 1fr)
    clamp(
      calc(286px * var(--kt-screen-scale, 1)),
      17.875rem,
      calc(354px * var(--kt-screen-scale, 1))
    );
  gap: 10px;
  overflow: hidden;
}

.preview-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.preview-head {
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--kt-border);
}

.preview-title {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.preview-title strong,
.preview-title span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-title strong {
  font-size: var(--kt-fs-sm);
}

.preview-title span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}

.peek-pill {
  flex: 0 0 auto;
  padding: 2px 6px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid color-mix(in srgb, var(--kt-accent) 30%, var(--kt-border));
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.preview-mode-tools {
  display: flex;
  align-items: center;
  gap: 6px;
}

.preview-switch {
  display: flex;
  gap: 2px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.preview-switch button {
  height: 30px;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 4px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.preview-switch button.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  font-weight: 650;
}

.preview-switch button:disabled {
  cursor: default;
  opacity: 0.38;
}

.compare-button {
  height: 34px;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 0 9px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.compare-button:hover:not(:disabled) {
  color: var(--kt-text);
  border-color: var(--kt-border-strong);
}

.compare-button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 48%, var(--kt-border));
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  font-weight: 650;
}

.compare-button:disabled {
  cursor: default;
  opacity: 0.38;
}

.compare-icon {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-linejoin: round;
  stroke-width: 1.25;
}

.preview-foot {
  min-height: 33px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  overflow: hidden;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.preview-content {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
}

.preview-content:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.change-pill {
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-radius: 999px;
}

.live-pill,
.stale-result-pill {
  padding: 1px 6px;
  border-radius: 999px;
  font-weight: 600;
}

.live-pill {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.stale-result-pill {
  color: var(--kt-warning, #9a6b12);
  background: color-mix(in srgb, var(--kt-warning, #d39718) 12%, transparent);
}

.change-pill.down,
.total-change.down {
  color: var(--kt-success, #268b62);
}

.change-pill.up {
  color: var(--kt-danger, #c93c3c);
}

.foot-separator {
  width: 1px;
  height: 12px;
  background: var(--kt-border);
}

.result-name {
  min-width: 0;
  margin-left: auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-tip {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  text-overflow: ellipsis;
}

.action-bar {
  min-height: 46px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 7px 9px 7px 12px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.selection-area {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 9px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.select-all {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-dim);
  cursor: pointer;
}

.select-all input {
  accent-color: var(--kt-accent);
}

.total-change {
  font-family: var(--kt-font-mono);
}

.stale-hint {
  padding: 1px 5px;
  color: var(--kt-warning, #9a6b12);
  background: color-mix(in srgb, var(--kt-warning, #d39718) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--kt-warning, #d39718) 30%, var(--kt-border));
  border-radius: 999px;
}

.action-buttons {
  display: flex;
  align-items: center;
  gap: 6px;
}

.btn {
  height: 30px;
  padding: 0 11px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.btn.ghost {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.btn.ghost:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.btn.primary {
  color: #fff;
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
}

.btn.export {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 35%, var(--kt-border));
}

.btn:disabled {
  cursor: default;
  opacity: 0.45;
}

.progress-box {
  display: flex;
  align-items: center;
  gap: 5px;
}

.progress-track {
  width: 66px;
  height: 4px;
  overflow: hidden;
  background: var(--kt-surface-2);
  border-radius: 999px;
}

.progress-track span {
  height: 100%;
  display: block;
  background: var(--kt-accent);
  transition: width 0.16s ease;
}

.progress-box b {
  width: 28px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 500;
}

.drop-overlay {
  position: absolute;
  inset: 8px;
  z-index: 20;
  display: grid;
  place-items: center;
  background: color-mix(in srgb, var(--kt-bg) 76%, transparent);
  border: 2px dashed var(--kt-accent);
  border-radius: calc(var(--kt-radius-lg) + 3px);
  backdrop-filter: blur(8px);
  pointer-events: none;
}

.drop-overlay > div {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  color: var(--kt-accent);
}

.drop-overlay span {
  width: 54px;
  height: 54px;
  display: grid;
  place-items: center;
  background: var(--kt-accent-soft);
  border-radius: 16px;
  font-size: 28px;
}

.drop-overlay strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
}

.drop-overlay p {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 66px;
  z-index: 30;
  max-width: min(520px, calc(100% - 40px));
  transform: translateX(-50%);
  padding: 7px 12px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-surface) 94%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.16);
  font-size: var(--kt-fs-sm);
  text-align: center;
  backdrop-filter: blur(10px);
}

.toast.ok {
  border-color: color-mix(in srgb, var(--kt-success, #268b62) 52%, var(--kt-border));
}

.toast.err {
  border-color: color-mix(in srgb, var(--kt-danger, #c93c3c) 58%, var(--kt-border));
}

.toast-fade-enter-active,
.toast-fade-leave-active,
.drop-fade-enter-active,
.drop-fade-leave-active {
  transition: opacity 0.14s ease;
}

.toast-fade-enter-from,
.toast-fade-leave-to,
.drop-fade-enter-from,
.drop-fade-leave-to {
  opacity: 0;
}

button:focus-visible,
label:focus-within {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1040px) {
  .workspace-grid {
    grid-template-columns:
      clamp(
        calc(204px * var(--kt-screen-scale, 1)),
        12.75rem,
        calc(248px * var(--kt-screen-scale, 1))
      )
      minmax(0, 1fr)
      clamp(
        calc(266px * var(--kt-screen-scale, 1)),
        16.625rem,
        calc(326px * var(--kt-screen-scale, 1))
      );
  }

  .quick-action {
    display: none;
  }
}

@media (max-height: 680px) {
  .image-toolkit {
    padding-top: 9px;
    padding-bottom: 9px;
    gap: 8px;
  }

  .workspace-head {
    min-height: 38px;
  }

  .action-bar {
    min-height: 42px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .toast-fade-enter-active,
  .toast-fade-leave-active,
  .drop-fade-enter-active,
  .drop-fade-leave-active,
  .progress-track span {
    transition: none;
  }
}
</style>
