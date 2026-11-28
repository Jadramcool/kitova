<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { CropRect, ImageAsset, ProcessedImage } from "../types";

const props = defineProps<{
  image: ImageAsset | null;
  mode: "before" | "split" | "result";
  cropEnabled: boolean;
  crop: CropRect;
  displayResult?: ProcessedImage | null;
  showOriginal?: boolean;
}>();

const emit = defineEmits<{
  "update:crop": [crop: CropRect];
  "crop-start": [];
  "crop-commit": [];
}>();

const stage = ref<HTMLElement | null>(null);
const box = ref({ left: 0, top: 0, width: 0, height: 0 });
const stageSize = ref({ width: 0, height: 0 });
type ZoomPreset = "fit" | 0.5 | 1 | 2;
const MIN_ZOOM = 0.1;
const MAX_ZOOM = 8;
const WHEEL_ZOOM_SENSITIVITY = 0.0015;
const zoomOptions: { id: ZoomPreset; label: string }[] = [
  { id: "fit", label: "适合" },
  { id: 0.5, label: "50%" },
  { id: 1, label: "100%" },
  { id: 2, label: "200%" },
];
const zoomMode = ref<ZoomPreset | number>("fit");
const appliedScale = ref(1);
const pan = ref({ x: 0, y: 0 });
const splitPercent = ref(50);
let observer: ResizeObserver | null = null;
let drawing = false;
let start = { x: 0, y: 0 };
let panning = false;
let panStart = { x: 0, y: 0 };
let panOrigin = { x: 0, y: 0 };
let splitting = false;

const effectiveMode = computed<"before" | "split" | "result">(() => {
  if (props.showOriginal) return "before";
  if (props.mode === "split" && !props.displayResult) return "before";
  if (props.mode === "result" && !props.displayResult) return "before";
  return props.mode;
});
const originalUrl = computed(() => props.image?.previewUrl ?? "");
const resultUrl = computed(
  () => props.displayResult?.url ?? props.image?.previewUrl ?? "",
);
const previewUrl = computed(() => {
  if (effectiveMode.value === "before") return originalUrl.value;
  return resultUrl.value;
});
const previewWidth = computed(() =>
  effectiveMode.value !== "before" && props.displayResult
    ? props.displayResult.width
    : (props.image?.width ?? 0),
);
const previewHeight = computed(() =>
  effectiveMode.value !== "before" && props.displayResult
    ? props.displayResult.height
    : (props.image?.height ?? 0),
);
const zoomReadout = computed(() => {
  if (!props.image) return "";
  const percentage = `${Math.round(appliedScale.value * 100)}%`;
  return zoomMode.value === "fit" ? `适合 · ${percentage}` : percentage;
});
const canPan = computed(
  () =>
    box.value.width > stageSize.value.width + 0.5 ||
    box.value.height > stageSize.value.height + 0.5,
);
const compareStyle = computed(() => {
  const splitX = (stageSize.value.width * splitPercent.value) / 100;
  const visibleWidth = Math.min(
    box.value.width,
    Math.max(0, splitX - box.value.left),
  );
  return {
    clipPath: `inset(0 ${Math.max(0, box.value.width - visibleWidth)}px 0 0)`,
  };
});
const cropStyle = computed(() => ({
  left: `${props.crop.x * 100}%`,
  top: `${props.crop.y * 100}%`,
  width: `${props.crop.width * 100}%`,
  height: `${props.crop.height * 100}%`,
}));
const cropLabel = computed(() => {
  if (!props.image || !props.cropEnabled) return "";
  return `${Math.round(props.crop.width * props.image.width)} × ${Math.round(props.crop.height * props.image.height)}`;
});

