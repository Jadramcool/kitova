<script setup lang="ts">
import { ref, watch } from "vue";
import type { ImageAsset } from "../types";
import { formatBytes } from "../lib/image-utils";

const props = defineProps<{
  images: ImageAsset[];
  selectedId: string;
  importing: boolean;
  locked: boolean;
  accept: string;
}>();
const confirmingClear = ref(false);

const emit = defineEmits<{
  add: [files: File[]];
  select: [id: string];
  toggle: [id: string];
  remove: [id: string];
  clear: [];
}>();

function takeFiles(event: Event) {
  const input = event.target as HTMLInputElement;
  if (input.files?.length) emit("add", Array.from(input.files));
  input.value = "";
}

function onDrop(event: DragEvent) {
  event.preventDefault();
  const files = Array.from(event.dataTransfer?.files ?? []);
  if (files.length) emit("add", files);
}

watch(
  () => [props.locked, props.images.length] as const,
  ([locked, count]) => {
    if (locked || !count) confirmingClear.value = false;
  },
);
</script>

<template>
  <aside class="queue-panel" aria-label="图片队列">
    <header class="panel-head">
      <div>
        <strong>图片队列</strong>
        <span>{{ images.length }} 张</span>
      </div>
      <label class="add-button" :class="{ disabled: locked }">
        <span aria-hidden="true">＋</span>
        <span>{{ importing ? "导入中" : locked ? "处理中" : "添加" }}</span>
        <input
          type="file"
          :accept="accept"
          multiple
          :disabled="locked"
          aria-label="添加图片"
          @change="takeFiles"
        />
      </label>
    </header>

    <div
      class="queue-body"
      :class="{ empty: !images.length, dragging: false }"
      :aria-busy="locked"
      @dragenter.prevent
      @dragover.prevent
      @drop="onDrop"
    >
      <div v-if="!images.length" class="queue-empty">
        <span class="empty-mark" aria-hidden="true">IMG</span>
        <strong>拖入图片开始</strong>
        <p>支持 PNG、JPEG、WebP、GIF、BMP、SVG</p>
        <label class="empty-add">
          选择图片
          <input
            type="file"
            :accept="accept"
            multiple
          :disabled="locked"
            @change="takeFiles"
          />
        </label>
        <small>图片只在本机处理，不会上传</small>
      </div>

      <div v-else class="image-list">
        <article
          v-for="image in images"
          :key="image.id"
          class="image-row"
          :class="{ active: image.id === selectedId, error: image.status === 'error' }"
        >
          <label class="select-hit">
            <input
              class="select-box"
              type="checkbox"
              :checked="image.selected"
              :aria-label="`选择 ${image.name}`"
              @change="emit('toggle', image.id)"
            />
          </label>
          <button class="image-main" type="button" @click="emit('select', image.id)">
            <span class="thumb">
              <img :src="image.previewUrl" alt="" loading="lazy" />
              <span v-if="image.status === 'processing'" class="thumb-state pulse">处理中</span>
              <span v-else-if="image.status === 'done'" class="thumb-state ok">已完成</span>
              <span v-else-if="image.status === 'error'" class="thumb-state err">失败</span>
            </span>
            <span class="image-copy">
              <strong :title="image.name">{{ image.name }}</strong>
              <span>{{ image.width }} × {{ image.height }} · {{ formatBytes(image.size) }}</span>
              <span v-if="image.result" class="result-hint">
                → {{ image.result.width }} × {{ image.result.height }} ·
                {{ formatBytes(image.result.size) }}
              </span>
              <span v-else-if="image.error" class="error-hint" :title="image.error">
                {{ image.error }}
              </span>
              <span v-else class="muted-hint">等待处理</span>
            </span>
          </button>
          <button
            class="remove-button"
            type="button"
            :aria-label="`移除 ${image.name}`"
            title="移除"
            :disabled="locked"
            @click="emit('remove', image.id)"
          >
            ×
          </button>
        </article>
      </div>
    </div>

    <footer v-if="images.length" class="queue-foot">
      <span v-if="!confirmingClear">队列最多 100 张</span>
      <div v-if="confirmingClear" class="clear-confirm" role="alert">
        <span>清空全部图片和结果？</span>
        <button
          class="danger"
          type="button"
          :disabled="locked"
          @click="confirmingClear = false; emit('clear')"
        >
          确认清空
        </button>
        <button type="button" :disabled="locked" @click="confirmingClear = false">
          取消
        </button>
      </div>
      <button
        v-else
        type="button"
        :disabled="locked"
        @click="confirmingClear = true"
      >
        清空队列
      </button>
    </footer>
  </aside>
</template>

