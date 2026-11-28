<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import type {
  LaunchConfigImport,
  LaunchConfiguration,
} from "../../types";

const props = defineProps<{
  importData: LaunchConfigImport | null;
  selectedId: string;
  loading: boolean;
  error: string;
  dismissible?: boolean;
}>();

const emit = defineEmits<{
  close: [];
  import: [];
  apply: [id: string];
  reveal: [];
}>();

const showDiagnostics = shallowRef(false);
const previewId = shallowRef("");
const selected = computed<LaunchConfiguration | null>(
  () =>
    props.importData?.configurations.find(
      (item) => item.id === (previewId.value || props.selectedId),
    ) ??
    props.importData?.configurations.find((item) => item.id === props.selectedId) ??
    props.importData?.configurations[0] ??
    null,
);
const warningCount = computed(
  () => selected.value?.warnings.length ?? 0,
);
const configSummary = computed(() => {
  if (!props.importData) return "尚未导入";
  return `${props.importData.configurations.length} 个配置`;
});

watch(
  () => props.importData?.importedAt,
  () => {
    previewId.value = "";
    showDiagnostics.value = false;
  },
);

function modeLabel(mode: string): string {
  return mode.charAt(0).toUpperCase() + mode.slice(1);
}
</script>

<template>
  <section class="launch-panel">
    <header class="panel-head">
      <div>
        <strong>VS Code Launch 配置</strong>
        <span>{{ configSummary }}</span>
      </div>
      <button
        v-if="importData"
        type="button"
        :disabled="loading"
        @click="emit('reveal')"
      >
        打开文件
      </button>
      <button type="button" class="import-button" :disabled="loading" @click="emit('import')">
        {{ loading ? "导入中" : importData ? "重新导入" : "导入 launch.json" }}
      </button>
      <button
        v-if="dismissible"
        type="button"
        class="close-button"
        data-drawer-close
        aria-label="关闭 Launch 配置"
        title="关闭"
        @click="emit('close')"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" />
        </svg>
      </button>
    </header>

    <div v-if="error" class="launch-empty">
      <span aria-hidden="true">JSONC</span>
      <strong>无法导入 launch.json</strong>
      <p>{{ error }}</p>
      <button type="button" :disabled="loading" @click="emit('import')">重试</button>
    </div>

    <div v-else-if="!importData" class="launch-empty">
      <span aria-hidden="true">LAUNCH</span>
      <strong>读取项目中的 .vscode/launch.json</strong>
      <p>支持多配置、JSONC 注释、launch / attach、envFile、toolArgs 与字段兼容诊断。</p>
      <button type="button" :disabled="loading" @click="emit('import')">
        {{ loading ? "正在导入" : "选择 launch.json" }}
      </button>
    </div>

    <div v-else-if="!selected" class="launch-empty">
      <span aria-hidden="true">0</span>
      <strong>没有启动配置</strong>
      <p>launch.json 中没有 `configurations` 项。</p>
    </div>

    <div v-else class="launch-body">
      <nav class="configuration-list" aria-label="导入的启动配置">
        <button
          v-for="config in importData.configurations"
          :key="config.id"
          type="button"
          class="configuration-row"
          :class="{ active: config.id === selected.id }"
          :title="config.name"
          @click="previewId = config.id"
        >
          <span class="request-mark" :class="config.request">
            {{ config.request === "attach" ? "ATTACH" : "LAUNCH" }}
          </span>
          <span class="configuration-copy">
            <strong>{{ config.name }}</strong>
            <small>
              {{ config.type }} · {{ modeLabel(config.mode) }}
              <template v-if="config.deviceId"> · {{ config.deviceId }}</template>
            </small>
          </span>
          <span v-if="config.warnings.length" class="warning-count">
            {{ config.warnings.length }}
          </span>
          <span v-if="config.id === selectedId" class="applied-mark">已应用</span>
        </button>
      </nav>

      <section class="configuration-detail">
        <header>
          <div>
            <strong>{{ selected.name }}</strong>
            <span>{{ selected.request }} · {{ selected.type }}</span>
          </div>
          <button
            type="button"
            class="apply-button"
            :disabled="!selected.applicable"
            :title="selected.applicable ? '应用到当前项目启动配置' : '该配置不是可执行的 Dart/Flutter 配置'"
            @click="emit('apply', selected.id)"
          >
            应用配置
          </button>
        </header>

        <dl class="configuration-fields">
          <div>
            <dt>模式</dt>
            <dd>{{ modeLabel(selected.mode) }}</dd>
          </div>
          <div>
            <dt>入口</dt>
            <dd :title="selected.program">{{ selected.program || "默认 lib/main.dart" }}</dd>
          </div>
          <div>
            <dt>工作目录</dt>
            <dd :title="selected.cwd">{{ selected.cwd }}</dd>
          </div>
          <div>
            <dt>参数</dt>
            <dd>
              {{ selected.toolArgs.length }} toolArgs · {{ selected.args.length }} args ·
              {{ Object.keys(selected.env).length }} env
            </dd>
          </div>
          <div v-if="selected.vmServiceUri">
            <dt>VM Service</dt>
            <dd :title="selected.vmServiceUri">{{ selected.vmServiceUri }}</dd>
          </div>
        </dl>

        <div class="diagnostics-summary">
          <button
            type="button"
            :disabled="!selected.warnings.length"
            :aria-expanded="showDiagnostics"
            @click="showDiagnostics = !showDiagnostics"
          >
            {{ warningCount ? `${warningCount} 条兼容提示` : "全部字段可直接应用" }}
          </button>
          <span v-if="selected.unsupportedFields.length">
            {{ selected.unsupportedFields.length }} 个未应用字段已保留原始值
          </span>
        </div>

        <div v-if="showDiagnostics && selected.warnings.length" class="diagnostics-list">
          <div v-for="issue in selected.warnings" :key="`${issue.field}-${issue.message}`">
            <code v-if="issue.field">{{ issue.field }}</code>
            <span>{{ issue.message }}</span>
          </div>
        </div>
      </section>
    </div>

    <footer v-if="importData" class="launch-footer">
      <span :title="importData.path">{{ importData.path }}</span>
      <span v-if="importData.compounds.length">{{ importData.compounds.length }} 个 compound</span>
      <span v-if="importData.inputs.length">{{ importData.inputs.length }} 个 input</span>
    </footer>
  </section>
