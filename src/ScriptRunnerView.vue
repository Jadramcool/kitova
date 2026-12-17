<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import SystemToolShell from "./components/system-tools/SystemToolShell.vue";
import { api } from "./api";
import { formatRuntimeVersion, SCRIPT_EXAMPLES } from "./lib/scriptRunner";
import type { RuntimeInfo, ScriptLanguage, ScriptRunResult } from "./types/scriptRunner";

const LANGUAGES: { id: ScriptLanguage; label: string; icon: string }[] = [
  { id: "python", label: "Python", icon: "Py" },
  { id: "node", label: "Node.js", icon: "JS" },
  { id: "powershell", label: "PowerShell", icon: "PS" },
];

const DRAFTS_KEY = "kitova.scriptRunner.drafts.v1";
const LANGUAGE_KEY = "kitova.scriptRunner.language.v1";
const TIMEOUT_KEY = "kitova.scriptRunner.timeout.v1";

const win = getCurrentWindow();

function loadDrafts(): Record<ScriptLanguage, string> {
  try {
    const raw = localStorage.getItem(DRAFTS_KEY);
    const parsed = raw ? (JSON.parse(raw) as Partial<Record<ScriptLanguage, string>>) : {};
    return {
      python: typeof parsed.python === "string" ? parsed.python : SCRIPT_EXAMPLES.python,
      node: typeof parsed.node === "string" ? parsed.node : SCRIPT_EXAMPLES.node,
      powershell:
        typeof parsed.powershell === "string" ? parsed.powershell : SCRIPT_EXAMPLES.powershell,
    };
  } catch {
    return { ...SCRIPT_EXAMPLES };
  }
}

function loadLanguage(): ScriptLanguage {
  const saved = localStorage.getItem(LANGUAGE_KEY);
  return saved === "node" || saved === "powershell" || saved === "python" ? saved : "python";
}

function loadTimeout() {
  const value = Number(localStorage.getItem(TIMEOUT_KEY));
  return [15_000, 30_000, 60_000, 120_000].includes(value) ? value : 30_000;
}

const language = ref<ScriptLanguage>(loadLanguage());
const drafts = ref<Record<ScriptLanguage, string>>(loadDrafts());
const runtimes = ref<RuntimeInfo[]>([]);
const runtimeLoading = ref(true);
const timeoutMs = ref(loadTimeout());
const busy = ref(false);
const stopping = ref(false);
const result = ref<ScriptRunResult | null>(null);
const errorMessage = ref("");
const elapsedMs = ref(0);
const outputTab = ref<"stdout" | "stderr">("stdout");
const outputBody = ref<HTMLPreElement | null>(null);
const editor = ref<HTMLTextAreaElement | null>(null);
const gutter = ref<HTMLElement | null>(null);

let elapsedTimer: number | undefined;
let runStartedAt = 0;
let unlistenFinished: (() => void) | undefined;
let unlistenClose: (() => void) | undefined;
let reattached = false;
let draftTimer: number | undefined;
let unlistenFocus: (() => void) | undefined;
let disposed = false;

const code = computed({
  get: () => drafts.value[language.value],
  set: (value: string) => {
    drafts.value[language.value] = value;
  },
});
const runtimeById = computed(() => {
  const map = new Map<string, (typeof runtimes.value)[number]>();
  for (const item of runtimes.value) {
    map.set(item.id, item);
  }
  return map;
});
const currentRuntime = computed(() => runtimeById.value.get(language.value));
const currentMeta = computed(() => LANGUAGES.find((item) => item.id === language.value)!);

function countNewlines(text: string): number {
  let count = 0;
  for (let index = text.indexOf("\n"); index >= 0; index = text.indexOf("\n", index + 1)) {
    count += 1;
  }
  return count;
}