<style scoped>
.queue-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-side-bg);
  border: 1px solid var(--kt-side-border);
  border-radius: var(--kt-radius-lg);
}

.panel-head {
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--kt-border);
}

.panel-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 7px;
}

.panel-head strong {
  font-size: var(--kt-fs-sm);
}

.panel-head span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.add-button,
.empty-add {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 5px 9px;
  min-height: 30px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.add-button.disabled {
  cursor: default;
  opacity: 0.55;
}

.add-button input,
.empty-add input {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  opacity: 0;
  pointer-events: none;
}

.queue-body {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 9px;
}

.queue-body.empty {
  display: grid;
  place-items: center;
  padding: 16px;
}

.queue-empty {
  max-width: 210px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 9px;
  text-align: center;
}

.empty-mark {
  width: 62px;
  height: 50px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed color-mix(in srgb, var(--kt-accent) 60%, var(--kt-border));
  border-radius: 12px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  letter-spacing: 0.08em;
}

.queue-empty strong {
  font-size: var(--kt-fs-sm);
}

.queue-empty p,
.queue-empty small {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.image-list {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.image-row {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 5px;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
}

.image-row:hover {
  background: var(--kt-surface-hover);
}

.image-row.active {
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.image-row.error {
  border-color: color-mix(in srgb, var(--kt-danger, #c93c3c) 55%, var(--kt-border));
}

.select-hit {
  width: 28px;
  height: 28px;
  flex: 0 0 28px;
  display: grid;
  place-items: center;
  cursor: pointer;
}

.select-box {
  width: 16px;
  height: 16px;
  margin: 0;
  accent-color: var(--kt-accent);
}

.image-main {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0;
  color: inherit;
  text-align: left;
  background: transparent;
  border: 0;
  cursor: pointer;
}

.thumb {
  position: relative;
  width: 46px;
  height: 42px;
  flex: 0 0 46px;
  overflow: hidden;
  background:
    linear-gradient(45deg, var(--kt-surface-2) 25%, transparent 25%),
    linear-gradient(-45deg, var(--kt-surface-2) 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, var(--kt-surface-2) 75%),
    linear-gradient(-45deg, transparent 75%, var(--kt-surface-2) 75%);
  background-position:
    0 0,
    0 5px,
    5px -5px,
    -5px 0;
  background-size: 10px 10px;
  border: 1px solid var(--kt-border);
  border-radius: 7px;
}

.thumb img {
  width: 100%;
  height: 100%;
  display: block;
  object-fit: cover;
}

.thumb-state {
  position: absolute;
  right: 2px;
  bottom: 2px;
  white-space: nowrap;
  padding: 1px 3px;
  color: #fff;
  background: rgba(20, 24, 30, 0.78);
  border-radius: 3px;
  font-size: var(--kt-fs-xs);
}

.thumb-state.ok {
  background: rgba(24, 122, 75, 0.88);
}

.thumb-state.err {
  background: rgba(176, 43, 43, 0.9);
}

.thumb-state.pulse {
  animation: pulse 1.2s ease-in-out infinite;
}

.image-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.image-copy strong,
.image-copy span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.image-copy strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.image-copy span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}

.image-copy .result-hint {
  color: var(--kt-success, #268b62);
}

.image-copy .error-hint {
  color: var(--kt-danger, #c93c3c);
}

.remove-button {
  width: 28px;
  height: 28px;
  flex: 0 0 28px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 5px;
  cursor: pointer;
  opacity: 0;
}

.image-row:hover .remove-button,
.remove-button:focus-visible {
  opacity: 1;
}

.remove-button:hover {
  color: var(--kt-danger, #c93c3c);
  background: var(--kt-surface-2);
}

.remove-button:disabled,
.queue-foot button:disabled {
  cursor: default;
  opacity: 0.35;
}

.queue-foot {
  min-height: 32px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 10px 0 14px;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.queue-foot button {
  min-height: 28px;
  padding: 3px 5px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.queue-foot button:hover {
  color: var(--kt-danger, #c93c3c);
}

.clear-confirm {
  min-width: 0;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 3px;
}

.clear-confirm span {
  overflow: hidden;
  color: var(--kt-text-dim);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.clear-confirm .danger {
  color: var(--kt-danger, #c93c3c);
  font-weight: 600;
}

button:focus-visible,
.add-button:focus-within,
.empty-add:focus-within {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes pulse {
  50% {
    opacity: 0.45;
  }
}

@media (max-width: 1040px) {
  .queue-foot > span {
    display: none;
  }

  .queue-foot {
    justify-content: flex-end;
  }
}

@media (prefers-reduced-motion: reduce) {
  .thumb-state.pulse {
    animation: none;
  }
}
</style>