</template>

<style scoped>
.launch-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.panel-head {
  min-height: 38px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 8px 0 11px;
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

.panel-head button,
.launch-empty button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.panel-head .import-button {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.panel-head .close-button {
  width: 27px;
  flex: 0 0 27px;
  display: grid;
  place-items: center;
  padding: 0;
}

.close-button svg {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-width: 1.5;
}

.panel-head button:hover:not(:disabled),
.launch-empty button:hover:not(:disabled) {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.launch-body {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(220px, 0.85fr) minmax(0, 1.15fr);
  overflow: hidden;
}

.configuration-list {
  min-height: 0;
  overflow-y: auto;
  padding: 5px;
  border-right: 1px solid var(--kt-border);
}

.configuration-row {
  width: 100%;
  min-width: 0;
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 7px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

.configuration-row:hover {
  background: var(--kt-surface-hover);
}

.configuration-row.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border));
}

.request-mark {
  flex: 0 0 auto;
  padding: 1px 4px;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 3px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.request-mark.attach {
  color: var(--kt-warning);
}

.configuration-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.configuration-copy strong,
.configuration-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.configuration-copy strong {
  font-size: var(--kt-fs-xs);
}

.configuration-copy small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.warning-count {
  min-width: 18px;
  padding: 1px 4px;
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-warning) 10%, var(--kt-surface));
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-align: center;
}

.applied-mark {
  color: var(--kt-success);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.configuration-detail {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow-y: auto;
}

.configuration-detail > header {
  min-height: 42px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.configuration-detail > header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 7px;
}

.configuration-detail > header strong {
  min-width: 0;
  overflow: hidden;
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.configuration-detail > header span {
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.apply-button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  font-weight: 650;
}

.configuration-fields {
  margin: 0;
  padding: 5px 10px;
}

.configuration-fields > div {
  display: grid;
  grid-template-columns: 68px minmax(0, 1fr);
  gap: 8px;
  padding: 6px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 65%, transparent);
}

.configuration-fields > div:last-child {
  border-bottom: 0;
}

.configuration-fields dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.configuration-fields dd {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.diagnostics-summary {
  min-height: 30px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-top: 1px solid var(--kt-border);
}

.diagnostics-summary button {
  padding: 2px 5px;
  color: var(--kt-warning);
  background: transparent;
  border: 0;
  border-radius: 3px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.diagnostics-summary button:disabled {
  color: var(--kt-success);
  cursor: default;
}

.diagnostics-summary span {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.diagnostics-list {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 6px 9px 8px;
  background: color-mix(in srgb, var(--kt-warning) 6%, var(--kt-surface));
  border-top: 1px solid color-mix(in srgb, var(--kt-warning) 24%, var(--kt-border));
}

.diagnostics-list > div {
  display: flex;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.diagnostics-list code {
  flex: 0 0 auto;
  color: var(--kt-warning);
  font-family: var(--kt-font-mono);
}

.launch-empty {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 16px;
  color: var(--kt-text-muted);
  text-align: center;
}

.launch-empty > span {
  padding: 5px 8px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 6px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.launch-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.launch-empty p {
  max-width: 460px;
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.launch-footer {
  min-height: 28px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 10px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.launch-footer span:first-child {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

button:disabled {
  cursor: default;
  opacity: 0.42;
}

button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1080px) {
  .launch-body {
    grid-template-columns: minmax(200px, 0.9fr) minmax(0, 1.1fr);
  }
}
</style>
