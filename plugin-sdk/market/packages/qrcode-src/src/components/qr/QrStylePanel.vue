<script setup lang="ts">
import { computed, ref } from "vue";
import type { EcChoice, EcLevel, QrLogo, QrStyle } from "../../types/qrcode";
import {
  ECC_LEVELS,
  ECC_LABEL,
  checkStyle,
  contrastRatio,
  logoCoverageLevel,
  logoCoverageMessage,
  logoThreshold,
} from "../../lib/qr/capacity";
import { LOGO_DATA_URL_RE } from "../../lib/qr/render";

/**
 * 样式面板：颜色 / 边距 / 尺寸 / 码点 / 码眼 / Logo / 容错。
 *
 * 只改「渲染参数」—— 颜色与形状变化不会重新编码（矩阵不变），
 * 容错变化才需要重新编码（由父组件监听 `ecc` 处理）。
 */

const props = defineProps<{
  style: QrStyle;
  logo: QrLogo | null;
  ecc: EcChoice;
  /** 编码后宿主实际选的容错；还没编码时为 null */
  resolvedEcc: EcLevel | null;
}>();

const emit = defineEmits<{
  "update:style": [style: QrStyle];
  "update:logo": [logo: QrLogo | null];
  "update:ecc": [ecc: EcChoice];
  notice: [message: string, kind: "ok" | "err"];
}>();

const logoInput = ref<HTMLInputElement | null>(null);

function patch(patchValue: Partial<QrStyle>) {
  emit("update:style", { ...props.style, ...patchValue });
}

function setColor(key: "fg" | "bg", event: Event) {
  patch({ [key]: (event.target as HTMLInputElement).value } as Partial<QrStyle>);
}

function setMargin(event: Event) {
  patch({ margin: Number((event.target as HTMLInputElement).value) });
}

function setSize(event: Event) {
  const value = Number((event.target as HTMLInputElement).value);
  if (Number.isFinite(value)) patch({ size: Math.round(Math.min(Math.max(value, 128), 4096)) });
}

function setPresetSize(size: number) {
  patch({ size });
}

const SIZES = [512, 1024, 2048, 4096];

const contrastText = computed(() => {
  const ratio = contrastRatio(props.style.fg, props.style.bg);
  return ratio === null ? "—" : `${ratio.toFixed(1)}:1`;
});

const lowContrast = computed(() => {
  const ratio = contrastRatio(props.style.fg, props.style.bg);
  return ratio !== null && ratio < 4.5;
});

const resolvedEcc = computed<EcLevel>(() => {
  if (props.resolvedEcc) return props.resolvedEcc;
  // 还没编码时保守估计：自动容错在有 Logo 时宿主会先试 H，否则先试 Q
  if (props.ecc !== "auto") return props.ecc;
  return props.logo ? "H" : "Q";
});

const coverage = computed(() => props.logo?.ratio ?? 0);
const coverageLevel = computed<"ok" | "warn" | "danger">(() =>
  props.logo ? logoCoverageLevel(coverage.value, resolvedEcc.value) : "ok",
);
const coverageMessage = computed(() =>
  props.logo ? logoCoverageMessage(coverage.value, resolvedEcc.value) : "",
);
const threshold = computed(() => logoThreshold(resolvedEcc.value));

const styleIssues = computed(() =>
  checkStyle({
    style: props.style,
    ecc: props.resolvedEcc,
    logoRatio: props.logo ? props.logo.ratio : null,
  }),
);

function openLogoPicker() {
  logoInput.value?.click();
}

function onLogoFile(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  if (!["image/png", "image/jpeg", "image/webp"].includes(file.type)) {
    emit("notice", "Logo 只支持 PNG / JPEG / WebP", "err");
    return;
  }
  if (file.size > 2 * 1024 * 1024) {
    emit("notice", "Logo 不能超过 2MB", "err");
    return;
  }
  const reader = new FileReader();
  reader.onerror = () => emit("notice", "读取 Logo 失败", "err");
  reader.onload = () => {
    const dataUrl = typeof reader.result === "string" ? reader.result : "";
    if (!LOGO_DATA_URL_RE.test(dataUrl)) {
      emit("notice", "Logo 数据格式不支持", "err");
      return;
    }
    emit("update:logo", {
      dataUrl,
      name: file.name,
      ratio: props.logo?.ratio ?? 15,
    });
  };
  reader.readAsDataURL(file);
}

function setLogoRatio(event: Event) {
  if (!props.logo) return;
  const ratio = Number((event.target as HTMLInputElement).value);
  emit("update:logo", { ...props.logo, ratio: Math.min(Math.max(ratio, 5), 25) });
}

function removeLogo() {
  emit("update:logo", null);
}
</script>

