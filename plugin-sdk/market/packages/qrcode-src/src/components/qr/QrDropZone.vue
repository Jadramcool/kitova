<script setup lang="ts">
import { ref } from "vue";

/**
 * 识别页的输入区：选择、拖拽或粘贴单张图片。
 *
 * 本组件只负责「拿到图片」——不解码、不碰宿主命令：
 * - 「选择图片」按钮交给父组件（优先原生 `qr_pick_images`，失败退回这里的 `<input>`）；
 * - HTML5 拖拽 / `<input>` 的 File 由这里收集，`emit("files")` 交给父组件；
 * - Ctrl+V 粘贴在窗口级处理（`QrView`），因为焦点可能不在这个框里。
 */

const props = defineProps<{
  /** 解码中：按钮禁用、拖拽区压暗 */
  busy: boolean;
}>();

const emit = defineEmits<{
  pick: [];
  files: [files: File[]];
  error: [message: string];
}>();

const dragging = ref(false);
const fileInput = ref<HTMLInputElement | null>(null);

/** 供父组件在「原生选择器不可用」时退回浏览器文件框 */
function openFileDialog() {
  fileInput.value?.click();
}

defineExpose({ openFileDialog });

function onPick() {
  if (props.busy) return;
  emit("pick");
}

function onInputChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  input.value = "";
  if (files.length) emit("files", files);
}

function onDrop(event: DragEvent) {
  dragging.value = false;
  if (props.busy) return;
  const files = Array.from(event.dataTransfer?.files ?? []);
  const images = files.filter((file) => file.type.startsWith("image/"));
  if (images.length === 0) {
    if (files.length > 0) emit("error", "拖入的不是图片文件；支持 PNG / JPG / WebP / BMP / GIF");
    return;
  }
  emit("files", images);
}

function onDragOver(event: DragEvent) {
  event.preventDefault();
  if (!props.busy) dragging.value = true;
}

function onDragLeave() {
  dragging.value = false;
}
</script>

<template>
  <div class="dropzone-wrap">
    <div
      class="dropzone"
      :class="{ dragging, busy }"
      role="button"
      tabindex="0"
      aria-label="选择、拖入或粘贴二维码图片"
      @click="onPick"
      @keydown.enter.prevent="onPick"
      @keydown.space.prevent="onPick"
      @dragenter.prevent="onDragOver"
      @dragover="onDragOver"
      @dragleave="onDragLeave"
      @drop.prevent="onDrop"
    >
      <span class="drop-ico" aria-hidden="true">&#xed14;</span>
      <p class="drop-title">{{ busy ? "正在识别…" : "把图片拖到这里" }}</p>
      <p class="drop-sub">或 <span class="kbd">Ctrl</span> + <span class="kbd">V</span> 粘贴截图</p>
      <button class="btn" type="button" :disabled="busy" @click.stop="onPick">选择图片</button>
      <p class="drop-hint">支持 PNG / JPG / WebP / BMP / GIF；单张 ≤20MB、≤50MP</p>

      <input
        ref="fileInput"
        class="sr-only"
        type="file"
        accept="image/png,image/jpeg,image/webp,image/bmp,image/gif"
        multiple
        aria-hidden="true"
        tabindex="-1"
        @change="onInputChange"
      />
    </div>

    <!-- 失败原因前置（设计文档的「解码 FAQ 前置」）：识别失败时用户先看这里 -->
    <details class="faq">
      <summary>为什么识别失败？</summary>
      <ul class="faq-list">
        <li><b>没找到二维码</b>：确认图片清晰、码完整，四周留白至少 4 个模块。</li>
        <li><b>检测到码但解不出</b>：可能被遮挡、变形或对比度太低；换原图试试。</li>
        <li><b>图片太小</b>：短边小于 64px 时模块糊在一起，放大原图再试。</li>
        <li><b>图片太大</b>：超过 50MP 或 20MB 会被拒绝，先裁剪或压缩。</li>
        <li>活码解出来是短链 —— 本工具只显示码里的内容，不会联网展开。</li>
      </ul>
    </details>
  </div>
</template>

<style scoped>
.dropzone-wrap {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  min-width: 0;
}
.dropzone {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-2);
  min-height: 300px;
  padding: var(--kt-space-6) var(--kt-space-5);
  text-align: center;
  background: var(--kt-surface);
  border: 1px dashed var(--kt-border-strong);
  border-radius: var(--kt-radius-lg);
  cursor: pointer;
  transition:
    border-color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}
.dropzone:hover {
  border-color: var(--kt-accent);
}
.dropzone:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.dropzone.dragging {
  border-color: var(--kt-accent);
  border-style: solid;
  background: var(--kt-accent-soft);
}
.dropzone.busy {
  opacity: 0.7;
  cursor: default;
}
.drop-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-xl);
  line-height: 1;
  color: var(--kt-text-muted);
}
.drop-title {
  font-size: var(--kt-fs-lg);
  font-weight: 600;
  color: var(--kt-text);
}
.drop-sub {
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
}
.drop-hint {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  border: 0;
}

.faq {
  padding: var(--kt-space-2) var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.faq summary {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  color: var(--kt-text-dim);
  cursor: pointer;
  user-select: none;
}
.faq summary:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.faq-list {
  list-style: none;
  margin: var(--kt-space-2) 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
  color: var(--kt-text-muted);
}
.faq-list b {
  color: var(--kt-text-dim);
}
</style>
