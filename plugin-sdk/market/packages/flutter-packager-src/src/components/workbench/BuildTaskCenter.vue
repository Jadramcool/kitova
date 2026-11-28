<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { formatElapsed, formatTaskState } from "../../lib/presentation";
import type {
  FlutterProject,
  RunLine,
  TaskSnapshot,
} from "../../types";

const props = defineProps<{
  project: FlutterProject;
  activeTask: TaskSnapshot | null;
  lines: RunLine[];
  sdkPath: string;
  projectVersion: string;
}>();

const emit = defineEmits<{
  start: [payload: { target: string; args: string[]; outputDirectory: string }];
  cancel: [];
  remove: [task: TaskSnapshot];
  reveal: [path: string];
  clearLogs: [];
}>();

const target = shallowRef("windows");
const argsText = shallowRef("--release");
const outputDirectory = shallowRef("");
const logSearch = shallowRef("");
const consoleEl = useTemplateRef<HTMLElement>("console");

const targets = [
  { id: "windows", label: "Windows", args: "--release" },
  { id: "web", label: "Web", args: "--release" },
  { id: "apk", label: "Android APK", args: "--release" },
  { id: "appbundle", label: "Android App Bundle", args: "--release" },
  { id: "linux", label: "Linux", args: "--release" },
  { id: "macos", label: "macOS", args: "--release" },
  { id: "ios", label: "iOS App", args: "--release" },
  { id: "ipa", label: "iOS IPA", args: "--release" },
  { id: "aar", label: "Flutter AAR", args: "--release" },
  { id: "bundle", label: "Flutter Assets", args: "--release" },
];

watch(
  () => props.lines.length,
  async () => {
    await nextTick();
    if (consoleEl.value) consoleEl.value.scrollTop = consoleEl.value.scrollHeight;
  },
);

const filteredLines = computed(() => {
  const query = logSearch.value.trim().toLocaleLowerCase();
  if (!query) return props.lines;
  return props.lines.filter((line) => line.text.toLocaleLowerCase().includes(query));
});

const activeRunning = computed(() => Boolean(props.activeTask?.running));

function chooseTarget(): void {
  const selected = targets.find((item) => item.id === target.value);
  if (selected) argsText.value = selected.args;
}

function startTask(): void {
  if (!props.project || props.project.kind === "workspace") return;
  emit("start", {
    target: target.value,
    args: argsText.value
      .split(/\r?\n/)
      .map((item) => item.trim())
      .filter(Boolean),
    outputDirectory: outputDirectory.value.trim(),
  });
}

</script>

<template>
  <section class="build-center">
    <section class="build-config">
      <header class="build-header">
        <div>
          <strong>新建构建任务</strong>
          <span>{{ project.name }} · 任务在后台继续执行</span>
        </div>
        <button
          v-if="!activeRunning"
          type="button"
          class="start-secondary"
          @click="startTask"
        >
          按此配置构建
        </button>
        <button v-else type="button" class="danger" @click="emit('cancel')">
          停止当前任务
        </button>
      </header>

      <div class="build-fields">
        <label class="field">
          <span>构建目标</span>
          <select v-model="target" @change="chooseTarget">
            <option v-for="item in targets" :key="item.id" :value="item.id">
              {{ item.label }}
            </option>
          </select>
        </label>
        <label class="field">
          <span>版本 · pubspec.yaml</span>
          <input :value="projectVersion || '未声明'" readonly />
          <small>只读，构建时重新扫描</small>
        </label>
        <label class="field output-field">
          <span>成功后打开目录（可选）</span>
          <input v-model="outputDirectory" placeholder="相对项目或绝对路径" />
        </label>
        <label class="field args-field">
          <span>Flutter 构建参数，每行一个</span>
          <textarea
            v-model="argsText"
            rows="2"
            spellcheck="false"
            placeholder="--release&#10;--dart-define=API_URL=https://example.com"
          />
        </label>
      </div>

      <div class="sdk-line">
        <span>SDK</span>
        <code :title="sdkPath">{{ sdkPath || "启动任务时自动解析" }}</code>
      </div>
    </section>

    <section class="task-detail">
      <header class="detail-header">
        <div class="detail-title">
          <strong>{{ activeTask?.target ?? activeTask?.kind ?? "任务详情" }}</strong>
          <span v-if="activeTask" class="state-pill" :class="activeTask.state">
            {{ formatTaskState(activeTask.state, "等待") }}
          </span>
          <span v-if="activeTask">{{ formatElapsed(activeTask.elapsedMs) }}</span>
        </div>
        <div class="detail-actions">
          <button
            v-if="activeTask?.artifact"
            type="button"
            @click="emit('reveal', activeTask.artifact)"
          >
            打开产物
          </button>
          <button
            v-if="activeTask && !activeTask.running"
            type="button"
            @click="emit('remove', activeTask)"
          >
            移除记录
          </button>
        </div>
      </header>

      <div v-if="activeTask" class="task-meta">
        <span>{{ activeTask.command }}</span>
        <span v-if="activeTask.sdkVersion">SDK {{ activeTask.sdkVersion }}</span>
        <span v-if="activeTask.exitCode !== null">退出码 {{ activeTask.exitCode }}</span>
      </div>

      <div class="log-toolbar">
        <strong>构建日志</strong>
        <input v-model="logSearch" placeholder="搜索日志" aria-label="搜索构建日志" />
        <span>{{ filteredLines.length }} / {{ lines.length }}</span>
        <button type="button" :disabled="!lines.length" @click="emit('clearLogs')">清空</button>
      </div>

      <div ref="console" class="task-console" aria-live="polite">
        <div v-if="!filteredLines.length" class="console-empty">
          <span>BUILD</span>
          <strong>{{ activeTask ? "等待构建输出" : "从左侧选择任务或按此配置构建" }}</strong>
          <p>任务日志、退出码和产物路径会保留在后台任务中心。</p>
        </div>
        <div
          v-for="(line, index) in filteredLines"
          v-else
          :key="index"
          class="console-line"
          :class="line.stream"
        >
          <span class="line-number">{{ index + 1 }}</span>
          <span class="line-text">{{ line.text || " " }}</span>
        </div>
      </div>

      <footer v-if="activeTask?.artifact" class="artifact-line">
        <span>产物</span>
        <code :title="activeTask.artifact">{{ activeTask.artifact }}</code>
      </footer>
      <footer v-if="activeTask?.error" class="error-line">{{ activeTask.error }}</footer>
    </section>
  </section>