const editorLineCount = computed(() => countNewlines(code.value) + 1);
const editorLineNumbers = computed(() => {
  let numbers = "1";
  for (let line = 2; line <= editorLineCount.value; line += 1) numbers += `\n${line}`;
  return numbers;
});
const stdoutLines = computed(() => (result.value?.stdout ? countNewlines(result.value.stdout) : 0));
const stderrLines = computed(() => (result.value?.stderr ? countNewlines(result.value.stderr) : 0));
const outputText = computed(() => {
  if (!result.value) return "";
  return outputTab.value === "stdout" ? result.value.stdout : result.value.stderr;
});
const canRun = computed(
  () => !busy.value && !runtimeLoading.value && Boolean(currentRuntime.value?.available),
);
const resultBadge = computed(() => {
  if (busy.value) return { text: `运行中 ${formatElapsed(elapsedMs.value)}`, tone: "run" };
  if (errorMessage.value) return { text: "启动失败", tone: "err" };
  const value = result.value;
  if (!value) return { text: "等待运行", tone: "idle" };
  if (value.cancelled) return { text: "已停止", tone: "warn" };
  if (value.timedOut) return { text: "已超时", tone: "warn" };
  if (value.exitCode === 0)
    return { text: `完成 · ${formatElapsed(value.durationMs)}`, tone: "ok" };
  return { text: `退出码 ${value.exitCode ?? "未知"}`, tone: "err" };
});
const resultHint = computed(() => {
  const value = result.value;
  if (!value) return "";
  const notes: string[] = [];
  if (value.truncated) notes.push("输出超过 256 KiB，已截断");
  if (value.incompleteOutput) notes.push("进程退出后输出管道仍未完全关闭，结果可能不完整");
  if (value.timedOut) notes.push("脚本超过设定时间，已连同派生进程停止");
  if (value.cancelled) notes.push("脚本由用户手动停止");
  return notes.join(" · ");
});

function formatElapsed(ms: number) {
  const total = Math.max(0, ms);
  if (total < 60_000) return `${(total / 1000).toFixed(1)} 秒`;
  return `${Math.floor(total / 60_000)} 分 ${Math.floor((total % 60_000) / 1000)} 秒`;
}

function saveDraftsSoon() {
  window.clearTimeout(draftTimer);
  draftTimer = window.setTimeout(saveDrafts, 300);
}

function saveDrafts() {
  window.clearTimeout(draftTimer);
  draftTimer = undefined;
  try {
    localStorage.setItem(DRAFTS_KEY, JSON.stringify(drafts.value));
  } catch (error) {
    errorMessage.value = `草稿保存失败（本地存储已满）：${String(error)}`;
  }
}

function onCodeInput() {
  saveDraftsSoon();
}

function selectLanguage(next: ScriptLanguage) {
  if (busy.value || next === language.value) return;
  language.value = next;
  localStorage.setItem(LANGUAGE_KEY, next);
  result.value = null;
  outputTab.value = "stdout";
  errorMessage.value = "";
  nextTick(() => editor.value?.focus());
}

function syncGutter() {
  if (gutter.value && editor.value) gutter.value.scrollTop = editor.value.scrollTop;
}

function restoreExample() {
  drafts.value[language.value] = SCRIPT_EXAMPLES[language.value];
  saveDraftsSoon();
  errorMessage.value = "";
  nextTick(() => editor.value?.focus());
}

function clearCode() {
  drafts.value[language.value] = "";
  saveDraftsSoon();
  errorMessage.value = "";
  nextTick(() => editor.value?.focus());
}

function resumeElapsedTicker() {
  if (disposed || document.hidden || !busy.value || elapsedTimer !== undefined) return;
  elapsedMs.value = Math.max(0, performance.now() - runStartedAt);
  elapsedTimer = window.setInterval(() => {
    if (disposed || document.hidden) {
      window.clearInterval(elapsedTimer);
      elapsedTimer = undefined;
      return;
    }
    elapsedMs.value = performance.now() - runStartedAt;
  }, 120);
}

