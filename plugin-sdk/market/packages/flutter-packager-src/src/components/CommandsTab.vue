<script setup lang="ts">
import { formatElapsed, formatTaskState } from "../lib/presentation";
import type { BuildCommand, FlutterProject, RunLine, TaskSnapshot } from "../types";

defineProps<{
  project: FlutterProject | null;
  commands: BuildCommand[];
  selectedCommand: BuildCommand | null;
  activeTask: TaskSnapshot | null;
  lines: RunLine[];
}>();

const emit = defineEmits<{
  select: [id: string];
  updateCommand: [id: string, patch: Partial<BuildCommand>];
  add: [];
  delete: [id: string];
  reset: [];
  run: [];
  cancel: [];
  clearLogs: [];
}>();
</script>

<template>
  <section class="commands-tab">
    <header class="tab-toolbar">
      <div>
        <h2>自定义命令</h2>
        <p>每个工程独立保存命令预设，按需运行并查看实时输出</p>
      </div>
      <button
        v-if="activeTask?.running"
        type="button"
        class="btn danger"
        @click="emit('cancel')"
      >
        停止
      </button>
      <button
        v-else
        type="button"
        class="btn run"
        :disabled="!project || !selectedCommand"
        @click="emit('run')"
      >
        运行命令
      </button>
      <button type="button" class="btn ghost" :disabled="!project || activeTask?.running" @click="emit('reset')">恢复默认</button>
      <button type="button" class="btn add" :disabled="!project || activeTask?.running" @click="emit('add')">新建命令</button>
    </header>

    <div v-if="!project" class="empty-state">
      <span aria-hidden="true">CMD</span>
      <strong>选择 Flutter 工程</strong>
      <p>命令会绑定到具体工程目录</p>
    </div>

    <div v-else class="commands-body">
      <aside class="command-list">
        <button
          v-for="command in commands"
          :key="command.id"
          type="button"
          :class="{ active: command.id === selectedCommand?.id }"
          @click="emit('select', command.id)"
        >
          <strong>{{ command.name }}</strong>
          <small>{{ command.command.split('\n')[0] }}</small>
          <span
            class="delete-command"
            role="button"
            tabindex="0"
            title="删除命令"
            @click.stop="emit('delete', command.id)"
            @keydown.enter.stop="emit('delete', command.id)"
          >×</span>
        </button>
      </aside>

      <section v-if="selectedCommand" class="command-editor">
        <label class="field">
          <span>命令名称</span>
          <input
            :value="selectedCommand.name"
            type="text"
            maxlength="60"
            @input="emit('updateCommand', selectedCommand.id, { name: ($event.target as HTMLInputElement).value })"
          />
        </label>
        <label class="field grow">
          <span>PowerShell 命令</span>
          <textarea
            :value="selectedCommand.command"
            spellcheck="false"
            @input="emit('updateCommand', selectedCommand.id, { command: ($event.target as HTMLTextAreaElement).value })"
          />
        </label>
        <p>支持多行 PowerShell。插件会显示 stdout / stderr，并在运行结束后刷新工程状态。</p>
      </section>
    </div>

    <section class="command-output">
      <header>
        <div>
          <strong>任务输出</strong>
          <span v-if="activeTask">{{ formatTaskState(activeTask.state, "等待") }} · {{ formatElapsed(activeTask.elapsedMs) }}</span>
          <span v-else>运行命令后在这里查看输出</span>
        </div>
        <span v-if="activeTask?.exitCode !== null && activeTask?.exitCode !== undefined">
          退出码 {{ activeTask.exitCode }}
        </span>
        <button type="button" :disabled="!lines.length" @click="emit('clearLogs')">清空</button>
      </header>
      <div class="command-console" aria-live="polite">
        <div v-if="!lines.length" class="command-console-empty">
          选择命令后点击“运行命令”，stdout / stderr 会实时显示在这里。
        </div>
        <div
          v-for="(line, index) in lines"
          v-else
          :key="index"
          class="console-line"
          :class="line.stream"
        >
          <span class="line-number">{{ index + 1 }}</span>
          <span class="line-text">{{ line.text || " " }}</span>
        </div>
      </div>
      <footer v-if="activeTask?.artifact">
        <span>产物</span>
        <code :title="activeTask.artifact">{{ activeTask.artifact }}</code>
      </footer>
      <footer v-if="activeTask?.error" class="error">{{ activeTask.error }}</footer>
    </section>
  </section>
