<script setup lang="ts">
import { COMPRESSION_LEVEL_QUALITY } from "../types";
import type {
  CompressionLevel,
  CropAspect,
  ImageSettings,
  WatermarkPosition,
} from "../types";

const model = defineModel<ImageSettings>({ required: true });
const props = defineProps<{
  qualityEnabled: boolean;
}>();

const emit = defineEmits<{
  "crop-aspect": [aspect: CropAspect];
  "reset-crop": [];
  "reset-settings": [];
}>();

const aspects: { id: CropAspect; label: string }[] = [
  { id: "free", label: "自由" },
  { id: "1:1", label: "1:1" },
  { id: "4:3", label: "4:3" },
  { id: "3:2", label: "3:2" },
  { id: "16:9", label: "16:9" },
  { id: "9:16", label: "9:16" },
];

const positions: { id: WatermarkPosition; label: string }[] = [
  { id: "top-left", label: "左上" },
  { id: "top", label: "上" },
  { id: "top-right", label: "右上" },
  { id: "left", label: "左" },
  { id: "center", label: "中" },
  { id: "right", label: "右" },
  { id: "bottom-left", label: "左下" },
  { id: "bottom", label: "下" },
  { id: "bottom-right", label: "右下" },
];

const compressionLevels: {
  id: Exclude<CompressionLevel, "custom">;
  label: string;
}[] = [
  { id: "light", label: "高画质" },
  { id: "balanced", label: "均衡" },
  { id: "strong", label: "强压缩" },
  { id: "extreme", label: "极限" },
];

function chooseCompressionLevel(level: Exclude<CompressionLevel, "custom">) {
  model.value.compressionLevel = level;
  model.value.quality = COMPRESSION_LEVEL_QUALITY[level];
}

function onQualityInput() {
  const preset = compressionLevels.find(
    (level) => Math.abs(COMPRESSION_LEVEL_QUALITY[level.id] - model.value.quality) < 0.005,
  );
  model.value.compressionLevel = preset?.id ?? "custom";
}

function toggleResize() {
  model.value.resizeEnabled = !model.value.resizeEnabled;
  if (model.value.resizeEnabled && model.value.resizeMode === "none") {
    model.value.resizeMode = "percent";
  }
}
</script>