function startElapsedClock(offset = 0) {
  window.clearInterval(elapsedTimer);
  elapsedTimer = undefined;
  runStartedAt = performance.now() - offset;
  elapsedMs.value = Math.max(0, offset);
  if (disposed || document.hidden) return;
  elapsedTimer = window.setInterval(() => {
    if (disposed || document.hidden) {
      window.clearInterval(elapsedTimer);
      elapsedTimer = undefined;
      return;
    }
    elapsedMs.value = performance.now() - runStartedAt;
  }, 120);
}

function onVisibilityChange() {
  if (document.hidden) {
    window.clearInterval(elapsedTimer);
    elapsedTimer = undefined;
  } else {
    resumeElapsedTicker();
  }
}

function stopElapsedClock(duration?: number) {
  window.clearInterval(elapsedTimer);
  elapsedTimer = undefined;
  if (duration !== undefined) elapsedMs.value = duration;
}

async function loadRuntimes() {
  runtimeLoading.value = true;
  try {
    runtimes.value = await api.scriptRuntimeStatus();
    if (disposed) return;
    const current = runtimes.value.find((item) => item.id === language.value);
    if (!current?.available) {
      const first = runtimes.value.find((item) => item.available);
      if (first && !localStorage.getItem(LANGUAGE_KEY)) {
        language.value = first.id;
      }
    }
  } catch (error) {
    errorMessage.value = String(error);
  } finally {
    runtimeLoading.value = false;
  }
}

async function runScript() {
  if (!canRun.value) return;
  errorMessage.value = "";
  result.value = null;
  outputTab.value = "stdout";
  busy.value = true;
  stopping.value = false;
  startElapsedClock();
  try {
    const next = await api.scriptRun(language.value, code.value, timeoutMs.value);
    result.value = next;
    outputTab.value = next.exitCode === 0 || !next.stderr ? "stdout" : "stderr";
    stopElapsedClock(next.durationMs);
  } catch (error) {
    errorMessage.value = String(error);
    stopElapsedClock();
  } finally {
    busy.value = false;
    stopping.value = false;
    nextTick(() => {
      if (outputBody.value) outputBody.value.scrollTop = 0;
    });
  }
}

async function stopScript() {
  if (!busy.value || stopping.value) return;
  stopping.value = true;
  try {
    const stopped = await api.scriptStop();
    if (!stopped) stopping.value = false;
  } catch (error) {
    errorMessage.value = String(error);
    stopping.value = false;
  }
}

function persistTimeout() {
  localStorage.setItem(TIMEOUT_KEY, String(timeoutMs.value));
}

async function copyOutput() {
  if (!outputText.value) return;
  try {
    await navigator.clipboard.writeText(outputText.value);
  } catch (error) {
    errorMessage.value = `复制输出失败：${String(error)}`;
  }
}

function handleShortcut(event: KeyboardEvent) {
  if (event.ctrlKey && event.key === "Enter") {
    event.preventDefault();
    void runScript();
    return;
  }
  if (event.ctrlKey && event.key === ".") {
    event.preventDefault();
    void stopScript();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    const target = event.target;
    if (target instanceof HTMLSelectElement) {
      target.blur();
      return;
    }
    win.close().catch(() => {});
  }
}

async function restoreRun() {
  const session = await api.scriptSession();
  if (disposed) return;
  reattached = session.running;
  busy.value = session.running;
  if (session.running) startElapsedClock(session.elapsedMs);
  else {
    stopping.value = false;
    stopElapsedClock(session.result?.durationMs);
    if (
      session.result?.language === "python" ||
      session.result?.language === "node" ||
      session.result?.language === "powershell"
    ) {
      language.value = session.result.language;
    }
    result.value = session.result;
    errorMessage.value = session.error ?? "";
    outputTab.value = session.result?.stderr && session.result.exitCode !== 0 ? "stderr" : "stdout";
  }
}