</template>

<style scoped>
.build-center {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  gap: 8px;
  overflow: hidden;
}

.build-config,
.task-detail {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.build-header,
.detail-header,
.log-toolbar {
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 11px;
  border-bottom: 1px solid var(--kt-border);
}

.build-header > div,
.detail-title {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
}

.build-header strong,
.detail-header strong,
.log-toolbar strong {
  font-size: var(--kt-fs-sm);
}

.build-header span,
.detail-header span,
.log-toolbar span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.start-secondary,
.detail-actions button,
.log-toolbar button {
  min-height: 28px;
  padding: 0 9px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.start-secondary {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.build-header button.danger {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 8%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--kt-danger) 34%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

button:disabled {
  cursor: default;
  opacity: 0.42;
}

.build-fields {
  display: grid;
  grid-template-columns: minmax(150px, 0.65fr) minmax(130px, 0.5fr) minmax(210px, 1fr);
  gap: 9px;
  padding: 9px 11px 0;
}

.field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field select,
.field input,
.field textarea,
.log-toolbar input {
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

.args-field {
  grid-column: 1 / -1;
}

.args-field textarea {
  min-height: 48px;
  max-height: 74px;
  resize: vertical;
  font-family: var(--kt-font-mono);
}

.sdk-line,
.task-meta,
.artifact-line {
  min-height: 28px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 11px;
  overflow: hidden;
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.sdk-line code,
.artifact-line code,
.task-meta span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sdk-line code,
.artifact-line code {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
}

.detail-actions {
  display: flex;
  align-items: center;
  gap: 5px;
}

.state-pill {
  padding: 1px 6px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
}

.state-pill.running,
.state-pill.starting {
  color: var(--kt-running);
}

.state-pill.succeeded {
  color: var(--kt-success);
}

.state-pill.failed {
  color: var(--kt-danger);
}

.log-toolbar {
  border-top: 1px solid var(--kt-border);
}

.log-toolbar input {
  width: min(220px, 38%);
  margin-left: auto;
  padding-block: 4px;
}

.task-console {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 6px 0 10px;
  background: color-mix(in srgb, var(--kt-surface-2) 64%, transparent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.console-empty {
  height: 100%;
  min-height: 150px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 18px;
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-sm);
}

.console-empty > span {
  color: var(--kt-accent);
  font-weight: 800;
}

.console-empty p {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.console-line {
  display: grid;
  grid-template-columns: 52px minmax(0, 1fr);
  gap: 7px;
  padding: 1px 10px;
  color: var(--kt-text-dim);
  line-height: 1.5;
}

.console-line.stderr {
  color: var(--kt-danger);
}

.line-number {
  color: var(--kt-text-muted);
  text-align: right;
  user-select: none;
  font-variant-numeric: tabular-nums;
}

.line-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.artifact-line {
  border-top-color: color-mix(in srgb, var(--kt-success) 28%, var(--kt-border));
  background: color-mix(in srgb, var(--kt-success) 6%, var(--kt-surface));
}

.error-line {
  padding: 7px 11px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-top: 1px solid color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1080px) {
  .build-fields {
    grid-template-columns: minmax(140px, 0.7fr) minmax(120px, 0.5fr);
  }

  .output-field {
    grid-column: 1 / -1;
  }
}
</style>