<template>
  <aside class="settings-panel" aria-label="图片处理设置">
    <header class="settings-head">
      <div>
        <strong>处理设置</strong>
        <span>批量应用到选中图片</span>
      </div>
      <button type="button" title="恢复默认设置" @click="emit('reset-settings')">重置</button>
    </header>

    <div class="settings-scroll">
      <section class="setting-group">
        <h2>输出格式</h2>
        <label class="field">
          <span>格式</span>
          <select v-model="model.format">
            <option value="keep">保持原格式</option>
            <option value="png">PNG</option>
            <option value="jpeg">JPEG</option>
            <option value="webp">WebP</option>
          </select>
        </label>
        <label v-if="model.format === 'jpeg' || model.format === 'keep'" class="field">
          <span>透明区域背景色</span>
          <div class="background-field">
            <input v-model="model.backgroundColor" type="color" />
            <code>{{ model.backgroundColor.toUpperCase() }}</code>
            <small>仅在输出 JPEG 时用于填充透明区域</small>
          </div>
        </label>
      </section>

      <section class="setting-group">
        <div class="group-title-row">
          <h2>压缩</h2>
          <button
            class="section-switch"
            :class="{ on: model.compressionEnabled }"
            type="button"
            role="switch"
            :aria-checked="model.compressionEnabled"
            aria-label="启用图片压缩"
            @click="model.compressionEnabled = !model.compressionEnabled"
          >
            <span class="knob" aria-hidden="true" />
          </button>
        </div>
        <template v-if="model.compressionEnabled">
          <label class="field">
            <span>画质</span>
            <div class="range-field">
              <input
                v-model.number="model.quality"
                type="range"
                min="0.1"
                max="1"
                step="0.01"
                :disabled="!props.qualityEnabled"
                :aria-valuetext="`${Math.round(model.quality * 100)}%`"
                @input="onQualityInput"
              />
              <b>{{ Math.round(model.quality * 100) }}%</b>
            </div>
          </label>
          <div
            class="field compression-field"
            :class="{ disabled: !props.qualityEnabled }"
            role="group"
            aria-labelledby="compression-level-label"
          >
            <span id="compression-level-label">压缩程度</span>
            <div class="compression-grid">
              <button
                v-for="level in compressionLevels"
                :key="level.id"
                type="button"
                :class="{ active: model.compressionLevel === level.id }"
                :aria-pressed="model.compressionLevel === level.id"
                :disabled="!props.qualityEnabled"
                @click="chooseCompressionLevel(level.id)"
              >
                {{ level.label }}
              </button>
            </div>
            <small class="compression-note">
              {{
                model.compressionLevel === "custom"
                  ? `自定义画质 ${Math.round(model.quality * 100)}%`
                  : `${compressionLevels.find((level) => level.id === model.compressionLevel)?.label} · ${Math.round(model.quality * 100)}%`
              }}
            </small>
          </div>
          <p class="field-note">
            {{
              !props.qualityEnabled
                ? "当前输出使用无损编码，压缩档位暂不生效。"
                : "重新编码会移除 EXIF、GPS 等元数据；GIF 只保留第一帧。"
            }}
          </p>
        </template>
        <p v-else class="field-note">
          关闭时不主动降低画质，JPEG / WebP 按 100% 画质编码。
        </p>
      </section>

      <section class="setting-group">
        <div class="group-title-row">
          <h2>尺寸</h2>
          <button
            class="section-switch"
            :class="{ on: model.resizeEnabled }"
            type="button"
            role="switch"
            :aria-checked="model.resizeEnabled"
            aria-label="启用尺寸调整"
            @click="toggleResize"
          >
            <span class="knob" aria-hidden="true" />
          </button>
        </div>
        <template v-if="model.resizeEnabled">
          <label class="field">
            <span>缩放方式</span>
            <select v-model="model.resizeMode">
              <option value="percent">按百分比</option>
              <option value="long-edge">限制长边</option>
              <option value="exact">指定画布尺寸</option>
            </select>
          </label>
          <div v-if="model.resizeMode === 'percent'" class="field-grid two compact">
            <label class="field">
              <span>缩放比例</span>
              <div class="suffix-input">
                <input v-model.number="model.resizePercent" type="number" min="1" max="400" />
                <em>%</em>
              </div>
            </label>
            <label class="check-field">
              <input v-model="model.allowUpscale" type="checkbox" />
              允许放大
            </label>
          </div>
          <div v-else-if="model.resizeMode === 'long-edge'" class="field-grid two compact">
            <label class="field">
              <span>长边像素</span>
              <div class="suffix-input">
                <input v-model.number="model.resizeLongEdge" type="number" min="1" max="16384" />
                <em>px</em>
              </div>
            </label>
            <label class="check-field">
              <input v-model="model.allowUpscale" type="checkbox" />
              允许放大
            </label>
          </div>
          <template v-else-if="model.resizeMode === 'exact'">
            <div class="field-grid two compact">
              <label class="field">
                <span>宽度</span>
                <div class="suffix-input">
                  <input v-model.number="model.resizeWidth" type="number" min="1" max="16384" />
                  <em>px</em>
                </div>
              </label>
              <label class="field">
                <span>高度</span>
                <div class="suffix-input">
                  <input v-model.number="model.resizeHeight" type="number" min="1" max="16384" />
                  <em>px</em>
                </div>
              </label>
            </div>
            <label class="field">
              <span>画布适配</span>
              <select v-model="model.resizeFit">
                <option value="contain">完整显示，留边</option>
                <option value="cover">铺满画布，居中裁切</option>
                <option value="stretch">拉伸到画布</option>
              </select>
            </label>
          </template>
        </template>
        <p v-else class="field-note">关闭时保持图片原始尺寸。</p>
      </section>

      <section class="setting-group">
        <div class="group-title-row">
          <h2>旋转与翻转</h2>
          <button
            class="section-switch"
            :class="{ on: model.transformEnabled }"
            type="button"
            role="switch"
            :aria-checked="model.transformEnabled"
            aria-label="启用旋转与翻转"
            @click="model.transformEnabled = !model.transformEnabled"
          >
            <span class="knob" aria-hidden="true" />
          </button>
        </div>
        <template v-if="model.transformEnabled">
          <div class="segmented four">
            <button
              v-for="angle in [0, 90, 180, 270]"
              :key="angle"
              type="button"
              :class="{ active: model.rotation === angle }"
              @click="model.rotation = angle as 0 | 90 | 180 | 270"
            >
              {{ angle }}°
            </button>
          </div>
          <div class="toggle-line">
            <button
              type="button"
              class="toggle-button"
              :class="{ active: model.flipX }"
              :aria-pressed="model.flipX"
              @click="model.flipX = !model.flipX"
            >
              水平翻转
            </button>
            <button
              type="button"
              class="toggle-button"
              :class="{ active: model.flipY }"
              :aria-pressed="model.flipY"
              @click="model.flipY = !model.flipY"
            >
              垂直翻转
            </button>
          </div>
        </template>
        <p v-else class="field-note">关闭时不旋转或翻转图片。</p>
      </section>

      <section class="setting-group">
        <div class="group-title-row">
          <h2>裁剪</h2>
          <button
            class="section-switch"
            :class="{ on: model.cropEnabled }"
            type="button"
            role="switch"
            :aria-checked="model.cropEnabled"
            aria-label="启用裁剪"
            @click="model.cropEnabled = !model.cropEnabled"
          >
            <span class="knob" aria-hidden="true" />
          </button>
        </div>
        <template v-if="model.cropEnabled">
          <div class="segmented wrap">
            <button
              v-for="aspect in aspects"
              :key="aspect.id"
              type="button"
              :class="{ active: model.cropAspect === aspect.id }"
              @click="emit('crop-aspect', aspect.id)"
            >
              {{ aspect.label }}
            </button>
          </div>
          <div class="group-action">
            <span>在中间预览区拖拽可重新框选</span>
            <button type="button" @click="emit('reset-crop')">全图</button>
          </div>
        </template>
      </section>

      <section class="setting-group">
        <div class="group-title-row">
          <h2>文字水印</h2>
          <button
            class="section-switch"
            :class="{ on: model.watermarkEnabled }"
            type="button"
            role="switch"
            :aria-checked="model.watermarkEnabled"
            aria-label="启用文字水印"
            @click="model.watermarkEnabled = !model.watermarkEnabled"
          >
            <span class="knob" aria-hidden="true" />
          </button>
        </div>
        <template v-if="model.watermarkEnabled">
          <label class="field">
            <span>水印文字</span>
            <input v-model="model.watermarkText" type="text" maxlength="120" placeholder="Kitova" />
          </label>
          <div class="field-grid two compact">
            <label class="field">
              <span>字号</span>
              <div class="suffix-input">
                <input v-model.number="model.watermarkScale" type="number" min="1" max="20" />
                <em>%</em>
              </div>
            </label>
            <label class="field">
              <span>不透明度</span>
              <div class="range-field">
                <input v-model.number="model.watermarkOpacity" type="range" min="0.05" max="1" step="0.05" />
                <b>{{ Math.round(model.watermarkOpacity * 100) }}%</b>
              </div>
            </label>
          </div>
          <div class="watermark-row">
            <div class="position-grid" aria-label="水印位置">
              <button
                v-for="position in positions"
                :key="position.id"
                type="button"
                :class="{ active: model.watermarkPosition === position.id }"
                :title="position.label"
                :aria-label="position.label"
                @click="model.watermarkPosition = position.id"
              >
                <span aria-hidden="true" />
              </button>
            </div>
            <label class="color-field">
              <span>颜色</span>
              <input v-model="model.watermarkColor" type="color" />
            </label>
          </div>
        </template>
      </section>

      <section class="setting-group">
        <h2>文件命名</h2>
        <label class="field">
          <span>命名方式</span>
          <select v-model="model.namingMode">
            <option value="suffix">原名 + 后缀</option>
            <option value="template">自定义模板</option>
            <option value="sequence">流水号</option>
          </select>
        </label>
        <label v-if="model.namingMode === 'suffix'" class="field">
          <span>文件名后缀</span>
          <input v-model="model.nameSuffix" type="text" maxlength="32" placeholder="-min" />
        </label>
        <label v-else-if="model.namingMode === 'template'" class="field">
          <span>模板</span>
          <input v-model="model.nameTemplate" type="text" maxlength="100" />
        </label>
        <div v-else class="field-grid two compact">
          <label class="field">
            <span>起始序号</span>
            <input v-model.number="model.sequenceStart" type="number" min="0" max="99999" />
          </label>
          <div class="field-note align-end">按队列顺序补零到三位</div>
        </div>
        <p v-if="model.namingMode === 'template'" class="field-note">
          可用变量：{name}、{index}、{width}、{height}、{format}
        </p>
      </section>
    </div>
  </aside>
