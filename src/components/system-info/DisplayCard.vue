<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { shortDisplayId } from "../../lib/systemInfo";
import type { SystemDisplayInfo, SystemGpuInfo } from "../../types/systemInfo";

const props = defineProps<{
  displays: SystemDisplayInfo[];
  gpus: SystemGpuInfo[];
}>();

const activeDisplayId = shallowRef<string | null>(null);
const layout = computed(() => {
  if (!props.displays.length) return null;
  const minX = Math.min(...props.displays.map((display) => display.positionX));
  const minY = Math.min(...props.displays.map((display) => display.positionY));
  const maxX = Math.max(...props.displays.map((display) => display.positionX + display.width));
  const maxY = Math.max(...props.displays.map((display) => display.positionY + display.height));
  const spanX = Math.max(1, maxX - minX);
  const spanY = Math.max(1, maxY - minY);
  const scale = Math.min(252 / spanX, 72 / spanY);
  const offsetX = (280 - spanX * scale) / 2;
  const offsetY = (92 - spanY * scale) / 2;
  return {
    boxes: props.displays.map((display, index) => ({
      display,
      index: index + 1,
      x: offsetX + (display.positionX - minX) * scale,
      y: offsetY + (display.positionY - minY) * scale,
      width: Math.max(18, display.width * scale),
      height: Math.max(12, display.height * scale),
    })),
  };
});

function displayKey(display: SystemDisplayInfo): string {
  return display.deviceId || `${display.positionX}-${display.positionY}`;
}

function orientationLabel(display: SystemDisplayInfo): string | null {
  switch (display.orientation) {
    case "portrait":
      return "纵向";
    case "landscapeFlipped":
      return "横向翻转";
    case "portraitFlipped":
      return "纵向翻转";
    default:
      return null;
  }
}

function hdrLabel(display: SystemDisplayInfo): string | null {
  return display.hdrEnabled ? "HDR" : null;
}

function colorDepthLabel(display: SystemDisplayInfo): string | null {
  if (display.bitsPerColor !== null) return `${display.bitsPerColor}-bit`;
  if (display.bitsPerPixel > 0) return `${display.bitsPerPixel}-bit`;
  return null;
}

function adapterLabel(display: SystemDisplayInfo): string | null {
  if (!display.adapterVendor) return null;
  const vendor = display.adapterVendor.toLowerCase();
  const gpu = props.gpus.find(
    (item) =>
      item.vendor.toLowerCase().includes(vendor) || item.name.toLowerCase().includes(vendor),
  );
  const name = gpu?.name ?? display.adapterVendor;
  return name
    .replace(/^NVIDIA GeForce /i, "")
    .replace(/^Intel\(R\) /i, "")
    .replace(/\(R\)/g, "")
    .replace(/ GPU$/i, "")
    .trim();
}

function modeLabel(display: SystemDisplayInfo): string {
  return `${display.width} × ${display.height} · ${display.refreshHz || "?"} Hz · ${display.scalePercent}%`;
}

function maxRefreshLabel(display: SystemDisplayInfo): string | null {
  if (
    display.maxRefreshHz === null ||
    display.maxRefreshHz <= display.refreshHz ||
    display.refreshHz <= 0
  ) {
    return null;
  }
  return `最高 ${display.maxRefreshHz} Hz`;
}

const displayCards = computed(() =>
  props.displays.map((display, index) => ({
    display,
    key: displayKey(display),
    index: index + 1,
    shortId: shortDisplayId(display.deviceId),
    mode: modeLabel(display),
    maxRefresh: maxRefreshLabel(display),
    hdr: hdrLabel(display),
    colorDepth: colorDepthLabel(display),
    orientation: orientationLabel(display),
    adapter: adapterLabel(display),
  })),
);
</script>