<template>
  <section class="style-panel">
    <h2 class="section-title">样式</h2>

    <!-- 颜色 -->
    <div class="colors">
      <label class="color-field">
        <span class="color-label">前景</span>
        <input
          class="color-input"
          type="color"
          :value="style.fg"
          aria-label="前景色"
          @input="setColor('fg', $event)"
        />
        <code class="color-hex">{{ style.fg }}</code>
      </label>
      <label class="color-field">
        <span class="color-label">背景</span>
        <input
          class="color-input"
          type="color"
          :value="style.bg"
          aria-label="背景色"
          @input="setColor('bg', $event)"
        />
        <code class="color-hex">{{ style.bg }}</code>
      </label>
      <p class="contrast" :class="{ low: lowContrast }">
        对比度 <b>{{ contrastText }}</b>
      </p>
    </div>

    <!-- 边距 -->
    <div class="field">
      <div class="field-head">
        <span class="field-label">边距</span>
        <span class="field-value">{{ style.margin }} 模块</span>
      </div>
      <input
        class="range"
        type="range"
        min="0"
        max="8"
        step="1"
        :value="style.margin"
        aria-label="边距（模块）"
        @input="setMargin"
      />
      <p class="hint">标准要求 4 个模块；少于此值部分扫码器可能找不到定位角</p>
    </div>

    <!-- 尺寸 -->
    <div class="field">
      <div class="field-head">
        <span class="field-label">尺寸</span>
        <span class="field-value">{{ style.size }} px</span>
      </div>
      <input
        class="range"
        type="range"
        min="128"
        max="4096"
        step="64"
        :value="style.size"
        aria-label="导出尺寸"
        @input="setSize"
      />
      <div class="size-presets">
        <button
          v-for="size in SIZES"
          :key="size"
          class="chip"
          :class="{ active: style.size === size }"
          type="button"
          @click="setPresetSize(size)"
        >
          {{ size }}
        </button>
        <input
          class="input size-input"
          type="number"
          min="128"
          max="4096"
          step="1"
          :value="style.size"
          aria-label="尺寸（像素）"
          @change="setSize"
        />
      </div>
    </div>

    <!-- 码点 -->
    <div class="field">
      <div class="field-head">
        <span class="field-label">码点</span>
      </div>
      <div class="seg">
        <button
          class="seg-btn"
          :class="{ active: style.dot === 'square' }"
          type="button"
          @click="patch({ dot: 'square' })"
        >
          方块
        </button>
        <button
          class="seg-btn"
          :class="{ active: style.dot === 'rounded' }"
          type="button"
          @click="patch({ dot: 'rounded' })"
        >
          圆角
        </button>
        <button
          class="seg-btn"
          :class="{ active: style.dot === 'dot' }"
          type="button"
          @click="patch({ dot: 'dot' })"
        >
          圆点
        </button>
      </div>
    </div>

    <!-- 码眼 -->
    <div class="field">
      <div class="field-head">
        <span class="field-label">码眼</span>
        <span class="field-value">三个定位角</span>
      </div>
      <div class="seg">
        <button
          class="seg-btn"
          :class="{ active: style.eye === 'square' }"
          type="button"
          @click="patch({ eye: 'square' })"
        >
          方形
        </button>
        <button
          class="seg-btn"
          :class="{ active: style.eye === 'rounded' }"
          type="button"
          @click="patch({ eye: 'rounded' })"
        >
          圆角
        </button>
      </div>
    </div>

    <!-- Logo -->
    <div class="field">
      <div class="field-head">
        <span class="field-label">Logo</span>
        <span class="field-value">
          {{ logo ? `覆盖 ${coverage}%` : "未上传" }}
        </span>
      </div>
      <input
        ref="logoInput"
        class="sr-only"
        type="file"
        accept="image/png,image/jpeg,image/webp"
        aria-label="选择 Logo 图片"
        @change="onLogoFile"
      />
      <div v-if="!logo" class="logo-empty">
        <button class="btn sm ghost" type="button" @click="openLogoPicker">上传 Logo</button>
        <span class="hint">PNG / JPEG / WebP，≤2MB；白底圆角会自动加</span>
      </div>
      <div v-else class="logo-loaded">
        <div class="logo-row">
          <img class="logo-thumb" :src="logo.dataUrl" alt="Logo 预览" />
          <span class="logo-name" :title="logo.name">{{ logo.name }}</span>
          <button class="btn sm ghost" type="button" @click="openLogoPicker">更换</button>
          <button class="btn sm ghost" type="button" @click="removeLogo">移除</button>
        </div>
        <div class="field-head">
          <span class="field-label">比例</span>
          <span class="field-value"
            >{{ logo.ratio }}%（{{ resolvedEcc }} 建议 ≤{{ threshold.recommended }}%）</span
          >
        </div>
        <input
          class="range"
          type="range"
          min="5"
          max="25"
          step="1"
          :value="logo.ratio"
          aria-label="Logo 覆盖比例"
          @input="setLogoRatio"
        />
        <p
          v-if="coverageMessage"
          class="msg"
          :class="coverageLevel === 'danger' ? 'danger' : 'warning'"
        >
          {{ coverageMessage }}
        </p>
      </div>
    </div>

    <!-- 高级：容错 -->
    <details class="advanced">
      <summary>高级 · 容错</summary>
      <div class="seg ecc">
        <button
          class="seg-btn"
          :class="{ active: ecc === 'auto' }"
          type="button"
          title="按内容长度自动选择：不升版本的前提下尽量用更高容错"
          @click="emit('update:ecc', 'auto')"
        >
          自动
        </button>
        <button
          v-for="level in ECC_LEVELS"
          :key="level"
          class="seg-btn"
          :class="{ active: ecc === level }"
          type="button"
          :title="`强制 ${ECC_LABEL[level]}`"
          @click="emit('update:ecc', level)"
        >
          {{ level }}
        </button>
      </div>
      <p class="hint">
        自动策略：无 Logo 时在不增大版本的前提下优先 Q，否则 M；有 Logo 时优先 H。 带 Logo 时若 H
        装不下会自动降级，并在预览下方给出提示。
      </p>
    </details>

    <!-- 样式体检：颜色 / 边距 / 码点 / Logo 覆盖率 -->
    <ul v-if="styleIssues.length" class="checks">
      <li v-for="issue in styleIssues" :key="issue.code" class="check" :class="issue.level">
        <span
          class="check-tag"
          :class="{ danger: issue.level === 'danger', warning: issue.level === 'warning' }"
        >
          {{ issue.level === "danger" ? "阻止导出" : issue.level === "warning" ? "警告" : "提示" }}
        </span>
        {{ issue.message }}
      </li>
    </ul>
  </section>
