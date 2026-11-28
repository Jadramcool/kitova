<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import LaunchConfigDrawer from "./LaunchConfigDrawer.vue";
import LaunchCommandPreview from "./LaunchCommandPreview.vue";
import {
  environmentOptionLabel,
  mergeSessionEnvironmentArgs,
  orderedEnvironmentNames,
  resolveSessionEnvironment,
} from "../../lib/sessionEnvironment";
import FlutterSdkPicker from "./FlutterSdkPicker.vue";
import type {
  FlutterSdkInfo,
  FlutterDevice,
  FlutterProject,
  LaunchConfigImport,
  PackagingEnvironmentProfile,
  RunMode,
} from "../../types";

const mode = defineModel<RunMode>("mode", { required: true });
const program = defineModel<string>("program", { required: true });
const args = defineModel<string>("args", { required: true });
const programArgs = defineModel<string>("programArgs", { required: true });
const request = defineModel<"launch" | "attach">("request", { required: true });
const attachUri = defineModel<string>("attachUri", { required: true });
const environment = defineModel<string>("environment", { required: true });
const autoHotReload = defineModel<boolean>("autoHotReload", { required: true });
const sdkPath = defineModel<string>("sdkPath", { required: true });

const props = defineProps<{
  project: FlutterProject;
  sdks: FlutterSdkInfo[];
  addingSdk: boolean;
  devices: FlutterDevice[];
  loading: boolean;
  selectedDeviceId: string;
  selectedDevice: FlutterDevice | null;
  launchImport: LaunchConfigImport | null;
  launchImportLoading: boolean;
  launchImportError: string;
  selectedLaunchConfigId: string;
  environmentProfiles: Record<string, PackagingEnvironmentProfile>;
  sessionEnv: Record<string, string>;
  noDebug: boolean;
  stopOnEntry: boolean;
  runViaFlutter: boolean;
  customTool: string;
}>();

const emit = defineEmits<{
  addSdk: [];
  refreshDevices: [];
  selectDevice: [id: string];
  importLaunch: [];
  applyLaunch: [id: string];
  revealLaunch: [];
  copyText: [text: string, label: string];
}>();

const modes: Array<{ id: RunMode; label: string; help: string }> = [
  { id: "debug", label: "Debug", help: "断点、变量与热重载" },
  { id: "profile", label: "Profile", help: "性能分析与真实运行" },
  { id: "release", label: "Release", help: "发布构建行为验证" },
];

const kindLabel = computed(() => {
  if (props.project.kind === "app") return "Flutter 应用";
  if (props.project.kind === "library") return "Flutter 库";
  return "工作区";
});

const selectedModeHelp = computed(
  () => modes.find((item) => item.id === mode.value)?.help ?? "",
);
const environmentNames = computed(() => orderedEnvironmentNames(props.environmentProfiles));
const currentEnvironment = computed(() =>
  resolveSessionEnvironment(environment.value, props.environmentProfiles),
);
const effectiveProgram = computed(() =>
  request.value === "launch" && currentEnvironment.value.target
    ? currentEnvironment.value.target
    : program.value,
);
const effectiveToolArgs = computed(() => {
  const toolArgs = args.value
    .split(/\r?\n/)
    .map((item) => item.trim())
    .filter(Boolean);
  return request.value === "launch"
    ? mergeSessionEnvironmentArgs(
        toolArgs,
        props.environmentProfiles,
        environment.value,
      )
    : toolArgs;
});
const effectiveToolArgsText = computed(() => effectiveToolArgs.value.join("\n"));
const environmentArgPreview = computed(() => {
  if (request.value === "attach") return "Attach 不注入环境参数";
  if (!currentEnvironment.value.name) return "不注入环境参数";
  const preview = currentEnvironment.value.target
    ? [`--target ${currentEnvironment.value.target}`]
    : [];
  return [...preview, ...currentEnvironment.value.args].join(" ");
});
const environmentHelp = computed(() => {
  if (request.value === "attach") return "Attach 复用已运行应用，不追加启动环境参数";
  if (!currentEnvironment.value.name) return "不注入；环境预设可在打包页维护";
  const details: string[] = [];
  if (currentEnvironment.value.target) details.push(`入口 ${currentEnvironment.value.target}`);
  if (currentEnvironment.value.profile?.flavor.trim()) {
    details.push(`Flavor ${currentEnvironment.value.profile.flavor.trim()}`);
  }
  const defineCount = currentEnvironment.value.args.filter((argument) =>
    argument.startsWith("--dart-define="),
  ).length;
  if (defineCount) details.push(`${defineCount} 个 Dart Define`);
  return details.length ? `自动应用：${details.join(" · ")}` : "已选择运行环境";
});
const launchConfigCount = computed(
  () => props.launchImport?.configurations.length ?? 0,
);
const latestArtifact = computed(
  () =>
    [...(props.project.artifacts ?? [])].sort(
      (left, right) => right.modifiedMs - left.modifiedMs,
    )[0] ?? null,
);
const artifactSummary = computed(() => {
  const artifacts = props.project.artifacts ?? [];
  if (!latestArtifact.value) return "尚未生成";
  return `${artifacts.length} 个 · ${latestArtifact.value.kind.toUpperCase()}`;
});
const appliedLaunchConfigName = computed(
  () =>
    props.launchImport?.configurations.find(
      (item) => item.id === props.selectedLaunchConfigId,
    )?.name ?? "项目草稿",
);
const launchDrawerOpen = shallowRef(false);
const launchTrigger = useTemplateRef<HTMLButtonElement>("launchTrigger");