function layout() {
  const host = stage.value;
  const width = previewWidth.value;
  const height = previewHeight.value;
  if (!host || !width || !height) return;
  const rect = host.getBoundingClientRect();
  stageSize.value = { width: rect.width, height: rect.height };
  const padding = 28;
  const fitScale = Math.min(
    Math.max(1, rect.width - padding * 2) / width,
    Math.max(1, rect.height - padding * 2) / height,
  );
  const scale = zoomMode.value === "fit" ? fitScale : zoomMode.value;
  appliedScale.value = scale;
  const displayWidth = Math.max(1, width * scale);
  const displayHeight = Math.max(1, height * scale);
  const maxPanX = Math.max(0, (displayWidth - rect.width) / 2);
  const maxPanY = Math.max(0, (displayHeight - rect.height) / 2);
  pan.value = {
    x: Math.min(maxPanX, Math.max(-maxPanX, pan.value.x)),
    y: Math.min(maxPanY, Math.max(-maxPanY, pan.value.y)),
  };
  box.value = {
    left: (rect.width - displayWidth) / 2 + pan.value.x,
    top: (rect.height - displayHeight) / 2 + pan.value.y,
    width: displayWidth,
    height: displayHeight,
  };
}

function scheduleLayout() {
  void nextTick(() => requestAnimationFrame(layout));
}

function setZoom(mode: ZoomPreset) {
  zoomMode.value = mode;
  if (mode === "fit") pan.value = { x: 0, y: 0 };
  scheduleLayout();
}

function pointInStage(event: { clientX: number; clientY: number }): {
  x: number;
  y: number;
} {
  const rect = stage.value!.getBoundingClientRect();
  return {
    x: Math.min(rect.width, Math.max(0, event.clientX - rect.left)),
    y: Math.min(rect.height, Math.max(0, event.clientY - rect.top)),
  };
}

function beginPan(event: PointerEvent) {
  if (!canPan.value || (props.cropEnabled && effectiveMode.value === "before")) {
    return;
  }
  if (event.button !== 0 || (event.target as Element).closest("button, .compare-divider")) {
    return;
  }
  const host = stage.value;
  if (!host) return;
  event.preventDefault();
  panning = true;
  panStart = { x: event.clientX, y: event.clientY };
  panOrigin = { ...pan.value };
  host.setPointerCapture(event.pointerId);
}

function movePan(event: PointerEvent) {
  if (!panning) return;
  pan.value = {
    x: panOrigin.x + event.clientX - panStart.x,
    y: panOrigin.y + event.clientY - panStart.y,
  };
  scheduleLayout();
}

function endPan(event: PointerEvent) {
  if (!panning) return;
  panning = false;
  const host = stage.value;
  if (host?.hasPointerCapture(event.pointerId)) host.releasePointerCapture(event.pointerId);
}

function onWheel(event: WheelEvent) {
  const host = stage.value;
  if (!host || !props.image || !box.value.width || !box.value.height) return;
  const point = pointInStage(event);
  if (
    point.x < box.value.left ||
    point.x > box.value.left + box.value.width ||
    point.y < box.value.top ||
    point.y > box.value.top + box.value.height
  ) {
    return;
  }

  event.preventDefault();
  const pageHeight =
    event.deltaMode === 2
      ? stageSize.value.height
      : event.deltaMode === 1
        ? 16
        : 1;
  const delta = event.deltaY * pageHeight;
  if (!delta) return;

  const nextScale = Math.min(
    MAX_ZOOM,
    Math.max(
      MIN_ZOOM,
      appliedScale.value * Math.exp(-delta * WHEEL_ZOOM_SENSITIVITY),
    ),
  );
  if (Math.abs(nextScale - appliedScale.value) < 0.0001) return;

  const normalizedX = Math.min(
    1,
    Math.max(0, (point.x - box.value.left) / box.value.width),
  );
  const normalizedY = Math.min(
    1,
    Math.max(0, (point.y - box.value.top) / box.value.height),
  );
  const rect = host.getBoundingClientRect();
  const displayWidth = Math.max(1, previewWidth.value * nextScale);
  const displayHeight = Math.max(1, previewHeight.value * nextScale);
  zoomMode.value = nextScale;
  appliedScale.value = nextScale;
  pan.value = {
    x:
      point.x -
      (rect.width - displayWidth) / 2 -
      normalizedX * displayWidth,
    y:
      point.y -
      (rect.height - displayHeight) / 2 -
      normalizedY * displayHeight,
  };
  layout();
}

function setSplitFromPointer(event: PointerEvent) {
  const host = stage.value;
  if (!host) return;
  const point = pointInStage(event);
  const rect = host.getBoundingClientRect();
  splitPercent.value = Math.min(95, Math.max(5, (point.x / rect.width) * 100));
}