</template>

<style scoped>
.style-panel {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  min-width: 0;
}
.section-title {
  margin: 0;
}

/* ---------- 颜色 ---------- */
.colors {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--kt-space-2);
}
.color-field {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}
.color-label {
  flex-shrink: 0;
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
}
.color-input {
  width: 30px;
  height: 24px;
  padding: 0;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  background: transparent;
  cursor: pointer;
}
.color-hex {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-xs);
}
.contrast {
  grid-column: 1 / -1;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.contrast.low {
  color: var(--kt-warning);
}
.contrast b {
  color: var(--kt-text);
  font-variant-numeric: tabular-nums;
}
.contrast.low b {
  color: var(--kt-warning);
}

/* ---------- 字段 ---------- */
.field {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
  min-width: 0;
}
.field-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--kt-space-2);
}
.field-label {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  color: var(--kt-text);
}
.field-value {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}
.range {
  width: 100%;
  accent-color: var(--kt-accent);
}
.hint {
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  color: var(--kt-text-muted);
}

.size-presets {
  display: flex;
  align-items: center;
  gap: var(--kt-space-1);
  flex-wrap: wrap;
}
.chip {
  padding: 2px 8px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  cursor: pointer;
}
.chip:hover {
  color: var(--kt-text);
  border-color: var(--kt-border-strong);
}
.chip.active {
  color: var(--kt-accent);
  border-color: var(--kt-accent);
  background: var(--kt-accent-soft);
}
.size-input {
  width: 82px;
  height: 26px;
  margin-left: auto;
}

/* ---------- 分段控件 ---------- */
.seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.seg-btn {
  flex: 1;
  padding: 4px 0;
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}
.seg-btn:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.seg-btn.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  font-weight: 600;
}
.seg-btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
.ecc .seg-btn {
  flex: 1;
}

/* ---------- Logo ---------- */
.logo-empty {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  flex-wrap: wrap;
}
.logo-loaded {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.logo-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}
.logo-thumb {
  width: 32px;
  height: 32px;
  object-fit: contain;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}
.logo-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
}
.msg {
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}
.msg.warning {
  color: var(--kt-warning);
}
.msg.danger {
  color: var(--kt-danger);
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

/* ---------- 高级 ---------- */
.advanced {
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  padding: var(--kt-space-2) var(--kt-space-3);
  background: var(--kt-surface-2);
}
.advanced summary {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  cursor: pointer;
  user-select: none;
}
.advanced summary:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.advanced .seg {
  margin: var(--kt-space-2) 0;
}

/* ---------- 样式体检 ---------- */
.checks {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
}
.check {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  color: var(--kt-text-dim);
}
.check.info {
  color: var(--kt-text-muted);
}
.check.warning {
  color: var(--kt-warning);
}
.check.danger {
  color: var(--kt-danger);
}
.check-tag {
  flex-shrink: 0;
  padding: 0 5px;
  font-size: 10px;
  line-height: 1.6;
  border: 1px solid currentColor;
  border-radius: var(--kt-radius-xs);
}
.check-tag.warning {
  color: var(--kt-warning);
}
.check-tag.danger {
  color: var(--kt-danger);
}
</style>