</template>

<style scoped>
.settings-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.settings-head {
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--kt-border);
}

.settings-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.settings-head strong {
  font-size: var(--kt-fs-sm);
}

.settings-head span,
.field-note {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.settings-head > button,
.group-action button {
  min-height: 28px;
  padding: 3px 6px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.settings-head > button:hover,
.group-action button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.settings-scroll {
  min-height: 0;
  overflow-y: auto;
  padding: 0 13px 18px;
}

.setting-group {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px 0;
  border-bottom: 1px solid var(--kt-border);
}

.setting-group:last-child {
  border-bottom: 0;
}

.setting-group h2 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
  letter-spacing: 0.04em;
}

.group-title-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field > span,
.color-field > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.field input[type="text"],
.field input[type="number"],
.field select {
  width: 100%;
  min-width: 0;
  height: 29px;
  padding: 0 7px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font: inherit;
  font-size: var(--kt-fs-sm);
}

.background-field {
  min-height: 29px;
  display: flex;
  align-items: center;
  gap: 8px;
}

.background-field input {
  width: 36px;
  height: 29px;
  flex: 0 0 36px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

.background-field code {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.background-field small {
  margin-left: auto;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-align: right;
}

.field input:focus,
.field select:focus,
input[type="range"]:focus-visible,
button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.field-grid {
  display: grid;
  gap: 8px;
}

.field-grid.two {
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
}

.field-grid.compact {
  align-items: end;
}

.range-field {
  display: flex;
  align-items: center;
  gap: 6px;
}

.range-field input {
  min-width: 0;
  flex: 1;
  accent-color: var(--kt-accent);
}

.range-field b {
  width: 32px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 500;
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.suffix-input {
  position: relative;
}

.suffix-input input {
  padding-right: 25px !important;
}

.suffix-input em {
  position: absolute;
  right: 7px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-style: normal;
  pointer-events: none;
}

.check-field {
  min-height: 29px;
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
}

.check-field input,
.switch input {
  accent-color: var(--kt-accent);
}

.field-note {
  margin: -2px 0 0;
}

.compression-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 5px;
}

.compression-grid button {
  height: 30px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.compression-grid button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.compression-grid button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 48%, var(--kt-border));
  font-weight: 600;
}

.compression-grid button:disabled {
  cursor: default;
  opacity: 0.45;
}

.compression-note {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.align-end {
  align-self: center;
  margin: 0;
}

.segmented {
  display: grid;
  gap: 3px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.segmented.four {
  grid-template-columns: repeat(4, minmax(0, 1fr));
}

.segmented.wrap {
  grid-template-columns: repeat(3, minmax(0, 1fr));
}

.segmented button {
  height: 30px;
  padding: 0 4px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 4px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.segmented button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.segmented button.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  font-weight: 650;
}

.toggle-line {
  display: flex;
  gap: 6px;
}

.toggle-button {
  flex: 1;
  height: 30px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.toggle-button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 45%, var(--kt-border));
}

.section-switch {
  position: relative;
  width: 34px;
  height: 20px;
  flex: 0 0 34px;
  padding: 0;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  cursor: pointer;
  transition:
    background var(--kt-dur) var(--kt-ease),
    border-color var(--kt-dur) var(--kt-ease);
}

.section-switch .knob {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 14px;
  height: 14px;
  background: var(--kt-text-muted);
  border-radius: var(--kt-radius-full);
  transition:
    left var(--kt-dur) var(--kt-ease),
    background var(--kt-dur) var(--kt-ease);
}

.section-switch:hover {
  border-color: var(--kt-border-strong);
}

.section-switch.on {
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.section-switch.on .knob {
  left: 16px;
  background: var(--kt-accent);
}

.section-switch:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.group-action {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.watermark-row {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
}

.position-grid {
  width: 80px;
  height: 80px;
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 2px;
  padding: 3px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.position-grid button {
  display: grid;
  place-items: center;
  background: transparent;
  border: 0;
  border-radius: 2px;
  cursor: pointer;
}

.position-grid button span {
  width: 5px;
  height: 5px;
  background: var(--kt-text-muted);
  border-radius: 50%;
  opacity: 0.55;
}

.position-grid button:hover,
.position-grid button.active {
  background: var(--kt-accent-soft);
}

.position-grid button.active span {
  width: 8px;
  height: 8px;
  background: var(--kt-accent);
  border-color: var(--kt-accent);
}

.color-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.color-field input {
  width: 36px;
  height: 29px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

@media (max-height: 680px) {
  .setting-group {
    padding: 11px 0;
    gap: 8px;
  }
}
</style>