watch(launchDrawerOpen, async (open) => {
  if (open) return;
  await nextTick();
  launchTrigger.value?.focus();
});

function stateLabel(): string {
  if (props.loading) return "正在识别设备";
  if (!props.devices.length) return "尚未发现设备";
  return `${props.devices.length} 个可用目标`;
}

function openLaunchDrawer() {
  launchDrawerOpen.value = true;
}

function applyLaunchConfig(id: string) {
  emit("applyLaunch", id);
  launchDrawerOpen.value = false;
}

function deviceLabel(device: FlutterDevice): string {
  const support = device.isSupported ? "" : "（不支持）";
  return `${device.name} · ${device.id} · ${device.platform}${support}`;
}
</script>

<template>
  <section class="project-workspace">
    <div class="run-stack">
      <section class="run-setup">
        <header class="panel-head">
          <div>
            <strong>启动配置</strong>
            <span>{{ stateLabel() }}</span>
            <span class="request-pill" :class="request">
              {{ request === "attach" ? "Attach" : "Launch" }}
            </span>
          </div>
          <button
            ref="launchTrigger"
            type="button"
            class="launch-config-button"
            :title="`当前启动来源：${appliedLaunchConfigName}；管理 VS Code launch.json`"
            aria-haspopup="dialog"
            @click="openLaunchDrawer"
          >
            launch.json
            <span>{{ launchConfigCount || "导入" }}</span>
          </button>
          <button type="button" :disabled="loading" @click="emit('refreshDevices')">
            {{ loading ? "识别中" : "刷新设备" }}
          </button>
        </header>

        <div class="setup-grid">
          <div class="request-field" role="group" aria-labelledby="request-label">
            <span id="request-label">启动方式</span>
            <div class="mode-segments">
              <button
                type="button"
                :class="{ active: request === 'launch' }"
                @click="request = 'launch'"
              >
                Launch
              </button>
              <button
                type="button"
                :class="{ active: request === 'attach' }"
                @click="request = 'attach'"
              >
                Attach
              </button>
            </div>
          </div>

          <label v-if="request === 'launch'" class="field device-field">
            <span>运行设备</span>
            <select
              :value="selectedDeviceId"
              :disabled="loading"
              @change="emit('selectDevice', ($event.target as HTMLSelectElement).value)"
            >
              <option value="" disabled>请选择设备</option>
              <option v-for="device in devices" :key="device.id" :value="device.id">
                {{ deviceLabel(device) }}
              </option>
            </select>
            <small v-if="!selectedDevice">没有可用设备时，请先启动模拟器或连接真机。</small>
          </label>

          <label v-else class="field attach-field">
            <span>VM Service URI</span>
            <input
              v-model="attachUri"
              placeholder="ws://127.0.0.1:port/token/ws"
              spellcheck="false"
            />
            <small>可从 Flutter 日志或其他 IDE 的已运行会话复制。</small>
          </label>

          <div class="mode-field" role="group" aria-labelledby="mode-label">
            <span id="mode-label">运行模式</span>
            <div class="mode-segments">
              <button
                v-for="item in modes"
                :key="item.id"
                type="button"
                :class="{ active: mode === item.id }"
                @click="mode = item.id"
              >
                {{ item.label }}
              </button>
            </div>
            <small>{{ selectedModeHelp }}</small>
          </div>

          <label class="field environment-field">
            <span>运行环境</span>
            <select v-model="environment" :disabled="request === 'attach'">
              <option value="">不注入（使用当前参数）</option>
              <option v-for="name in environmentNames" :key="name" :value="name">
                {{ environmentOptionLabel(name) }}
              </option>
            </select>
            <small :title="environmentHelp">{{ environmentHelp }}</small>
          </label>

          <label class="field program-field">
            <span>入口文件</span>
            <input
              :value="effectiveProgram"
              :disabled="request === 'launch' && Boolean(currentEnvironment.target)"
              :placeholder="request === 'launch' && currentEnvironment.target ? currentEnvironment.target : '默认 lib/main.dart'"
              @input="program = ($event.target as HTMLInputElement).value"
            />
            <small
              v-if="request === 'launch' && currentEnvironment.target"
              :title="currentEnvironment.target"
            >
              已由 {{ currentEnvironment.name }} 环境覆盖
            </small>
          </label>

          <FlutterSdkPicker
            class="sdk-field"
            v-model="sdkPath"
            :sdks="sdks"
            :adding="addingSdk"
            @add="emit('addSdk')"
          />

          <label class="toggle-field">
            <span>热重载</span>
            <span class="toggle-control">
              <input v-model="autoHotReload" type="checkbox" />
              保存后自动热重载
            </span>
          </label>

          <div class="environment-preview">
            <span>环境参数</span>
            <code :title="environmentArgPreview">{{ environmentArgPreview }}</code>
          </div>

          <label class="field args-field">
            <span>Flutter 工具参数</span>
            <textarea
              v-model="args"
              rows="2"
              spellcheck="false"
              placeholder="每行一个 toolArgs，例如：&#10;--flavor&#10;production"
            />
          </label>

          <label class="field program-args-field">
            <span>应用参数</span>
            <textarea
              v-model="programArgs"
              rows="2"
              spellcheck="false"
              placeholder="每行一个程序参数"
            />
          </label>
        </div>

        <LaunchCommandPreview
          :request="request"
          :cwd="project.path"
          :device-id="selectedDeviceId"
          :mode="mode"
          :program="effectiveProgram"
          :sdk-path="sdkPath"
          :tool-args="effectiveToolArgsText"
          :program-args="programArgs"
          :attach-uri="attachUri"
          :env="sessionEnv"
          :no-debug="noDebug"
          :stop-on-entry="stopOnEntry"
          :run-via-flutter="runViaFlutter"
          :custom-tool="customTool"
          @copy="emit('copyText', $event, '已复制启动命令')"
        />

        <footer class="setup-note">
          <span aria-hidden="true">F5</span>
          使用右上角主操作启动调试；Launch 配置会覆盖当前草稿字段。
        </footer>
      </section>
    </div>

    <aside class="project-summary">
      <header class="panel-head">
        <div>
          <strong>工程状态</strong>
          <span>{{ kindLabel }}</span>
        </div>
      </header>

      <dl class="summary-list">
        <div>
          <dt>项目路径</dt>
          <dd :title="project.path">{{ project.path }}</dd>
        </div>
        <div>
          <dt>工程版本</dt>
          <dd>{{ project.version || "未声明" }}</dd>
        </div>
        <div>
          <dt>Git 分支</dt>
          <dd>{{ project.git.branch || (project.git.isRepo ? "detached" : "非 Git 工程") }}</dd>
        </div>
        <div>
          <dt>工作区</dt>
          <dd :class="{ warning: project.git.dirty > 0, success: project.git.dirty === 0 }">
            {{ project.git.isRepo ? (project.git.dirty ? project.git.dirty + " 个变更" : "干净") : "—" }}
          </dd>
        </div>
        <div>
          <dt>Windows</dt>
          <dd>{{ project.hasWindows ? "已启用" : "未配置" }}</dd>
        </div>
        <div>
          <dt>打包产物</dt>
          <dd :title="latestArtifact?.name">{{ artifactSummary }}</dd>
        </div>
      </dl>

      <section class="summary-block">
        <strong>测试与调试</strong>
        <p>从左侧打开测试文件，或启动应用后在会话内切换日志、调试器和 DevTools。</p>
      </section>
    </aside>

    <LaunchConfigDrawer
      v-if="launchDrawerOpen"
      :import-data="launchImport"
      :selected-id="selectedLaunchConfigId"
      :loading="launchImportLoading"
      :error="launchImportError"
      @close="launchDrawerOpen = false"
      @import="emit('importLaunch')"
      @apply="applyLaunchConfig"
      @reveal="emit('revealLaunch')"
    />
  </section>