onMounted(async () => {
  window.addEventListener("keydown", handleShortcut);
  document.addEventListener("visibilitychange", onVisibilityChange);
  const stopClose = await win.onCloseRequested(() => {
    if (disposed) return;
    if (draftTimer === undefined) return;
    saveDrafts();
  });
  if (disposed) {
    stopClose();
    return;
  }
  unlistenClose = stopClose;

  const stopFinished = await listen("script-runner-finished", () => {
    if (!disposed && reattached) void restoreRun();
  });
  if (disposed) {
    stopFinished();
    return;
  }
  unlistenFinished = stopFinished;
  // Register before querying so a job finishing during the initial IPC cannot be missed.
  reattached = true;
  await restoreRun();
  if (disposed) return;
  await loadRuntimes();
  if (disposed) return;
  const stopFocus = await win.onFocusChanged(({ payload }) => {
    if (!disposed && payload) nextTick(() => editor.value?.focus());
  });
  if (disposed) {
    stopFocus();
    return;
  }
  unlistenFocus = stopFocus;
  nextTick(() => editor.value?.focus());
});

onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener("keydown", handleShortcut);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  if (draftTimer !== undefined) {
    saveDrafts();
  }
  stopElapsedClock();
  unlistenFocus?.();
  unlistenFinished?.();
  unlistenClose?.();
});
</script>