<template>
  <header class="display-head" aria-labelledby="display-heading">
    <span class="display-head-ico" aria-hidden="true">
      <svg viewBox="0 0 20 20">
        <rect x="2.8" y="3.8" width="14.4" height="10" rx="1.5" />
        <path d="M7 17h6M10 13.8V17" />
      </svg>
    </span>
    <div>
      <h3 id="display-heading">显示</h3>
      <p>{{ displays.length ? `${displays.length} 个活动显示器` : "没有显示信息" }}</p>
    </div>
  </header>

  <template v-if="displays.length">
    <div v-if="layout" class="display-layout" aria-label="显示器排列">
      <div class="display-layout-head">
        <span>桌面布局</span>
        <span>按实际位置缩放</span>
      </div>
      <svg viewBox="0 0 280 92" role="img" :aria-label="`${displays.length} 台显示器排列`">
        <g
          v-for="box in layout.boxes"
          :key="displayKey(box.display)"
          class="display-layout-box"
          :class="{
            primary: box.display.primary,
            active: activeDisplayId === displayKey(box.display),
          }"
          @pointerenter="activeDisplayId = displayKey(box.display)"
          @pointerleave="activeDisplayId = null"
        >
          <rect :x="box.x" :y="box.y" :width="box.width" :height="box.height" rx="4" />
          <text
            :x="box.x + box.width / 2"
            :y="box.y + box.height / 2"
            text-anchor="middle"
            dominant-baseline="central"
          >
            {{ box.index }}
          </text>
          <title>{{ box.display.name }}</title>
        </g>
      </svg>
    </div>

    <div class="display-list">
      <article
        v-for="item in displayCards"
        :key="item.key"
        class="display-entry"
        :class="{ active: activeDisplayId === item.key }"
        @pointerenter="activeDisplayId = item.key"
        @pointerleave="activeDisplayId = null"
      >
        <div class="display-entry-head">
          <span class="display-index">{{ item.index }}</span>
          <strong :title="item.display.name">{{ item.display.name }}</strong>
          <span v-if="item.display.primary" class="display-primary">主屏</span>
          <span class="display-device">{{ item.shortId }}</span>
        </div>
        <p class="display-mode">
          {{ item.mode }}
          <span v-if="item.maxRefresh" class="display-max-refresh"> · {{ item.maxRefresh }} </span>
        </p>
        <div class="display-tags">
          <span v-if="item.hdr" class="display-tag hdr">
            {{ item.hdr }}
          </span>
          <span v-if="item.colorDepth" class="display-tag">
            {{ item.colorDepth }}
          </span>
          <span v-if="item.display.outputTechnology" class="display-tag">
            {{ item.display.outputTechnology }}
          </span>
          <span v-if="item.orientation" class="display-tag">
            {{ item.orientation }}
          </span>
          <span v-if="item.adapter" class="display-tag adapter" :title="item.adapter">
            {{ item.adapter }}
          </span>
        </div>
      </article>
    </div>
  </template>
  <div v-else class="display-empty">Windows 没有报告当前显示模式。</div>
</template>

<style scoped>
.display-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-bottom: var(--kt-space-2);
  border-bottom: 1px solid var(--kt-border);
}

.display-head-ico {
  width: 30px;
  height: 30px;
  flex: 0 0 30px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.display-head-ico svg {
  width: 17px;
  height: 17px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.display-head h3 {
  margin: 0;
  font-size: var(--kt-fs-sm);
  font-weight: 650;
}

.display-head p,
.display-mode {
  margin: 1px 0 0;
  color: var(--kt-text-muted);
  font-size: 11px;
}

.display-layout {
  margin-top: var(--kt-space-2);
  padding: 6px 8px 4px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.display-layout-head {
  display: flex;
  justify-content: space-between;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  font-size: 9px;
}

.display-layout svg {
  width: 100%;
  height: 76px;
  display: block;
}

.display-layout-box rect {
  fill: var(--kt-surface-hover);
  stroke: var(--kt-border-strong);
  stroke-width: 1;
  transition:
    fill var(--kt-dur-fast) var(--kt-ease),
    stroke var(--kt-dur-fast) var(--kt-ease);
}

.display-layout-box.primary rect {
  fill: var(--kt-accent-soft);
  stroke: var(--kt-accent);
}

.display-layout-box.active rect {
  fill: var(--kt-accent);
  stroke: var(--kt-accent-hover);
}

.display-layout-box text {
  fill: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: 9px;
  font-weight: 600;
}

.display-layout-box.primary text {
  fill: var(--kt-accent);
}

.display-layout-box.active text {
  fill: var(--kt-accent-fg);
}

.display-list {
  display: grid;
  gap: 3px;
  margin-top: var(--kt-space-2);
}

.display-entry {
  min-width: 0;
  padding: 7px;
  background: var(--kt-surface);
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  transition: border-color var(--kt-dur-fast) var(--kt-ease);
}

.display-entry.active {
  border-color: var(--kt-accent);
}

.display-entry-head {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 5px;
}

.display-index {
  width: 16px;
  height: 16px;
  flex: 0 0 16px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: 9px;
  font-weight: 700;
}

.display-entry-head strong {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.display-primary,
.display-device {
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  font-size: 9px;
}

.display-primary {
  padding: 1px 5px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: var(--kt-radius-xs);
}

.display-device {
  font-family: var(--kt-font-mono);
}

.display-mode {
  margin-left: 21px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.display-max-refresh {
  color: var(--kt-text-muted);
}

.display-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin: 5px 0 0 21px;
}

.display-tag {
  max-width: 100%;
  padding: 1px 5px;
  overflow: hidden;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: 9px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.display-tag.hdr {
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-color: transparent;
}

.display-tag.adapter {
  max-width: 150px;
  color: var(--kt-text-dim);
}

.display-empty {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3);
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

@media (prefers-reduced-motion: reduce) {
  .display-layout-box rect,
  .display-entry {
    transition: none;
  }
}
</style>
