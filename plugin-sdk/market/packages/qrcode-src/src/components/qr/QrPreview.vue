<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import type { EcChoice, EcLevel, QrLogo, QrMatrix, QrStyle } from "../../types/qrcode";
import type { QrPreviewApi } from "../../types/qr-preview-api";
import type { PayloadBuild } from "../../lib/qr/payload";
import {
  capacityLevel,
  capacityRatio,
  checkStyle,
  formatInt,
  hasBlockingStyleIssue,
  printSizeCm,
} from "../../lib/qr/capacity";
import { buildSvg, matrixFromBase64, svgToDataUrl, type QrMatrixBits } from "../../lib/qr/render";
import { base64ToBytes, copyPngToClipboard, svgToPngBase64 } from "../../lib/qr/raster";

/**
 * 右侧预览：编码（120ms 防抖 + 矩阵缓存）→ SVG → 容量条 → 导出。
 *
 * 三条状态机（docs/modules/qrcode.md）：
 * - `encoding` 时保留上一次预览，避免闪烁；
 * - 超限 / 载荷非法时**清空预览**并显示可操作错误（不把旧码留在屏幕上）；
 * - `ready` 才允许导出；`exporting` 期间禁用重复点击。
 *
 * 预览用 `<img src="data:image/svg+xml;base64,…">`（CSP 允许 `data:`），
 * 不用 `v-html`：SVG 作为图片加载时脚本不会执行，注入面更小。
 */

const props = defineProps<{
  payload: PayloadBuild;
  ecc: EcChoice;
  style: QrStyle;
  logo: QrLogo | null;
  api: QrPreviewApi;
}>();

const emit = defineEmits<{
  saved: [format: "png" | "svg"];
  copied: [kind: "image" | "text"];
  error: [message: string];
  shorten: [];
  "lower-ecc": [];
  /** 编码结果变化（父组件据此把实际容错传给样式面板 / 记进历史） */
  encoded: [info: { version: number; ecc: EcLevel } | null];
}>();

/** 矩阵缓存上限：足够覆盖来回改字，又不会把整段长文本一直捏在内存里 */
const CACHE_LIMIT = 12;
/** 预览最长边：导出仍按用户选的尺寸重新生成，预览不必吃 4096 的内存 */
const PREVIEW_MAX = 1024;

const status = ref<"idle" | "encoding" | "ready" | "error">("idle");
const matrix = ref<QrMatrix | null>(null);
const bits = ref<QrMatrixBits | null>(null);
const svgUrl = ref("");
const errorText = ref("");
const exporting = ref<"" | "png" | "svg" | "image" | "text">("");
const lastSavedPath = ref("");

const cache = new Map<string, QrMatrix>();
let timer: number | undefined;
/** 请求令牌：防抖之后用户继续输入时，旧响应不能覆盖新状态 */
let requestToken = 0;

function trimCache() {
  while (cache.size > CACHE_LIMIT) {
    const oldest = cache.keys().next().value;
    if (oldest === undefined) break;
    cache.delete(oldest);
  }
}

function cacheKey(): string {
  return `${props.ecc}|${props.logo ? 1 : 0}|${props.payload.text}`;
}

function previewSize(): number {
  return Math.max(256, Math.min(props.style.size, PREVIEW_MAX));
}

/** 只重渲染、不重编码：颜色 / 码点 / 边距 / Logo / 预览尺寸变化都走这里 */
function renderPreview() {
  if (!bits.value) {
    svgUrl.value = "";
    return;
  }
  svgUrl.value = svgToDataUrl(
    buildSvg(bits.value, {
      ...props.style,
      size: previewSize(),
      logo: props.logo,
    }),
  );
}

function applyMatrix(next: QrMatrix) {
  matrix.value = next;
  bits.value = matrixFromBase64(next);
  errorText.value = "";
  renderPreview();
  emit("encoded", { version: next.version, ecc: next.ecc });
}