</template>

<style scoped>
.project-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(0, 1.5fr) minmax(250px, 0.75fr);
  gap: 8px;
  overflow: hidden;
}

.run-stack {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.run-stack > .run-setup {
  flex: 1;
}

.run-setup,
.project-summary {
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
  min-height: 42px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 11px;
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

.panel-head button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.panel-head button:hover:not(:disabled) {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.panel-head .launch-config-button {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
}

.launch-config-button span {
  min-width: 17px;
  padding: 1px 4px;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  text-align: center;
}

.setup-grid {
  min-height: 0;
  flex: 1 1 auto;
  display: grid;
  grid-template-columns: minmax(200px, 1fr) minmax(220px, 1fr);
  grid-template-rows: auto auto auto auto minmax(108px, 1fr);
  align-items: start;
  align-content: stretch;
  gap: 13px 12px;
  overflow-y: auto;
  padding: 13px 12px;
}

.field,
.mode-field,
.request-field,
.toggle-field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field > span,
.mode-field > span,
.request-field > span,
.toggle-field > span:first-child {
  display: block;
  min-height: 17px;
  line-height: 1.45;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field select,
.field input,
.field textarea {
  width: 100%;
  min-width: 0;
  box-sizing: border-box;
  padding: 6px 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.field small {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mode-field {
  margin: 0;
  padding: 0;
  border: 0;
}

.request-field {
  margin: 0;
  padding: 0;
  border: 0;
}

.mode-segments {
  display: flex;
  align-items: stretch;
  gap: 2px;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.mode-segments button {
  min-height: 27px;
  flex: 1;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.mode-segments button.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  box-shadow: 0 1px 3px color-mix(in srgb, var(--kt-text) 10%, transparent);
  font-weight: 650;
}

.mode-field small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.toggle-control {
  min-height: 31px;
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.request-field {
  grid-column: 1;
  grid-row: 1;
}

.device-field,
.attach-field {
  grid-column: 2;
  grid-row: 1;
}

.mode-field {
  grid-column: 1;
  grid-row: 2;
}

.environment-field {
  grid-column: 2;
  grid-row: 2;
}

.program-field {
  grid-column: 1;
  grid-row: 3;
}

.sdk-field {
  grid-column: 2;
  grid-row: 3;
}

.toggle-field {
  grid-column: 1;
  grid-row: 4;
}

.environment-preview {
  min-width: 0;
  grid-column: 2;
  grid-row: 4;
  display: flex;
  flex-direction: column;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.environment-preview > span {
  min-height: 17px;
  line-height: 1.45;
}

.environment-preview code {
  min-width: 0;
  min-height: 31px;
  box-sizing: border-box;
  overflow: hidden;
  padding: 6px 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.args-field {
  grid-column: 1;
  grid-row: 5;
  align-self: stretch;
}

.args-field textarea {
  flex: 1;
  min-height: 108px;
  resize: none;
  font-family: var(--kt-font-mono);
  line-height: 1.5;
}

.program-args-field {
  grid-column: 2;
  grid-row: 5;
  align-self: stretch;
}

.program-args-field textarea {
  flex: 1;
  min-height: 108px;
  resize: none;
  font-family: var(--kt-font-mono);
  line-height: 1.5;
}

.request-pill {
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
}

.request-pill.attach {
  color: var(--kt-warning);
}

.setup-note {
  min-height: 34px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 12px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.setup-note span {
  padding: 1px 5px;
  color: var(--kt-text-dim);
  border: 1px solid var(--kt-border);
  border-radius: 3px;
  font-family: var(--kt-font-mono);
}

.summary-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  margin: 0;
  padding: 7px 11px 11px;
}

.summary-list > div {
  display: grid;
  grid-template-columns: 74px minmax(0, 1fr);
  gap: 8px;
  padding: 9px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 70%, transparent);
}

.summary-list > div:last-child {
  border-bottom: 0;
}

.summary-list dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.summary-list dd {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.summary-list dd.warning {
  color: var(--kt-warning);
}

.summary-list dd.success {
  color: var(--kt-success);
}

.summary-block {
  padding: 10px 11px;
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
}

.summary-block strong {
  font-size: var(--kt-fs-xs);
}

.summary-block p {
  margin: 5px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

button:disabled {
  cursor: default;
  opacity: 0.45;
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1080px) {
  .project-workspace {
    grid-template-columns: minmax(0, 1fr) 244px;
  }

  .setup-grid {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: none;
    align-content: start;
  }

  .request-field,
  .device-field,
  .attach-field,
  .mode-field,
  .environment-field,
  .program-field,
  .sdk-field,
  .toggle-field,
  .environment-preview,
  .args-field,
  .program-args-field {
    grid-column: 1;
    grid-row: auto;
  }
}
</style>