function beginSplit(event: PointerEvent) {
  event.preventDefault();
  event.stopPropagation();
  splitting = true;
  setSplitFromPointer(event);
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
}

function moveSplit(event: PointerEvent) {
  if (!splitting) return;
  setSplitFromPointer(event);
}

function endSplit(event: PointerEvent) {
  if (!splitting) return;
  splitting = false;
  const layer = event.currentTarget as HTMLElement;
  if (layer.hasPointerCapture(event.pointerId)) layer.releasePointerCapture(event.pointerId);
}

function onSplitKeydown(event: KeyboardEvent) {
  const step = event.shiftKey ? 10 : 1;
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  event.preventDefault();
  splitPercent.value = Math.min(
    95,
    Math.max(5, splitPercent.value + (event.key === "ArrowLeft" ? -step : step)),
  );
}

function normalizedPoint(event: PointerEvent): { x: number; y: number } {
  const layer = event.currentTarget as HTMLElement;
  const rect = layer.getBoundingClientRect();
  return {
    x: Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width)),
    y: Math.min(1, Math.max(0, (event.clientY - rect.top) / rect.height)),
  };
}

function beginCrop(event: PointerEvent) {
  if (!props.cropEnabled || props.mode !== "before") return;
  event.preventDefault();
  drawing = true;
  start = normalizedPoint(event);
  const layer = event.currentTarget as HTMLElement;
  layer.focus({ preventScroll: true });
  layer.setPointerCapture(event.pointerId);
  emit("crop-start");
  emit("update:crop", { x: start.x, y: start.y, width: 0.01, height: 0.01 });
}

function moveCrop(event: PointerEvent) {
  if (!drawing) return;
  const current = normalizedPoint(event);
  emit("update:crop", {
    x: Math.min(start.x, current.x),
    y: Math.min(start.y, current.y),
    width: Math.abs(current.x - start.x),
    height: Math.abs(current.y - start.y),
  });
}

function endCrop(event: PointerEvent) {
  if (!drawing) return;
  moveCrop(event);
  drawing = false;
  const layer = event.currentTarget as HTMLElement;
  if (layer.hasPointerCapture(event.pointerId)) layer.releasePointerCapture(event.pointerId);
  emit("crop-commit");
}

function onCropKeydown(event: KeyboardEvent) {
  if (!props.cropEnabled || props.mode !== "before") return;
  const horizontal = event.key === "ArrowLeft" || event.key === "ArrowRight";
  const vertical = event.key === "ArrowUp" || event.key === "ArrowDown";
  if (!horizontal && !vertical) return;

  event.preventDefault();
  emit("crop-start");
  const step = event.shiftKey ? 0.05 : 0.01;
  const crop = { ...props.crop };
  const negative = event.key === "ArrowLeft" || event.key === "ArrowUp";

  if (event.altKey) {
    if (horizontal) {
      crop.width = Math.min(
        1 - crop.x,
        Math.max(0.01, crop.width + (negative ? -step : step)),
      );
    } else {
      crop.height = Math.min(
        1 - crop.y,
        Math.max(0.01, crop.height + (negative ? -step : step)),
      );
    }
  } else if (horizontal) {
    crop.x = Math.min(
      1 - crop.width,
      Math.max(0, crop.x + (negative ? -step : step)),
    );
  } else {
    crop.y = Math.min(
      1 - crop.height,
      Math.max(0, crop.y + (negative ? -step : step)),
    );
  }

  emit("update:crop", crop);
}

watch(
  () => [props.image?.id, effectiveMode.value, previewWidth.value, previewHeight.value],
  scheduleLayout,
);

watch(
  () => props.image?.id,
  () => {
    zoomMode.value = "fit";
    pan.value = { x: 0, y: 0 };
    splitPercent.value = 50;
    scheduleLayout();
  },
);

onMounted(() => {
  observer = new ResizeObserver(scheduleLayout);
  if (stage.value) observer.observe(stage.value);
  scheduleLayout();
});

onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
  <section
    ref="stage"
    class="preview-stage"
    :class="{ zoomed: canPan }"
    aria-live="polite"
    @pointerdown="beginPan"
    @pointermove="movePan"
    @pointerup="endPan"
    @pointercancel="endPan"
    @wheel="onWheel"
  >
    <div v-if="!image" class="preview-empty">
      <span aria-hidden="true">▧</span>
      <strong>选择一张图片查看预览</strong>
      <p>导入后可在这里对比原图与处理结果</p>
    </div>
    <div
      v-else
      class="image-box"
      :style="{
        left: `${box.left}px`,
        top: `${box.top}px`,
        width: `${box.width}px`,
        height: `${box.height}px`,
      }"
    >
      <template v-if="effectiveMode === 'split'">
        <img
          class="preview-image"
          :src="resultUrl"
          :alt="`${image.name} 的处理结果`"
          draggable="false"
          @load="layout"
        />
        <div class="compare-before" :style="compareStyle">
          <img
            class="preview-image"
            :src="originalUrl"
            :alt="image.name"
            draggable="false"
            @load="layout"
          />
        </div>
      </template>
      <img
        v-else
        class="preview-image"
        :src="previewUrl"
        :alt="effectiveMode === 'result' ? `${image.name} 的处理结果` : image.name"
        draggable="false"
        @load="layout"
      />
      <div
        v-if="cropEnabled && effectiveMode === 'before'"
        class="crop-layer"
        role="group"
        tabindex="0"
        aria-roledescription="裁剪选框"
        aria-label="裁剪区域，拖拽框选"
        aria-describedby="crop-keyboard-hint"
        @keydown="onCropKeydown"
        @pointerdown="beginCrop"
        @pointermove="moveCrop"
        @pointerup="endCrop"
        @pointercancel="endCrop"
        @blur="emit('crop-commit')"
      >
        <div class="crop-rect" :style="cropStyle">
          <span class="crop-size">{{ cropLabel }}</span>
        </div>
      </div>
    </div>
    <template v-if="image && effectiveMode === 'split'">
      <span class="compare-label before">原图</span>
      <span class="compare-label after">结果</span>
      <div
        class="compare-divider"
        :style="{ left: `${splitPercent}%` }"
        role="slider"
        tabindex="0"
        aria-label="原图与结果对比分界线"
        aria-valuemin="5"
        aria-valuemax="95"
        :aria-valuenow="Math.round(splitPercent)"
        @pointerdown="beginSplit"
        @pointermove="moveSplit"
        @pointerup="endSplit"
        @pointercancel="endSplit"
        @keydown="onSplitKeydown"
      >
        <span aria-hidden="true" />
      </div>
    </template>
    <div
      v-if="image"
      class="zoom-controls"
      aria-label="预览缩放；在图片上滚动鼠标滚轮可连续缩放"
      title="在图片上滚动鼠标滚轮缩放，放大后可拖拽平移"
      @pointerdown.stop
    >
      <button
        v-for="option in zoomOptions"
        :key="option.id"
        type="button"
        :class="{ active: zoomMode === option.id }"
        :aria-pressed="zoomMode === option.id"
        @click="setZoom(option.id)"
      >
        {{ option.label }}
      </button>
      <span class="zoom-readout">{{ zoomReadout }}</span>
    </div>
    <div
      v-if="image && cropEnabled && effectiveMode === 'before'"
      id="crop-keyboard-hint"
      class="crop-hint"
    >
      拖拽框选；方向键移动，Alt + 方向键缩放
    </div>
  </section>
</template>

<style scoped>
.preview-stage {
  position: relative;
  min-height: 0;
  flex: 1;
  overflow: hidden;
  background-color: var(--kt-surface-2);
  background-image:
    linear-gradient(45deg, color-mix(in srgb, var(--kt-border) 44%, transparent) 25%, transparent 25%),
    linear-gradient(-45deg, color-mix(in srgb, var(--kt-border) 44%, transparent) 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, color-mix(in srgb, var(--kt-border) 44%, transparent) 75%),
    linear-gradient(-45deg, transparent 75%, color-mix(in srgb, var(--kt-border) 44%, transparent) 75%);
  background-position:
    0 0,
    0 8px,
    8px -8px,
    -8px 0;
  background-size: 16px 16px;
}

