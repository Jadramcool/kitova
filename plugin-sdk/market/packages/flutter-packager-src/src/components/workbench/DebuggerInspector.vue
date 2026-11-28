<script setup lang="ts">
import { shallowRef } from "vue";

interface DebugFrame {
  id: number;
  name: string;
  line?: number;
  column?: number;
  source?: { name?: string; path?: string };
}

interface DebugScope {
  name: string;
  variablesReference: number;
}

interface DebugVariable {
  name: string;
  value: string;
  type?: string;
  variablesReference?: number;
}

interface SourceView {
  path: string;
  startLine: number;
  endLine: number;
  line: number;
  lines: string[];
}

defineProps<{
  paused: boolean;
  loading: boolean;
  error: string;
  frames: DebugFrame[];
  selectedFrame: DebugFrame | null;
  scopes: DebugScope[];
  variables: DebugVariable[];
  evaluation: DebugVariable | null;
  source: SourceView | null;
  breakpoints: Record<string, number[]>;
}>();

const emit = defineEmits<{
  selectFrame: [frame: DebugFrame];
  loadVariables: [reference: number];
  evaluate: [expression: string];
  toggleBreakpoint: [line: number];
}>();

const expression = shallowRef("");

function submitExpression() {
  if (!expression.value.trim()) return;
  emit("evaluate", expression.value);
}
</script>

<template>
  <section class="debugger-inspector" :class="{ 'has-source': Boolean(source) }">
    <div v-if="!paused" class="debugger-empty">
      <strong>调试器等待暂停</strong>
      <p>会话运行后点击“暂停”，或触发断点，即可查看调用栈和变量。</p>
    </div>
    <template v-else>
      <section class="debug-pane stack-pane">
        <header>
          <strong>调用栈</strong>
          <span>{{ frames.length }}</span>
        </header>
        <div v-if="loading" class="pane-empty">正在读取调试状态</div>
        <div v-else-if="!frames.length" class="pane-empty">没有调用栈帧</div>
        <div v-else class="stack-list">
          <button
            v-for="frame in frames"
            :key="frame.id"
            type="button"
            class="stack-row"
            :class="{ active: selectedFrame?.id === frame.id }"
            @click="emit('selectFrame', frame)"
          >
            <strong>{{ frame.name }}</strong>
            <small>
              {{ frame.source?.name || frame.source?.path || "unknown" }}
              <span v-if="frame.line">:{{ frame.line }}</span>
            </small>
          </button>
        </div>
      </section>

      <section class="debug-pane variables-pane">
        <header>
          <strong>变量</strong>
          <span>{{ scopes.length }}</span>
        </header>
        <div class="scope-tabs">
          <button
            v-for="scope in scopes"
            :key="scope.variablesReference"
            type="button"
            @click="emit('loadVariables', scope.variablesReference)"
          >
            {{ scope.name }}
          </button>
        </div>
        <div v-if="!variables.length" class="pane-empty">选择作用域后查看变量</div>
        <div v-else class="variable-list">
          <button
            v-for="variable in variables"
            :key="variable.name"
            type="button"
            class="variable-row"
            :disabled="!variable.variablesReference"
            @click="variable.variablesReference && emit('loadVariables', variable.variablesReference)"
          >
            <strong>{{ variable.name }}</strong>
            <code>{{ variable.value }}</code>
            <small v-if="variable.type">{{ variable.type }}</small>
          </button>
        </div>
      </section>

      <section class="debug-pane watch-pane">
        <header>
          <strong>表达式</strong>
          <span>DAP evaluate</span>
        </header>
        <form class="watch-form" @submit.prevent="submitExpression">
          <input v-model="expression" placeholder="输入 Dart 表达式" />
          <button type="submit" :disabled="!expression.trim()">求值</button>
        </form>
        <div v-if="evaluation" class="watch-result">
          <strong>{{ evaluation.name }}</strong>
          <code>{{ evaluation.value }}</code>
          <small v-if="evaluation.type">{{ evaluation.type }}</small>
        </div>
        <div v-else class="pane-empty">当前帧暂停时，可执行表达式求值</div>
      </section>

      <section v-if="source" class="debug-pane source-pane">
        <header>
          <strong>{{ source.path }}</strong>
          <span>点击行号切换断点</span>
        </header>
        <div class="source-lines">
          <button
            v-for="(lineText, index) in source.lines"
            :key="source.startLine + index"
            type="button"
            class="source-line"
            :class="{
              current: source.line === source.startLine + index,
              breakpoint: (breakpoints[source.path] ?? []).includes(source.startLine + index),
            }"
            @click="emit('toggleBreakpoint', source.startLine + index)"
          >
            <span class="source-number">{{ source.startLine + index }}</span>
            <code>{{ lineText || " " }}</code>
          </button>
        </div>
      </section>
    </template>
    <div v-if="error" class="debugger-error">{{ error }}</div>
  </section>
