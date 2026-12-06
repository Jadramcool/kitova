<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import ToolIcon from "./components/ToolIcon.vue";
import { useHostEvents } from "./composables/useHostEvents";
import { useRecentTools } from "./composables/useRecentTools";
import { useToast } from "./composables/useToast";
import { formatHotkey } from "./lib/hotkey";
import {
  KIND_LABEL,
  countByKind,
  countHidden,
  countPending,
  filterEntries,
  visibleEntries,
} from "./lib/catalog";
import type { CatalogEntry, HiddenWindow } from "./types/toolbox";
import { EVENTS } from "./types/events";

const emit = defineEmits<{ navigate: [view: "plugins" | "toolbox"] }>();
const { message: toast, type: toastType, show: showToast } = useToast();

type ToolFilter = "all" | "action" | "widget" | "module";

const entries = shallowRef<CatalogEntry[]>([]);
const hiddenWindows = ref<HiddenWindow[]>([]);
const hotkeys = ref<Record<string, string>>({});
const { recentTools: recent, rememberTool } = useRecentTools();
const query = ref("");
const filter = ref<ToolFilter>("all");
const loading = ref(true);
const busy = ref("");

const visible = computed(() => visibleEntries(entries.value));
const counts = computed(() => countByKind(visible.value));
const hiddenCount = computed(() => countHidden(entries.value));
const pendingCount = computed(() => countPending(entries.value));
const filtered = computed(() => filterEntries(visible.value, query.value, filter.value));
const searchMatches = computed(() =>
  filterEntries(visible.value, query.value, "all").filter((entry) => entry.runnable),
);
const canRunSearch = computed(
  () => query.value.trim().length > 0 && searchMatches.value.length > 0,
);

const launchItems = computed(() => {
  if (query.value.trim()) {
    return searchMatches.value.slice(0, 4).map((entry) => ({ entry, at: null }));
  }

  const byKey = new Map(visible.value.map((entry) => [entry.key, entry]));
  const recentItems = recent.value
    .map((item) => ({ entry: byKey.get(item.key), at: item.at }))
    .filter((item): item is { entry: CatalogEntry; at: number } => Boolean(item.entry));
  if (recentItems.length) return recentItems;
  return visible.value
    .filter((entry) => entry.runnable)
    .slice(0, 4)
    .map((entry) => ({ entry, at: null }));
});

const launchLabel = computed(() => {
  if (query.value.trim()) return "搜索结果";
  return recent.value.length ? "最近使用" : "可用工具";
});

const filters = computed(() => [
  { key: "all" as const, label: "全部", count: counts.value.all },
  { key: "action" as const, label: "动作", count: counts.value.action },
  { key: "widget" as const, label: "组件", count: counts.value.widget },
  { key: "module" as const, label: "模块", count: counts.value.module },
]);

