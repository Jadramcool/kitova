<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { formatBytes, formatTaskState } from "../../lib/presentation";
import type {
  FlutterProject,
  FlutterTestFile,
  RunLine,
  TaskSnapshot,
} from "../../types";

const props = defineProps<{
  project: FlutterProject | null;
  files: FlutterTestFile[];
  loading: boolean;
  activeTask: TaskSnapshot | null;
  lines: RunLine[];
}>();

const emit = defineEmits<{
  refresh: [];
  runAll: [];
  runFile: [file: FlutterTestFile];
  cancel: [];
  clearLogs: [];
}>();

const search = shallowRef("");
const consoleEl = useTemplateRef<HTMLElement>("console");

const filteredFiles = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  if (!query) return props.files;
  return props.files.filter((file) =>
    `${file.path} ${file.name}`.toLocaleLowerCase().includes(query),
  );
});

const testSummary = computed(() => {
  let passed = 0;
  let failed = 0;
  let skipped = 0;
  for (const line of props.lines) {
    const text = line.text.trim();
    if (!text.startsWith("{")) continue;
    try {
      const event = JSON.parse(text) as {
        type?: string;
        test?: { id?: number; name?: string };
        testID?: number;
        result?: string;
        skipped?: boolean;
        hidden?: boolean;
      };
      if (event.type === "testDone" && !event.hidden && event.testID !== undefined) {
        if (event.skipped) skipped++;
        else if (event.result === "success") passed++;
        else failed++;
      }
    } catch {
      // A raw log line may contain partial JSON while the task is streaming.
    }
  }
  return {
    total: passed + failed + skipped,
    passed,
    failed,
    skipped,
  };
});

watch(
  () => props.lines.length,
  async () => {
    await nextTick();
    if (consoleEl.value) consoleEl.value.scrollTop = consoleEl.value.scrollHeight;
  },
);

</script>

<template>
  <section class="test-workspace">
    <section class="test-files">
      <header class="test-header">
        <div>
          <strong>测试文件</strong>
          <span>{{ files.length }}</span>
        </div>
        <button
          type="button"
          class="primary"
          :disabled="loading || !files.length || activeTask?.running"
          @click="emit('runAll')"
        >
          {{ activeTask?.running ? "测试运行中" : "运行全部" }}
        </button>
        <button type="button" :disabled="loading || activeTask?.running" @click="emit('refresh')">
          {{ loading ? "发现中" : "重新发现" }}
        </button>
      </header>
      <div class="test-search">
        <input v-model="search" placeholder="搜索测试文件" />
        <span>{{ filteredFiles.length }} 个</span>
      </div>
      <div v-if="loading && !files.length" class="test-empty">正在查找 test/**/*_test.dart</div>
      <div v-else-if="!filteredFiles.length" class="test-empty">没有发现测试文件</div>
      <div v-else class="test-list">
        <button
          v-for="file in filteredFiles"
          :key="file.path"
          type="button"
          class="test-row"
          @click="emit('runFile', file)"
        >
          <span class="test-mark">T</span>
          <span class="test-copy">
            <strong>{{ file.name }}</strong>
            <small>{{ file.path }} · {{ formatBytes(file.size) }}</small>
          </span>
          <span class="test-run">运行</span>
        </button>
      </div>
    </section>

    <section class="test-output">
      <header class="test-header">
        <div>
          <strong>测试输出</strong>
          <span v-if="activeTask">{{ formatTaskState(activeTask.state, "尚未运行") }}</span>
          <span v-else>尚未运行</span>
        </div>
        <span class="test-count ok">{{ testSummary.passed }} 通过</span>
        <span class="test-count err">{{ testSummary.failed }} 失败</span>
        <span class="test-count">{{ testSummary.skipped }} 跳过</span>
        <button v-if="activeTask?.running" type="button" class="danger" @click="emit('cancel')">
          停止
        </button>
        <button type="button" :disabled="!lines.length" @click="emit('clearLogs')">清空</button>
      </header>
      <div ref="console" class="test-console" aria-live="polite">
        <div v-if="!lines.length" class="test-empty">
          <span>TEST</span>
          <strong>选择文件或运行全部测试</strong>
          <p>当前版本使用 flutter test --machine，并保留完整输出与退出码。</p>
        </div>
        <div
          v-for="(line, index) in lines"
          v-else
          :key="index"
          class="console-line"
          :class="line.stream"
        >
          <span class="line-number">{{ index + 1 }}</span>
          <span class="line-text">{{ line.text }}</span>
        </div>
      </div>
      <footer v-if="activeTask?.error" class="test-error">{{ activeTask.error }}</footer>
    </section>
  </section>
</template>

<style scoped>
.test-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(280px, 0.8fr) minmax(0, 1.2fr);
  gap: 8px;
  overflow: hidden;
}

.test-files,
.test-output {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.test-header {
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.test-header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
}

.test-header strong {
  font-size: var(--kt-fs-sm);
}

.test-header span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.test-count {
  padding: 1px 6px;
  border: 1px solid var(--kt-border);
  border-radius: 999px;
}

.test-count.ok {
  color: var(--kt-success);
}

.test-count.err {
  color: var(--kt-danger);
}

.test-header button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.test-header button.primary {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: var(--kt-accent);
  font-weight: 650;
}

.test-header button.danger {
  color: var(--kt-danger);
}

button:disabled {
  cursor: default;
  opacity: 0.42;
}

.test-search {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 9px;
  border-bottom: 1px solid var(--kt-border);
}

.test-search input {
  min-width: 0;
  flex: 1;
  padding: 6px 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
}

.test-search span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.test-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 6px;
}

.test-row {
  width: 100%;
  min-height: 46px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.test-row:hover {
  background: var(--kt-surface-hover);
}

.test-mark {
  width: 28px;
  height: 28px;
  display: grid;
  flex: 0 0 28px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: 6px;
  font-family: var(--kt-font-mono);
  font-weight: 700;
}

.test-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.test-copy strong,
.test-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.test-copy small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.test-run {
  color: var(--kt-accent);
  font-size: var(--kt-fs-xs);
}

.test-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 18px;
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-sm);
}

.test-empty p {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.test-console {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 6px 0 10px;
  background: color-mix(in srgb, var(--kt-surface-2) 64%, transparent);
  font-family: var(--kt-font-mono);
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
}

.line-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.test-error {
  padding: 7px 10px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-top: 1px solid color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

@media (max-width: 980px) {
  .test-workspace {
    grid-template-columns: minmax(240px, 0.9fr) minmax(0, 1.1fr);
  }
}
</style>