</template>

<style scoped>
.debugger-inspector {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(190px, 0.9fr) minmax(230px, 1.15fr) minmax(210px, 1fr);
  grid-template-rows: minmax(0, 1fr);
  gap: 1px;
  overflow: hidden;
  background: var(--kt-border);
}

.debugger-inspector.has-source {
  grid-template-rows: minmax(180px, 1fr) minmax(180px, 0.8fr);
}

.debugger-empty {
  grid-column: 1 / -1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
}

.debugger-empty p {
  margin: 0;
  font-size: var(--kt-fs-sm);
}

.debug-pane {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
}

.debug-pane > header {
  min-height: 36px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.debug-pane > header strong {
  flex: 1;
  font-size: var(--kt-fs-sm);
}

.debug-pane > header span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.stack-list,
.variable-list {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 5px;
}

.stack-row,
.variable-row {
  width: 100%;
  display: flex;
  gap: 7px;
  padding: 7px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.stack-row {
  flex-direction: column;
}

.stack-row:hover,
.variable-row:hover:not(:disabled) {
  background: var(--kt-surface-hover);
}

.stack-row.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border));
}

.stack-row strong,
.stack-row small,
.variable-row strong,
.variable-row code,
.variable-row small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stack-row small,
.variable-row small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.variable-row {
  align-items: baseline;
}

.variable-row strong {
  width: 34%;
  flex: 0 0 34%;
  font-size: var(--kt-fs-sm);
}

.variable-row code {
  min-width: 0;
  flex: 1;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.variable-row:disabled {
  cursor: default;
}

.scope-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  padding: 6px 7px 0;
}

.scope-tabs button,
.watch-form button {
  min-height: 26px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.watch-form {
  display: flex;
  gap: 6px;
  padding: 9px;
}

.watch-form input {
  min-width: 0;
  flex: 1;
  padding: 6px 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.watch-result {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin: 0 9px 9px;
  padding: 8px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.watch-result code {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  overflow-wrap: anywhere;
}

.watch-result small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.source-pane {
  grid-column: 1 / -1;
  border-top: 1px solid var(--kt-border);
}

.source-lines {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 4px 0 8px;
  background: color-mix(in srgb, var(--kt-surface-2) 58%, transparent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.source-line {
  width: 100%;
  min-height: 20px;
  display: grid;
  grid-template-columns: 54px minmax(0, 1fr);
  gap: 8px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 0;
  cursor: pointer;
  font: inherit;
}

.source-line:hover {
  background: var(--kt-surface-hover);
}

.source-line.current {
  color: var(--kt-text);
  background: var(--kt-accent-soft);
}

.source-line.breakpoint .source-number {
  color: var(--kt-danger);
}

.source-line.breakpoint .source-number::before {
  margin-right: 4px;
  content: "●";
}

.source-number {
  color: var(--kt-text-muted);
  text-align: right;
  user-select: none;
  font-variant-numeric: tabular-nums;
}

.source-line code {
  white-space: pre;
}

.pane-empty {
  flex: 1;
  display: grid;
  place-items: center;
  padding: 14px;
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-xs);
}

.debugger-error {
  grid-column: 1 / -1;
  padding: 7px 10px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  font-size: var(--kt-fs-xs);
}

@media (max-width: 1080px) {
  .debugger-inspector {
    grid-template-columns: minmax(170px, 0.8fr) minmax(220px, 1.2fr);
  }

  .watch-pane {
    grid-column: 1 / -1;
    min-height: 150px;
  }

  .source-pane {
    min-height: 180px;
  }
}
</style>