/** 清空预览（载荷非法 / 编码失败 / 超限） */
function clearPreview() {
  // 自增令牌：已在飞的旧请求回来时不能再把刚清空的预览画回去
  requestToken += 1;
  matrix.value = null;
  bits.value = null;
  svgUrl.value = "";
  emit("encoded", null);
}

async function encode() {
  if (!props.payload.ok) return;
  const key = cacheKey();
  const cached = cache.get(key);
  if (cached) {
    // 命中缓存也算一次「新状态」：作废在飞的旧请求，避免旧响应覆盖
    requestToken += 1;
    applyMatrix(cached);
    status.value = "ready";
    return;
  }

  const token = (requestToken += 1);
  status.value = "encoding";
  errorText.value = "";
  try {
    const result = await props.api.qrEncode({
      text: props.payload.text,
      ecc: props.ecc,
      hasLogo: !!props.logo,
      version: null,
    });
    if (token !== requestToken) return;
    cache.set(key, result);
    trimCache();
    applyMatrix(result);
    status.value = "ready";
  } catch (error) {
    if (token !== requestToken) return;
    clearPreview();
    status.value = "error";
    errorText.value = String(error);
  }
}

function scheduleEncode() {
  window.clearTimeout(timer);
  if (!props.payload.ok) {
    clearPreview();
    // 刚打开 / 刚清空时不要直接甩一个红错误：空内容属于「还没开始」
    if (!props.payload.text) {
      status.value = "idle";
      errorText.value = "";
      return;
    }
    status.value = "error";
    errorText.value =
      props.payload.issues.find((issue) => issue.level === "error")?.message ?? "内容不完整";
    return;
  }
  timer = window.setTimeout(() => void encode(), 120);
}

watch(
  () => [props.payload.text, props.payload.ok, props.ecc, !!props.logo] as const,
  () => scheduleEncode(),
  { immediate: true },
);

watch(
  () => [props.style, props.logo] as const,
  () => {
    if (bits.value) renderPreview();
  },
  { deep: true },
);

onBeforeUnmount(() => window.clearTimeout(timer));

/* ---------------- 容量 ---------------- */

const capacityPercent = computed(() => {
  if (!matrix.value) return 0;
  return Math.min(
    100,
    Math.round(capacityRatio(matrix.value.usedBits, matrix.value.capacityBits) * 1000) / 10,
  );
});

const capacityLevelValue = computed(() =>
  matrix.value
    ? capacityLevel(capacityRatio(matrix.value.usedBits, matrix.value.capacityBits))
    : "ok",
);

const capacityLabel = computed(() => {
  const m = matrix.value;
  if (!m) return status.value === "error" ? "内容不可编码" : "等待内容";
  return `${formatInt(m.usedBytes)} 字节 · 已用 ${capacityPercent.value}% · V${m.version} · ${m.ecc}`;
});

const capacityTitle = computed(() => {
  const m = matrix.value;
  if (!m) return "";
  return `${formatInt(m.usedBits)} / ${formatInt(m.capacityBits)} bit；Byte 模式上限 ${formatInt(m.byteCapacity)} 字节`;
});

const byteOptimized = computed(() => {
  const m = matrix.value;
  return !!m && m.usedBytes > m.byteCapacity && m.usedBits <= m.capacityBits;
});

const styleIssues = computed(() =>
  checkStyle({
    style: props.style,
    ecc: matrix.value?.ecc ?? null,
    logoRatio: props.logo ? props.logo.ratio : null,
  }),
);

const blocked = computed(() =>
  hasBlockingStyleIssue({
    style: props.style,
    ecc: matrix.value?.ecc ?? null,
    logoRatio: props.logo ? props.logo.ratio : null,
  }),
);

const hostWarnings = computed(() => matrix.value?.warnings ?? []);

const ready = computed(() => status.value === "ready" && !!matrix.value && !!bits.value);
const canExport = computed(() => ready.value && !blocked.value && exporting.value === "");
const printCm = computed(() => printSizeCm(props.style.size).toFixed(1));