<template>
  <SystemToolShell
    title="脚本运行"
    subtitle="Python · Node.js · PowerShell"
    icon="&#xe756;"
    plugin-id="system"
    feature-id="script-runner"
  >
    <template #head-extra>
      <span class="security-chip" title="脚本以当前 Windows 用户权限执行">
        <span aria-hidden="true">&#xe72e;</span>
        本机执行 · 仅运行可信代码
      </span>
    </template>

    <div class="script-shell">
      <nav class="language-tabs" role="tablist" aria-label="脚本语言">
        <button
          v-for="item in LANGUAGES"
          :key="item.id"
          class="language-tab"
          :class="{ active: language === item.id }"
          type="button"
          role="tab"
          :aria-selected="language === item.id"
          :disabled="busy"
          @click="selectLanguage(item.id)"
        >
          <span class="language-mark" aria-hidden="true">{{ item.icon }}</span>
          <span class="language-copy">
            <strong>{{ item.label }}</strong>
            <small
              :class="{
                on: runtimeById.get(item.id)?.available,
                off: !runtimeLoading && !runtimeById.get(item.id)?.available,
              }"
            >
              {{
                runtimeLoading
                  ? "检测中…"
                  : formatRuntimeVersion(
                      runtimeById.get(item.id) ?? {
                        id: item.id,
                        label: item.label,
                        available: false,
                        version: "",
                        error: "",
                      },
                    )
              }}
            </small>
          </span>
        </button>
        <span class="tab-spacer" />
        <label class="timeout-field">
          <span>超时</span>
          <select
            v-model.number="timeoutMs"
            class="input timeout-select"
            :disabled="busy"
            @change="persistTimeout"
          >
            <option :value="15000">15 秒</option>
            <option :value="30000">30 秒</option>
            <option :value="60000">60 秒</option>
            <option :value="120000">2 分钟</option>
          </select>
        </label>
      </nav>

      <div v-if="currentRuntime && !currentRuntime.available" class="runtime-alert" role="alert">
        <span aria-hidden="true">&#xe7ba;</span>
        <span>{{ currentRuntime.error }}</span>
        <button type="button" @click="loadRuntimes">重新检测</button>
      </div>

      <section class="editor-panel" aria-label="脚本编辑器">
        <header class="panel-toolbar">
          <div class="editor-title">
            <span class="file-dot" :class="language" aria-hidden="true" />
            <strong>{{ currentMeta.label }}</strong>
            <span class="file-name"
              >main.{{
                language === "powershell" ? "ps1" : language === "python" ? "py" : "js"
              }}</span
            >
            <span class="line-count">{{ editorLineCount }} 行 · {{ code.length }} 字符</span>
          </div>
          <div class="editor-actions">
            <button class="btn ghost sm" type="button" :disabled="busy" @click="restoreExample">
              示例
            </button>
            <button class="btn ghost sm" type="button" :disabled="busy" @click="clearCode">
              清空
            </button>
            <button
              v-if="!busy"
              class="btn run-btn"
              type="button"
              :disabled="!canRun"
              title="运行 (Ctrl+Enter)"
              @click="runScript"
            >
              <span class="run-icon" aria-hidden="true">&#xe768;</span>
              运行
            </button>
            <button
              v-else
              class="btn stop-btn"
              type="button"
              :disabled="stopping"
              title="停止 (Ctrl+.)"
              @click="stopScript"
            >
              <span class="run-icon" aria-hidden="true">&#xe71a;</span>
              {{ stopping ? "停止中…" : "停止" }}
            </button>
          </div>
        </header>

        <div class="code-area">
          <pre ref="gutter" class="line-gutter" aria-hidden="true">{{ editorLineNumbers }}</pre>
          <textarea
            ref="editor"
            v-model="code"
            class="code-editor"
            spellcheck="false"
            autocapitalize="off"
            autocomplete="off"
            autocorrect="off"
            wrap="off"
            aria-label="脚本代码"
            @input="onCodeInput"
            @scroll="syncGutter"
          />
        </div>
      </section>

      <section class="output-panel" aria-label="运行结果">
        <header class="output-toolbar">
          <div class="output-tabs" role="tablist" aria-label="输出流">
            <button
              class="output-tab"
              :class="{ active: outputTab === 'stdout' }"
              type="button"
              role="tab"
              :aria-selected="outputTab === 'stdout'"
              @click="outputTab = 'stdout'"
            >
              标准输出 <span class="count">{{ stdoutLines }}</span>
            </button>
            <button
              class="output-tab err"
              :class="{ active: outputTab === 'stderr' }"
              type="button"
              role="tab"
              :aria-selected="outputTab === 'stderr'"
              @click="outputTab = 'stderr'"
            >
              错误输出 <span class="count">{{ stderrLines }}</span>
            </button>
          </div>
          <div class="output-actions">
            <span class="run-status" :class="resultBadge.tone" aria-live="polite">
              <span class="status-dot" aria-hidden="true" />
              {{ resultBadge.text }}
            </span>
            <button class="text-btn" type="button" :disabled="!outputText" @click="copyOutput">
              复制
            </button>
          </div>
        </header>

        <div class="output-body">
          <div v-if="errorMessage" class="output-message err" role="alert">
            <span aria-hidden="true">&#xe783;</span>
            <pre>{{ errorMessage }}</pre>
          </div>
          <div v-else-if="busy" class="output-message running" aria-live="polite">
            <span class="spinner" aria-hidden="true" />
            <div>
              <strong>脚本仍在运行</strong>
              <p>窗口可以收起，任务会继续；完成后结果会保留在这里。</p>
            </div>
          </div>
          <div v-else-if="!result" class="output-message empty">
            <span class="empty-mark" aria-hidden="true">&gt;_</span>
            <div>
              <strong>等待运行</strong>
              <p>
                按 Ctrl+Enter 执行当前脚本。Python 与 Node 输出使用 UTF-8，PowerShell 已自动设置
                UTF-8 输出。
              </p>
            </div>
          </div>
          <template v-else>
            <pre ref="outputBody" class="output-pre" :class="{ 'is-empty': !outputText }">{{
              outputText || "（没有输出）"
            }}</pre>
            <p v-if="resultHint" class="output-hint">{{ resultHint }}</p>
          </template>
        </div>
      </section>
    </div>

    <template #footer>
      <span class="item"><span class="kbd">Ctrl Enter</span> 运行</span>
      <span class="item"><span class="kbd">Ctrl .</span> 停止</span>
      <span class="item"><span class="kbd">Esc</span> 收起</span>
      <span class="footer-spacer" />
      <span>{{
        currentRuntime?.available
          ? `${currentRuntime.label} ${currentRuntime.version}`
          : "运行时不可用"
      }}</span>
    </template>
  </SystemToolShell>
</template>

<style scoped>
.security-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.security-chip > span {
  font-family: var(--kt-font-icon);
}