function relativeTime(at: number): string {
  const minutes = Math.max(0, Math.round((Date.now() - at) / 60_000));
  if (minutes < 1) return "刚刚";
  if (minutes < 60) return `${minutes} 分钟前`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} 小时前`;
  const days = Math.round(hours / 24);
  return `${days} 天前`;
}

function hotkeyOf(entry: CatalogEntry): string {
  return hotkeys.value[entry.key] ? formatHotkey(hotkeys.value[entry.key]) : "未设置";
}

function runLabel(entry: CatalogEntry): string {
  return entry.kind === "action" ? "运行" : "打开";
}

function unavailableReason(entry: CatalogEntry): string {
  if (!entry.authorized) return "插件待授权";
  if (!entry.enabled) return "已移出工具库";
  if (!entry.runnable) return "当前版本还不能直接打开";
  return "";
}

let refreshRequest = 0;
let disposed = false;

async function refresh() {
  const request = ++refreshRequest;
  try {
    const [catalog, config] = await Promise.all([
      api.toolboxCatalog(),
      api.getConfig().catch(() => null),
    ]);
    if (disposed || request !== refreshRequest) return;
    entries.value = catalog;
    hotkeys.value = config?.featureHotkeys ?? {};
  } catch (error) {
    if (disposed || request !== refreshRequest) return;
    showToast(String(error), "err");
  } finally {
    if (!disposed && request === refreshRequest) loading.value = false;
  }
}

async function refreshHidden() {
  try {
    const windows = await api.hiddenWindows();
    if (!disposed) hiddenWindows.value = windows;
  } catch {
    if (!disposed) hiddenWindows.value = [];
  }
}

async function run(entry: CatalogEntry) {
  if (busy.value || !entry.runnable) return;
  busy.value = entry.key;
  try {
    const message = await api.runFeature(entry.source);
    rememberTool(entry.key);
    showToast(message || `已执行：${entry.name}`);
  } catch (error) {
    showToast(String(error), "err");
  } finally {
    busy.value = "";
    void refreshHidden();
  }
}

function runFirstMatch(event?: Event) {
  if (event instanceof KeyboardEvent) {
    if (event.isComposing) return;
    event.preventDefault();
  }
  if (!canRunSearch.value) return;
  const first = launchItems.value[0];
  if (first) void run(first.entry);
}

async function restoreHidden(win: HiddenWindow) {
  busy.value = `hidden:${win.hwnd}`;
  try {
    showToast(await api.restoreHiddenWindow(win.hwnd));
  } catch (error) {
    showToast(String(error), "err");
  } finally {
    busy.value = "";
    void refreshHidden();
  }
}

function openCommandPalette() {
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }));
}

let pendingRefresh: number | undefined;
function scheduleRefresh() {
  if (pendingRefresh !== undefined) return;
  pendingRefresh = window.setTimeout(() => {
    pendingRefresh = undefined;
    void refresh();
    void refreshHidden();
  }, 0);
}

const track = useHostEvents();
onMounted(async () => {
  await Promise.all([refresh(), refreshHidden()]);
  track(await listen(EVENTS.PLUGINS_CHANGED, scheduleRefresh));
  track(await listen(EVENTS.TOOLBOX_CHANGED, scheduleRefresh));
});

onBeforeUnmount(() => {
  disposed = true;
  refreshRequest += 1;
  window.clearTimeout(pendingRefresh);
});
</script>

<template>
  <div class="view workbench-view">
    <header class="view-head">
      <div class="view-heading">
        <h1 class="view-title">工作台</h1>
        <p class="view-sub">
          {{ counts.all }} 个工具已就绪，全部在本机运行。按 Ctrl K 直接搜索或执行。
        </p>
      </div>
      <div class="view-actions">
        <button class="btn ghost" type="button" @click="emit('navigate', 'toolbox')">
          查看工具库
        </button>
        <button class="btn wb-primary" type="button" @click="openCommandPalette">
          打开命令面板
        </button>
      </div>
    </header>

    <div class="workbench-body">
      <section v-if="hiddenWindows.length" class="attention-strip" aria-labelledby="hidden-title">
        <div>
          <h2 id="hidden-title">有 {{ hiddenWindows.length }} 个窗口被隐藏</h2>
          <p>它们不会出现在任务栏或 Alt+Tab 中，可以从这里重新显示。</p>
        </div>
        <div class="hidden-actions">
          <button
            v-for="win in hiddenWindows.slice(0, 2)"
            :key="win.hwnd"
            class="btn sm ghost"
            type="button"
            :disabled="busy === `hidden:${win.hwnd}`"
            @click="restoreHidden(win)"
          >
            {{ win.title || "无标题窗口" }}
          </button>
          <button
            v-if="hiddenWindows.length > 2"
            class="text-button"
            type="button"
            @click="emit('navigate', 'toolbox')"
          >
            查看全部
          </button>
        </div>
      </section>

      <div v-if="loading" class="skeleton">
        <div v-for="n in 5" :key="n" class="skeleton-row" />
      </div>

      <template v-else>
        <section class="launch-surface" aria-labelledby="launch-title">
          <div class="launch-heading">
            <div>
              <h2 id="launch-title" class="panel-title">立即运行</h2>
              <p>搜索工具，或从本机最近的运行记录继续。</p>
            </div>
            <span class="ready-count">{{ launchItems.length }} 个可执行入口</span>
          </div>

          <div class="command-box">
            <svg viewBox="0 0 20 20" aria-hidden="true">
              <circle cx="8.5" cy="8.5" r="5.2" />
              <path d="m12.3 12.3 4.2 4.2" />
            </svg>
            <input
              v-model="query"
              type="search"
              aria-label="搜索工作台工具"
              placeholder="搜索工具、来源或用途"
              @keydown.enter="runFirstMatch"
            />
            <span class="kbd">Enter</span>
            <button
              class="btn wb-primary sm"
              type="button"
              :disabled="!canRunSearch || !!busy"
              :title="canRunSearch ? `运行 ${searchMatches[0]?.name}` : '先输入工具名或用途'"
              @click="runFirstMatch"
            >
              运行
            </button>
          </div>

          <div class="launch-subhead">
            <h3>{{ launchLabel }}</h3>
            <button v-if="query" class="text-button" type="button" @click="query = ''">
              清空搜索
            </button>
          </div>

          <div
            v-if="launchItems.length"
            class="launch-grid"
            :class="{ 'is-triple': launchItems.length === 3 }"
          >
            <button
              v-for="item in launchItems"
              :key="item.entry.key"
              class="launch-tool"
              type="button"
              :disabled="!!busy"
              :aria-busy="busy === item.entry.key"
              :aria-label="`${runLabel(item.entry)}：${item.entry.name}`"
              :title="`${runLabel(item.entry)}：${item.entry.name}`"
              @click="run(item.entry)"
            >
              <span class="tool-icon" aria-hidden="true">
                <ToolIcon
                  :plugin-id="item.entry.source.pluginId"
                  :feature-id="item.entry.source.featureId"
                  :name="item.entry.name"
                  :glyph="item.entry.icon"
                />
              </span>
              <span class="tool-copy">
                <span class="tool-name">{{ item.entry.name }}</span>
                <span class="tool-desc">{{ item.entry.description || item.entry.origin }}</span>
              </span>
              <span class="tool-end">
                <span class="tool-kind">
                  {{
                    busy === item.entry.key
                      ? "处理中"
                      : item.at
                        ? relativeTime(item.at)
                        : KIND_LABEL[item.entry.kind] || item.entry.kind
                  }}
                </span>
              </span>
            </button>
          </div>
          <div v-else class="empty compact">
            <div class="empty-title">{{ query ? "没有匹配的工具" : "还没有可运行的工具" }}</div>
            <div>
              {{ query ? "换个关键词，或清空搜索。" : "安装插件并授权后，工具会自动出现在这里。" }}
            </div>
          </div>
        </section>

        <section class="tool-library" aria-labelledby="tools-title">
          <div class="section-heading">
            <div>
              <h2 id="tools-title" class="panel-title">所有工具</h2>
              <p>按来源和类型排列，状态与插件页保持一致。</p>
            </div>
            <div class="filters" role="group" aria-label="工具类型">
              <button
                v-for="item in filters"
                :key="item.key"
                class="filter-chip"
                :class="{ active: filter === item.key }"
                type="button"
                :aria-pressed="filter === item.key"
                @click="filter = item.key"
              >
                {{ item.label }} <span>{{ item.count }}</span>
              </button>
            </div>
          </div>

          <div v-if="filtered.length" class="tool-ledger">
            <div class="ledger-head" aria-hidden="true">
              <span>工具</span>
              <span>类型</span>
              <span>来源</span>
              <span>快捷键</span>
              <span></span>
            </div>
            <div v-for="entry in filtered" :key="entry.key" class="ledger-row">
              <div class="tool-cell">
                <span class="tool-icon" aria-hidden="true">
                  <ToolIcon
                    :plugin-id="entry.source.pluginId"
                    :feature-id="entry.source.featureId"
                    :name="entry.name"
                    :glyph="entry.icon"
                  />
                </span>
                <span class="tool-copy">
                  <span class="tool-name">{{ entry.name }}</span>
                  <span class="tool-desc">{{ entry.description || "无描述" }}</span>
                </span>
              </div>
              <span class="ledger-cell">{{ KIND_LABEL[entry.kind] || entry.kind }}</span>
              <span class="ledger-cell">{{ entry.origin }}</span>
              <span class="ledger-cell tool-key">{{ hotkeyOf(entry) }}</span>
              <button
                v-if="entry.runnable"
                class="btn sm ghost row-action"
                type="button"
                :disabled="!!busy"
                @click="run(entry)"
              >
                {{ busy === entry.key ? "处理中" : runLabel(entry) }}
              </button>
              <span v-else class="ledger-cell unavailable" :title="unavailableReason(entry)">
                暂不可用
              </span>
            </div>
          </div>

          <div v-else class="empty compact">
            <div class="empty-title">{{ query ? "没有匹配的工具" : "这个分类还没有工具" }}</div>
            <div>
              {{ query ? "换个关键词，或清空搜索。" : "安装并授权插件后，工具会自动出现。" }}
            </div>
            <button v-if="query" class="btn sm ghost" type="button" @click="query = ''">
              清空搜索
            </button>
          </div>
        </section>

        <footer v-if="hiddenCount || pendingCount" class="library-note">
          <span v-if="hiddenCount">工具库中还有 {{ hiddenCount }} 个已停用的工具。</span>
          <span v-if="pendingCount">还有 {{ pendingCount }} 个工具等待插件授权。</span>
          <button class="text-button" type="button" @click="emit('navigate', 'plugins')">
            前往插件页处理
          </button>
        </footer>
      </template>
    </div>

    <transition name="fade">
      <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
.workbench-view {
  background: var(--kt-surface);
}

.view-head {
  align-items: center;
}

.wb-primary {
  color: var(--kt-text-inverse);
  background: var(--kt-text);
  border-color: var(--kt-text);
}

.wb-primary:hover:not(:disabled) {
  color: var(--kt-text-inverse);
  background: var(--kt-text-dim);
  border-color: var(--kt-text-dim);
}

.workbench-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--kt-space-5) var(--kt-space-5) var(--kt-space-6);
}

.attention-strip {
  display: flex;
  align-items: center;
  gap: var(--kt-space-4);
  margin-bottom: var(--kt-space-4);
  padding: var(--kt-space-3) var(--kt-space-4);
  background: var(--kt-warning-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.attention-strip > div:first-child {
  min-width: 0;
  flex: 1;
}

.attention-strip h2 {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 600;
}

.attention-strip p {
  margin: 3px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.hidden-actions {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-width: 0;
}

.hidden-actions .btn {
  max-width: 160px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.text-button {
  padding: 2px 0;
  color: var(--kt-accent);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.text-button:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.launch-surface {
  container-type: inline-size;
  min-width: 0;
  padding: var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.launch-heading {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-3);
  margin-bottom: var(--kt-space-3);
}

.launch-heading > div {
  min-width: 0;
  flex: 1;
}

.panel-title {
  margin: 0;
  font-size: var(--kt-fs-lg);
  font-weight: 600;
}

.launch-heading p {
  margin: 3px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.ready-count {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.command-box {
  min-height: 50px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 7px 8px 7px 12px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.command-box:focus-within {
  border-color: var(--kt-accent);
}

.command-box > svg {
  width: 17px;
  height: 17px;
  flex: 0 0 17px;
  color: var(--kt-text-muted);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
}

.command-box input {
  min-width: 0;
  flex: 1;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font-size: var(--kt-fs-md);
}

.command-box input::placeholder {
  color: var(--kt-text-muted);
}

.launch-subhead {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin: var(--kt-space-4) 0 var(--kt-space-2);
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}

.launch-subhead h3 {
  margin: 0;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.launch-subhead .text-button {
  margin-left: auto;
}

.launch-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--kt-space-2);
}

.launch-grid.is-triple {
  grid-template-columns: repeat(3, minmax(0, 1fr));
}

@container (max-width: 560px) {
  .launch-grid,
  .launch-grid.is-triple {
    grid-template-columns: 1fr;
  }
}

.launch-tool {
  min-width: 0;
  min-height: 56px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 9px;
  color: var(--kt-text);
  text-align: left;
  background: transparent;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}

.launch-tool:hover:not(:disabled) {
  background: var(--kt-surface-2);
  border-color: var(--kt-border-strong);
}

.launch-tool:hover:not(:disabled) .tool-name,
.launch-tool:focus-visible .tool-name {
  color: var(--kt-accent);
}

.launch-tool:active:not(:disabled) {
  transform: translateY(1px);
}

.launch-tool:disabled {
  cursor: default;
  opacity: 0.72;
}

.tool-icon {
  width: 26px;
  height: 26px;
  flex: 0 0 26px;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
}
.tool-icon:has(> .tool-pictogram[data-icon-key]) {
  font-size: 24px;
}

.tool-copy {
  min-width: 0;
  flex: 1;
}

.tool-name,
.tool-desc {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tool-name {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.tool-desc {
  margin-top: 2px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.tool-end {
  flex: 0 0 auto;
  display: grid;
  justify-items: end;
  gap: 2px;
}

.tool-key,
.recent-time {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.tool-kind {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.tool-library {
  margin-top: var(--kt-space-6);
}

.section-heading {
  display: flex;
  align-items: flex-end;
  gap: var(--kt-space-4);
  margin-bottom: var(--kt-space-3);
}

.section-heading > div:first-child {
  min-width: 0;
  flex: 1;
}

.section-heading p {
  margin: 3px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.filters {
  display: flex;
  gap: 3px;
}

.filter-chip {
  min-height: 29px;
  padding: 0 9px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.filter-chip:hover {
  color: var(--kt-text);
  background: var(--kt-surface-2);
}

.filter-chip.active {
  color: var(--kt-text);
  background: var(--kt-surface-2);
  font-weight: 600;
}

.filter-chip span {
  margin-left: 3px;
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}

.tool-ledger {
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.ledger-head,
.ledger-row {
  display: grid;
  grid-template-columns: minmax(220px, 1.7fr) 70px 108px 104px 76px;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 0 var(--kt-space-4);
}

.ledger-head {
  min-height: 34px;
  color: var(--kt-text-muted);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.ledger-row {
  min-height: 52px;
}

.ledger-row + .ledger-row {
  border-top: 1px solid var(--kt-border);
}

.tool-cell {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.ledger-cell {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-md);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-action {
  justify-self: end;
}

.unavailable {
  grid-column: 5;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.library-note {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  flex-wrap: wrap;
  margin-top: var(--kt-space-4);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.empty.compact {
  padding: var(--kt-space-5);
  border: 1px dashed var(--kt-border-strong);
}

.empty.compact .btn {
  margin-top: var(--kt-space-3);
}

@media (max-width: 760px) {
  .view-head {
    align-items: flex-start;
    flex-direction: column;
  }

  .view-actions {
    width: 100%;
  }

  .view-actions .wb-primary {
    margin-left: auto;
  }

  .workbench-body {
    padding: var(--kt-space-4);
  }

  .launch-grid {
    grid-template-columns: 1fr;
  }

  .section-heading {
    align-items: flex-start;
    flex-direction: column;
  }

  .ledger-head {
    display: none;
  }

  .ledger-row {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--kt-space-2);
    padding: 10px var(--kt-space-3);
  }

  .ledger-row > :nth-child(2),
  .ledger-row > :nth-child(3),
  .ledger-row > :nth-child(4) {
    display: none;
  }
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity var(--kt-dur) var(--kt-ease);
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