.preview-stage.zoomed {
  cursor: grab;
}

.preview-stage.zoomed:active {
  cursor: grabbing;
}

.preview-empty {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--kt-text-muted);
}

.preview-empty > span {
  font-size: 44px;
  opacity: 0.35;
}

.preview-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.preview-empty p {
  margin: 0;
  font-size: var(--kt-fs-sm);
}

.image-box {
  position: absolute;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 5px;
  box-shadow: 0 12px 36px rgba(0, 0, 0, 0.14);
}

.preview-image {
  width: 100%;
  height: 100%;
  display: block;
  object-fit: contain;
  user-select: none;
}

.compare-before {
  position: absolute;
  inset: 0;
  overflow: hidden;
}

.compare-label {
  position: absolute;
  top: 8px;
  z-index: 2;
  padding: 2px 6px;
  color: #fff;
  background: rgba(10, 14, 20, 0.72);
  border-radius: 4px;
  font-size: var(--kt-fs-xs);
  pointer-events: none;
}

.compare-label.before {
  left: 8px;
}

.compare-label.after {
  right: 8px;
}

.compare-divider {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 4;
  width: 20px;
  transform: translateX(-50%);
  cursor: ew-resize;
  touch-action: none;
}

.compare-divider::before {
  position: absolute;
  top: 0;
  bottom: 0;
  left: 9px;
  width: 2px;
  content: "";
  background: #fff;
  box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.42);
}

.compare-divider > span {
  position: absolute;
  top: 50%;
  left: 50%;
  width: 24px;
  height: 24px;
  transform: translate(-50%, -50%);
  background: var(--kt-surface);
  border: 2px solid #fff;
  border-radius: 50%;
  box-shadow: 0 1px 8px rgba(0, 0, 0, 0.42);
}

.compare-divider:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.zoom-controls {
  position: absolute;
  left: 10px;
  bottom: 10px;
  z-index: 5;
  display: flex;
  gap: 2px;
  padding: 2px;
  background: color-mix(in srgb, var(--kt-surface) 90%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.12);
}

.zoom-controls button {
  min-width: 38px;
  height: 28px;
  padding: 0 6px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 4px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.zoom-controls button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.zoom-controls button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  font-weight: 600;
}

.zoom-readout {
  min-width: 58px;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  padding: 0 6px 0 8px;
  color: var(--kt-text-dim);
  border-left: 1px solid var(--kt-border);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.crop-layer {
  position: absolute;
  inset: 0;
  cursor: crosshair;
  touch-action: none;
}

.crop-layer:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.crop-rect {
  position: absolute;
  border: 2px solid #fff;
  border-radius: 2px;
  box-shadow:
    0 0 0 1px rgba(0, 0, 0, 0.65),
    0 0 0 9999px rgba(9, 13, 20, 0.52);
  background-image:
    linear-gradient(to right, transparent calc(33.33% - 1px), rgba(255, 255, 255, 0.55) 33.33%, transparent calc(33.33% + 1px)),
    linear-gradient(to right, transparent calc(66.66% - 1px), rgba(255, 255, 255, 0.55) 66.66%, transparent calc(66.66% + 1px)),
    linear-gradient(to bottom, transparent calc(33.33% - 1px), rgba(255, 255, 255, 0.55) 33.33%, transparent calc(33.33% + 1px)),
    linear-gradient(to bottom, transparent calc(66.66% - 1px), rgba(255, 255, 255, 0.55) 66.66%, transparent calc(66.66% + 1px));
  pointer-events: none;
}

.crop-size {
  position: absolute;
  left: 6px;
  bottom: 6px;
  padding: 2px 5px;
  color: #fff;
  background: rgba(10, 14, 20, 0.78);
  border-radius: 3px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}

.crop-hint {
  position: absolute;
  left: 50%;
  bottom: 10px;
  transform: translateX(-50%);
  padding: 4px 8px;
  color: var(--kt-text-dim);
  background: color-mix(in srgb, var(--kt-surface) 88%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
  pointer-events: none;
  backdrop-filter: blur(8px);
}
</style>