const blockReason = computed(() => {
  if (!ready.value) return "等编码完成后才能导出";
  if (blocked.value) return "前景/背景对比度过低，已禁用导出（避免产出扫不出的码）";
  return "";
});

/* ---------------- 导出 ---------------- */

function stamp(date = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}${pad(date.getMonth() + 1)}${pad(date.getDate())}-${pad(date.getHours())}${pad(date.getMinutes())}`;
}

/** 默认文件名不带扩展名：宿主保存对话框会按格式补 `.png` / `.svg` */
function suggestedName(): string {
  return `二维码-${stamp()}`;
}

function fullSvg(): string | null {
  if (!bits.value) return null;
  return buildSvg(bits.value, { ...props.style, logo: props.logo });
}

async function savePng() {
  if (!canExport.value) return;
  exporting.value = "png";
  try {
    const svg = fullSvg();
    if (!svg) return;
    const dataBase64 = await svgToPngBase64(svg, props.style.size, props.style.bg);
    const saved = await props.api.qrSaveImage({
      format: "png",
      dataBase64,
      suggestedName: suggestedName(),
    });
    if (saved) {
      lastSavedPath.value = saved.path;
      emit("saved", "png");
    }
  } catch (error) {
    emit("error", String(error));
  } finally {
    exporting.value = "";
  }
}

async function saveSvg() {
  if (!canExport.value) return;
  exporting.value = "svg";
  try {
    const svg = fullSvg();
    if (!svg) return;
    const saved = await props.api.qrSaveImage({
      format: "svg",
      svg,
      suggestedName: suggestedName(),
    });
    if (saved) {
      lastSavedPath.value = saved.path;
      emit("saved", "svg");
    }
  } catch (error) {
    emit("error", String(error));
  } finally {
    exporting.value = "";
  }
}

async function copyImage() {
  if (!canExport.value) return;
  exporting.value = "image";
  try {
    const svg = fullSvg();
    if (!svg) return;
    const png = await svgToPngBase64(svg, props.style.size, props.style.bg);
    await copyPngToClipboard(base64ToBytes(png));
    emit("copied", "image");
  } catch (error) {
    emit("error", String(error));
  } finally {
    exporting.value = "";
  }
}

async function copyPayload() {
  if (!props.payload.text) return;
  exporting.value = "text";
  try {
    await props.api.qrCopyText(props.payload.text);
    emit("copied", "text");
  } catch (error) {
    emit("error", String(error));
  } finally {
    exporting.value = "";
  }
}

async function revealSaved() {
  if (!lastSavedPath.value) return;
  try {
    await props.api.qrRevealPath(lastSavedPath.value);
  } catch (error) {
    emit("error", String(error));
  }
}

/** 供父组件（快捷键 / 历史入库）使用 */
defineExpose({
  savePng,
  saveSvg,
  copyImage,
  copyPayload,
  /** Ctrl+Enter：清除缓存并重新编码 */
  refresh: () => {
    cache.delete(cacheKey());
    void encode();
  },
  matrixInfo: () =>
    matrix.value ? { version: matrix.value.version, ecc: matrix.value.ecc } : null,
  isReady: () => canExport.value,
});
</script>

<template>
  <section class="preview">
    <div class="preview-head">
      <h2 class="section-title">预览</h2>
      <!-- 只在有码时显示版本与容错：没有码的时候这两个值是零信息量 -->
      <span v-if="matrix" class="tag on"
        >{{ matrix.ecc }}{{ matrix.autoEcc ? " · 自动" : "" }}</span
      >
      <span v-if="matrix" class="tag">V{{ matrix.version }}</span>
    </div>

    <!-- 容量条：内容框下方，实时 -->
    <div class="capacity" :title="capacityTitle">
      <div class="cap-head">
        <span class="cap-label">{{ capacityLabel }}</span>
        <span class="cap-size">{{ style.size }} × {{ style.size }} px</span>
      </div>
      <div
        class="bar"
        role="progressbar"
        :aria-valuenow="capacityPercent"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-label="`编码容量已用 ${capacityPercent}%`"
      >
        <div class="fill" :class="capacityLevelValue" :style="{ width: `${capacityPercent}%` }" />
      </div>
      <p v-if="byteOptimized" class="cap-info" :title="capacityTitle">
        已启用数字/字母数字优化，实际可装容量大于 Byte 模式估算
      </p>
    </div>

    <!-- 码面预览 -->
    <div class="stage" :class="{ empty: !ready, error: status === 'error' }">
      <img v-if="ready && svgUrl" class="code" :src="svgUrl" alt="二维码预览" draggable="false" />

      <div v-else-if="status === 'error'" class="stage-error">
        <span class="stage-err-title">无法生成</span>
        <p class="stage-err-text">{{ errorText }}</p>
        <div class="stage-actions">
          <button class="btn sm ghost" type="button" @click="emit('lower-ecc')">降到 L</button>
          <button class="btn sm ghost" type="button" @click="emit('shorten')">去缩短内容</button>
        </div>
      </div>

      <div v-else-if="status === 'encoding'" class="skeleton stage-skeleton" aria-label="正在生成">
        <div class="skeleton-row" />
      </div>

      <div v-else class="stage-idle">
        <p class="stage-idle-title">左侧填好内容后自动生成</p>
        <p class="stage-idle-sub">生成过程完全离线，不会上传任何内容</p>
      </div>
    </div>

    <!-- 尺寸与物理尺寸提示 -->
    <p class="dimension">
      {{ style.size }} × {{ style.size }} px · 300dpi 约 {{ printCm }} cm
      <span v-if="matrix" class="dimension-extra">
        · {{ matrix.size }} × {{ matrix.size }} 模块
      </span>
    </p>

    <!-- 宿主警告（自动容错降级等）+ 本地样式体检 -->
    <ul v-if="hostWarnings.length || styleIssues.length" class="warnings">
      <li v-for="(warning, i) in hostWarnings" :key="`host-${i}`" class="warning">
        <span class="warn-tag">提示</span>{{ warning }}
      </li>
      <li
        v-for="issue in styleIssues"
        :key="issue.code"
        :class="
          issue.level === 'danger' ? 'danger' : issue.level === 'warning' ? 'warning' : 'info'
        "
      >
        <span
          class="warn-tag"
          :class="{ danger: issue.level === 'danger', warning: issue.level === 'warning' }"
        >
          {{ issue.level === "danger" ? "阻止导出" : issue.level === "warning" ? "警告" : "提示" }}
        </span>
        {{ issue.message }}
      </li>
    </ul>

    <!-- 导出动作 -->
    <div class="actions">
      <button
        class="btn ghost"
        type="button"
        :disabled="!ready || exporting !== ''"
        :title="`复制 ${style.size}px PNG 到剪贴板`"
        @click="copyImage"
      >
        {{ exporting === "image" ? "复制中…" : "复制图片" }}
      </button>
      <button
        class="btn"
        type="button"
        :disabled="!canExport"
        :title="blockReason || '保存 PNG（Ctrl+S）'"
        @click="savePng"
      >
        {{ exporting === "png" ? "保存中…" : "保存 PNG" }}
      </button>
      <button
        class="btn ghost"
        type="button"
        :disabled="!canExport"
        :title="blockReason || '保存 SVG（Ctrl+Shift+S）'"
        @click="saveSvg"
      >
        {{ exporting === "svg" ? "保存中…" : "保存 SVG" }}
      </button>
      <button
        class="btn ghost"
        type="button"
        :disabled="!payload.text"
        title="复制写进码里的原始内容"
        @click="copyPayload"
      >
        复制内容
      </button>
    </div>

    <p v-if="blockReason" class="block-reason">{{ blockReason }}</p>

    <!-- 保存成功后：给「打开文件夹」，否则用户还得自己去翻目录 -->
    <div v-if="lastSavedPath" class="saved">
      <span class="saved-icon" aria-hidden="true">✓</span>
      <span class="saved-path" :title="lastSavedPath">{{ lastSavedPath }}</span>
      <button class="btn sm ghost" type="button" @click="revealSaved">打开文件夹</button>
    </div>

    <p class="svg-note">SVG 保留全部样式（颜色 / 码点 / 码眼 / Logo），可直接交印刷。</p>
  </section>
</template>

<style scoped>
.preview {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  min-width: 0;
  min-height: 0;
}
.preview-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}
.preview-head .section-title {
  margin: 0;
  flex: 1;
}

/* ---------- 容量条 ---------- */
.capacity {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
}
.cap-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--kt-space-2);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}
.cap-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.cap-size {
  flex-shrink: 0;
  color: var(--kt-text-muted);
}
.bar {
  height: 6px;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
}
.fill {
  height: 100%;
  border-radius: inherit;
  background: var(--kt-accent);
  transition: width var(--kt-dur) var(--kt-ease);
}
.fill.warn {
  background: var(--kt-warning);
}
.fill.high {
  background: var(--kt-warning);
}
.fill.over {
  background: var(--kt-danger);
}
.cap-info {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}

/* ---------- 码面舞台 ---------- */
.stage {
  display: grid;
  place-items: center;
  min-height: 260px;
  padding: var(--kt-space-4);
  background-color: var(--kt-surface-2);
  background-image: radial-gradient(var(--kt-border) 1px, transparent 1px);
  background-size: 12px 12px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  overflow: hidden;
}
.stage.empty,
.stage.error {
  background-image: none;
}
.code {
  width: min(100%, 360px);
  height: auto;
  aspect-ratio: 1;
  /* 码面底色来自 SVG 自身（不受主题影响）；这里不再叠一层硬编码白色 */
  border-radius: var(--kt-radius-sm);
  box-shadow: var(--kt-shadow-pop);
  image-rendering: pixelated;
}
.stage-error {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--kt-space-2);
  max-width: 420px;
  text-align: center;
}
.stage-err-title {
  font-size: var(--kt-fs-lg);
  font-weight: 600;
  color: var(--kt-danger);
}
.stage-err-text {
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
  color: var(--kt-text-dim);
  word-break: break-word;
}
.stage-actions {
  display: flex;
  gap: var(--kt-space-2);
  flex-wrap: wrap;
  justify-content: center;
}
.stage-skeleton {
  width: 100%;
}
.stage-skeleton .skeleton-row {
  width: min(100%, 320px);
  height: 320px;
  margin: 0 auto;
}
.stage-idle {
  text-align: center;
}
.stage-idle-title {
  font-size: var(--kt-fs-md);
  font-weight: 600;
  color: var(--kt-text-dim);
}
.stage-idle-sub {
  margin-top: var(--kt-space-1);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}

.dimension {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
  font-variant-numeric: tabular-nums;
}
.dimension-extra {
  color: var(--kt-text-muted);
}

/* ---------- 提示 ---------- */
.warnings {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
}
.warnings li {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  padding: var(--kt-space-1) var(--kt-space-2);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.warnings li.warning {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
}
.warnings li.danger {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.warnings li.info {
  color: var(--kt-text-muted);
}
.warn-tag {
  flex-shrink: 0;
  padding: 0 5px;
  font-size: 10px;
  line-height: 1.6;
  color: var(--kt-text-muted);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-xs);
}
.warn-tag.warning {
  color: var(--kt-warning);
  border-color: var(--kt-warning);
}
.warn-tag.danger {
  color: var(--kt-danger);
  border-color: var(--kt-danger);
}

/* ---------- 导出 ---------- */
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--kt-space-2);
}
.block-reason {
  font-size: var(--kt-fs-xs);
  color: var(--kt-danger);
}
.saved {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2) var(--kt-space-3);
  font-size: var(--kt-fs-xs);
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.saved-icon {
  flex-shrink: 0;
  font-weight: 700;
}
.saved-path {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--kt-text-dim);
  direction: rtl;
  text-align: left;
}
.svg-note {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
</style>