.script-shell {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-bg);
}

.language-tabs {
  flex: 0 0 58px;
  display: flex;
  align-items: stretch;
  gap: 2px;
  padding: 0 var(--kt-space-4);
  background: var(--kt-surface);
  border-bottom: 1px solid var(--kt-border);
}

.language-tab {
  position: relative;
  min-width: 130px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 var(--kt-space-3);
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  text-align: left;
}

.language-tab:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.language-tab.active {
  color: var(--kt-text);
}

.language-tab.active::after {
  content: "";
  position: absolute;
  right: var(--kt-space-3);
  bottom: -1px;
  left: var(--kt-space-3);
  height: 2px;
  background: var(--kt-accent);
}

.language-tab:disabled {
  cursor: default;
}

.language-mark {
  width: 27px;
  height: 27px;
  flex: 0 0 auto;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  font-weight: 700;
}

.language-tab.active .language-mark {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 36%, var(--kt-border));
}

.language-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.language-copy strong {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.language-copy small {
  max-width: 108px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: 10px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.language-copy small.on::before,
.language-copy small.off::before {
  content: "";
  display: inline-block;
  width: 5px;
  height: 5px;
  margin-right: 4px;
  border-radius: 50%;
  vertical-align: 1px;
}

.language-copy small.on::before {
  background: var(--kt-success);
}

.language-copy small.off::before {
  background: var(--kt-danger);
}

.tab-spacer,
.footer-spacer {
  flex: 1;
}

.timeout-field {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.timeout-select {
  width: 92px;
  height: 30px;
  padding: 0 6px;
}

.runtime-alert {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 7px var(--kt-space-4);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.runtime-alert > span:first-child {
  font-family: var(--kt-font-icon);
}

.runtime-alert > span:nth-child(2) {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.runtime-alert button {
  color: var(--kt-warning);
  background: transparent;
  border: 0;
  cursor: pointer;
  text-decoration: underline;
}

.editor-panel {
  flex: 1 1 52%;
  min-height: 190px;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
  overflow: hidden;
}

.panel-toolbar,
.output-toolbar {
  flex: 0 0 38px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 var(--kt-space-3) 0 var(--kt-space-4);
  background: var(--kt-surface-2);
  border-bottom: 1px solid var(--kt-border);
}

.editor-title {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 6px;
}

.file-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--kt-accent);
}

.file-dot.node {
  background: var(--kt-success);
}

.file-dot.powershell {
  background: var(--kt-running);
}

.editor-title strong {
  font-size: var(--kt-fs-sm);
}

.file-name {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.line-count {
  margin-left: auto;
  color: var(--kt-text-muted);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

.editor-actions {
  display: flex;
  align-items: center;
  gap: var(--kt-space-1);
}

.btn.sm {
  height: 27px;
  padding: 0 8px;
  font-size: var(--kt-fs-xs);
}

.run-btn,
.stop-btn {
  min-width: 74px;
  height: 28px;
  padding: 0 12px;
  font-size: var(--kt-fs-xs);
}

.stop-btn {
  background: var(--kt-danger);
  color: #fff;
}

.stop-btn:hover:not(:disabled) {
  background: color-mix(in srgb, var(--kt-danger) 84%, #000);
}

.run-icon {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-xs);
}

.code-area {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.line-gutter {
  flex: 0 0 48px;
  height: 100%;
  margin: 0;
  padding: 12px 10px 12px 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-right: 1px solid var(--kt-border);
  font: 12px/1.65 var(--kt-font-mono);
  text-align: right;
  white-space: pre;
  user-select: none;
}

.code-editor {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 12px 14px;
  resize: none;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 0;
  outline: none;
  font: 12px/1.65 var(--kt-font-mono);
  tab-size: 2;
  white-space: pre;
  overflow: auto;
}

.output-panel {
  flex: 1 1 44%;
  min-height: 160px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-board-bg);
  border-top: 1px solid var(--kt-border-strong);
}

.output-toolbar {
  flex-basis: 36px;
  padding: 0 var(--kt-space-3);
  color: var(--kt-board-text-dim);
  background: var(--kt-board-widget-bg);
  border-color: var(--kt-board-border);
}

.output-tabs {
  display: flex;
  align-self: stretch;
}

.output-tab {
  position: relative;
  padding: 0 10px;
  color: var(--kt-board-text-dim);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.output-tab:hover {
  color: var(--kt-board-text);
}

.output-tab.active {
  color: var(--kt-board-text);
}

.output-tab.active::after {
  content: "";
  position: absolute;
  right: 8px;
  bottom: 0;
  left: 8px;
  height: 2px;
  background: var(--kt-accent);
}

.output-tab.err.active::after {
  background: var(--kt-danger);
}

.count {
  margin-left: 3px;
  opacity: 0.7;
  font-family: var(--kt-font-mono);
  font-size: 10px;
}

.output-actions {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
}

.run-status {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-board-text-dim);
  font-size: 10px;
  white-space: nowrap;
}

.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--kt-text-muted);
}

.run-status.run .status-dot {
  background: var(--kt-running);
  animation: pulse 1.2s ease-in-out infinite;
}

.run-status.ok .status-dot {
  background: var(--kt-success);
}

.run-status.warn .status-dot {
  background: var(--kt-warning);
}

.run-status.err .status-dot {
  background: var(--kt-danger);
}

.text-btn {
  padding: 2px 4px;
  color: var(--kt-board-text-dim);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: 10px;
}

.text-btn:hover:not(:disabled) {
  color: var(--kt-board-text);
}

.text-btn:disabled {
  opacity: 0.4;
  cursor: default;
}

.output-body {
  flex: 1;
  min-height: 0;
  position: relative;
  overflow: hidden;
}

.output-pre {
  height: 100%;
  margin: 0;
  padding: 12px 16px 18px;
  overflow: auto;
  color: var(--kt-board-text);
  font: 12px/1.6 var(--kt-font-mono);
  white-space: pre-wrap;
  word-break: break-word;
}

.output-pre.is-empty {
  color: var(--kt-board-text-dim);
}

.output-message {
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-5);
  color: var(--kt-board-text-dim);
}

.output-message > span {
  flex: 0 0 auto;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-lg);
}

.output-message strong {
  display: block;
  color: var(--kt-board-text);
  font-size: var(--kt-fs-sm);
}

.output-message p {
  max-width: 560px;
  margin-top: 3px;
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.output-message.err {
  color: var(--kt-danger);
}

.output-message.err pre {
  max-width: min(680px, 90%);
  overflow: auto;
  color: var(--kt-danger);
  font: 12px/1.6 var(--kt-font-mono);
  white-space: pre-wrap;
}

.empty-mark {
  font-family: var(--kt-font-mono) !important;
  font-size: 24px !important;
  color: var(--kt-board-text-dim);
}

.spinner {
  width: 20px;
  height: 20px;
  border: 2px solid var(--kt-board-border);
  border-top-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 0.9s linear infinite;
}

.output-hint {
  position: absolute;
  right: 12px;
  bottom: 8px;
  max-width: calc(100% - 24px);
  padding: 4px 8px;
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-board-widget-bg) 92%, transparent);
  border: 1px solid var(--kt-board-border);
  border-radius: var(--kt-radius-sm);
  font-size: 10px;
  pointer-events: none;
}

.item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
}

.language-tab:focus-visible,
.editor-actions button:focus-visible,
.output-tab:focus-visible,
.text-btn:focus-visible,
.runtime-alert button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.code-editor:focus-visible {
  outline: none;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@keyframes pulse {
  50% {
    opacity: 0.45;
  }
}

@media (max-width: 850px) {
  .language-tab {
    min-width: 112px;
    padding-inline: var(--kt-space-2);
  }

  .language-copy small {
    max-width: 82px;
  }

  .security-chip,
  .file-name {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .spinner,
  .run-status.run .status-dot {
    animation: none;
  }
}
</style>