</template>

<style scoped>
.commands-tab {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.tab-toolbar {
  min-height: 52px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--kt-border);
}

.tab-toolbar > div:first-child {
  min-width: 0;
  flex: 1;
}

.tab-toolbar h2 {
  margin: 0;
  font-size: var(--kt-fs-md);
}

.tab-toolbar p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.btn {
  height: 28px;
  padding: 0 9px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.btn.ghost {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.btn.run {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: var(--kt-accent);
  font-weight: 650;
}

.btn.danger {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 8%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
  font-weight: 650;
}

.btn.add {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
  font-weight: 650;
}

.btn:disabled {
  cursor: default;
  opacity: 0.42;
}

.empty-state {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  color: var(--kt-text-muted);
}

.empty-state > span {
  width: 54px;
  height: 46px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 11px;
  font-family: var(--kt-font-mono);
}

.empty-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
}

.empty-state p {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.commands-body {
  min-height: 170px;
  flex: 1;
  display: grid;
  grid-template-columns: 250px minmax(0, 1fr);
  gap: 9px;
  overflow: hidden;
  padding: 9px;
}

.command-list {
  min-height: 0;
  overflow-y: auto;
  padding: 5px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.command-list > button {
  position: relative;
  width: 100%;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 7px 22px 7px 8px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

.command-list > button:hover {
  background: var(--kt-surface-hover);
}

.command-list > button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.command-list strong,
.command-list small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.command-list strong {
  font-size: var(--kt-fs-xs);
}

.command-list small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.delete-command {
  position: absolute;
  right: 5px;
  top: 50%;
  width: 17px;
  height: 17px;
  display: grid;
  place-items: center;
  transform: translateY(-50%);
  color: var(--kt-text-muted);
  background: transparent;
  border-radius: 3px;
  opacity: 0;
}

.command-list > button:hover .delete-command,
.delete-command:focus-visible {
  opacity: 1;
}

.delete-command:hover {
  color: var(--kt-danger, #c93c3c);
  background: var(--kt-surface);
}

.command-editor {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field.grow {
  min-height: 0;
  flex: 1;
}

.field span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field input,
.field textarea {
  width: 100%;
  min-width: 0;
  padding: 0 8px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-size: var(--kt-fs-xs);
}

.field input {
  height: 30px;
}

.field textarea {
  min-height: 0;
  flex: 1;
  resize: none;
  padding: 9px;
  font-family: var(--kt-font-mono);
  line-height: 1.55;
  tab-size: 2;
}

.command-editor > p {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.command-output {
  min-height: 178px;
  max-height: 34%;
  flex: 0 1 238px;
  display: flex;
  flex-direction: column;
  margin: 0 9px 9px;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.command-output > header {
  min-height: 34px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 9px;
  border-bottom: 1px solid var(--kt-border);
}

.command-output > header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 7px;
}

.command-output > header strong {
  font-size: var(--kt-fs-xs);
}

.command-output > header span {
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.command-output > header button {
  min-height: 25px;
  padding: 0 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.command-console {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 5px 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.command-console-empty {
  display: grid;
  min-height: 100%;
  place-items: center;
  padding: 12px;
  color: var(--kt-text-muted);
  text-align: center;
}

.console-line {
  display: grid;
  grid-template-columns: 44px minmax(0, 1fr);
  gap: 7px;
  padding: 1px 9px;
  line-height: 1.5;
}

.console-line.stderr {
  color: var(--kt-danger);
}

.line-number {
  color: var(--kt-text-muted);
  text-align: right;
  user-select: none;
}

.line-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.command-output > footer {
  min-height: 28px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.command-output > footer code {
  min-width: 0;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.command-output > footer.error {
  color: var(--kt-danger);
}

button:focus-visible,
input:focus-visible,
textarea:focus-visible,
[role="button"]:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
</style>
