<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useHostEvents } from "./composables/useHostEvents";
import { api } from "./api";
import ToolIcon from "./components/ToolIcon.vue";
import ClipboardList from "./components/clipboard/ClipboardList.vue";
import ClipboardPreview from "./components/clipboard/ClipboardPreview.vue";
import {
  CLIPBOARD_EVENT_NEW,
  KIND_FILTERS,
  filterEntries,
  groupEntries,
  nextSelectionAfterRemove,
  resolveKey,
  resolveSelection,
  type ClipFilter,
  type ClipKindFilter,
} from "./lib/clipboard";
import type { ClipEntry } from "./types/clipboard";

/**
 * 剪贴板历史独立窗口（`index.html#/clipboard`，宿主以 transparent / decorations: false 打开）。
 *
 * 分工：本文件管「外壳 + 数据 + 键盘 + 状态」，纯规则（时间分级 / 匹配 / 分组 /
 * 键位）在 `lib/clipboard.ts`，列表与预览是只负责展示的子组件。
 *
 * 两个契约要点：
 * - 列表**不带全文**：选中项才按 id 走 `clipboard_history_text` 拉正文；
 * - `clipboard_history_copy` 成功后**宿主自己隐藏窗口**，前端不再调 close，
 *   否则会和宿主的关闭动作叠成两次。
 */

// ---------- 列表数据 ----------

const entries = shallowRef<ClipEntry[]>([]);
/** 首次加载：只在还没有内容时铺骨架，事件触发的后台刷新不闪列表 */
const loading = ref(true);
/** 列表加载失败原因（宿主原文）；失败时清空列表，不用旧内容冒充成功 */
const listError = ref("");

/** 操作失败原因（复制 / 固定 / 删除 / 清空）：内容区顶部错误条，可关闭 / 重试 */
const actionError = ref("");
/** 失败操作的「再来一次」入口；列表 / 预览有自己的重试按钮 */
const retryAction = ref<(() => void) | null>(null);

/** 有一条写命令在飞：期间的重复操作直接丢弃，避免连点打出重复删除 */
const busy = ref(false);

// ---------- 时间 ----------

/** 相对时间的「现在」：窗口会一直开着，文案得自己走，不能只在加载时算一次 */
const now = ref(Date.now());
const groupingNow = ref(now.value);
let ticker: number | undefined;
let queryTimer: number | undefined;
let disposed = false;

// ---------- 搜索与筛选 ----------

const query = ref("");
const debouncedQuery = ref("");
const kind = ref<ClipKindFilter>("all");
const pinnedOnly = ref(false);
/** 清空确认条是否展开（清空必须先确认） */
const confirmingClear = ref(false);
const searchEl = ref<HTMLInputElement | null>(null);
const clipboardWindow = getCurrentWindow();
const maximized = ref(false);
const compactViewport = ref(false);
const compactPreviewOpen = ref(false);
let unlistenResize: (() => void) | undefined;
let compactMedia: MediaQueryList | undefined;

const filters = computed<ClipFilter>(() => ({
  query: debouncedQuery.value,
  kind: kind.value,
  pinnedOnly: pinnedOnly.value,
}));

/** 当前可见集：搜索 + 类型 + 固定三个条件的 AND 结果（保持宿主时间倒序） */
const visibleEntries = computed(() => filterEntries(entries.value, filters.value));
const groups = computed(() => groupEntries(visibleEntries.value, groupingNow.value));

/** 选中项以 **id** 维护：新记录插到最前、固定项换组、筛选改变可见集时下标都会错位 */
const visibleIds = computed(() => groups.value.flatMap((group) => group.entries.map((e) => e.id)));
const idSignature = computed(() => visibleIds.value.join(","));
const selectedId = ref<number | null>(null);
const selectedEntry = computed(
  () => entries.value.find((entry) => entry.id === selectedId.value) ?? null,
);

const pinnedCount = computed(() => entries.value.filter((entry) => entry.pinned).length);
const unfixedCount = computed(() => entries.value.length - pinnedCount.value);
/** 是否处于筛选状态（决定空态文案与底部是否显示匹配数） */
const filtering = computed(
  () => debouncedQuery.value.trim() !== "" || kind.value !== "all" || pinnedOnly.value,
);
/** 全部都是固定项时，确认条要改成「清空全部」并调用 clear(true) */
const clearIncludesPinned = computed(() => unfixedCount.value === 0);

const clearMessage = computed(() => {
  if (clearIncludesPinned.value) {
    return `将清空全部 ${entries.value.length} 条记录（含已固定项），此操作不可撤销。`;
  }
  // 没有固定项时不必再提「已固定 0 条保留」——那是零信息量的括号
  if (pinnedCount.value === 0) {
    return `将清空全部 ${entries.value.length} 条记录，此操作不可撤销。`;
  }
  return `将清空 ${unfixedCount.value} 条未固定记录（已固定 ${pinnedCount.value} 条保留）。`;
});

const statusText = computed(() => {
  const base = `共 ${entries.value.length} 条 · 已固定 ${pinnedCount.value}`;
  return filtering.value ? `${base} · 匹配 ${visibleEntries.value.length} 条` : base;
});

function flushQueryDebounce() {
  if (queryTimer !== undefined) {
    window.clearTimeout(queryTimer);
    queryTimer = undefined;
    debouncedQuery.value = query.value;
  }
}

function clearSearch() {
  window.clearTimeout(queryTimer);
  queryTimer = undefined;
  query.value = "";
  debouncedQuery.value = "";
  focusSearch();
}

watch(query, (value) => {
  window.clearTimeout(queryTimer);
  queryTimer = window.setTimeout(() => {
    queryTimer = undefined;
    if (!disposed) debouncedQuery.value = value;
  }, 90);
});

// ---------- 预览全文与三态 ----------
const previewText = ref("");
const previewLoading = ref(false);
const previewError = ref("");

/** 请求 token：快速切换选中项时，旧请求的回包不能覆盖新内容 */
let listToken = 0;
let textToken = 0;

function errorMessage(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error);
  return text.replace(/^Error:\s*/i, "").trim() || "发生未知错误";
}

// ---------- 选中项维护 ----------

/**
 * 可见集变化后保住选中项：原 id 还在就保留，否则落到当前可见第一条；
 * 没有可见项时清空选中（预览区回到引导空态）。
 */
watch(
  visibleIds,
  (ids) => {
    const next = resolveSelection(ids, selectedId.value);
    if (next !== selectedId.value) selectedId.value = next;
  },
  { immediate: true },
);

/** 选中项变化 → 按需拉全文（token 防竞态；切换时先清空，不留上一条残影） */
watch(
  selectedId,
  (id) => {
    void loadPreview(id);
  },
  { immediate: true },
);

/** 可见行位置变化（刷新 / 换组 / 筛选）后，把选中行滚进视口；不能用 now 触发，否则 30s 跳一次 */
watch(
  [selectedId, idSignature],
  () => {
    void nextTick(() => {
      if (selectedId.value === null) return;
      const row = document.querySelector<HTMLElement>(`[data-clip-id="${selectedId.value}"]`);
      row?.scrollIntoView({ block: "nearest" });
    });
  },
  { immediate: true },
);

/** 列表被清空（清空 / 删光）时收起确认条，避免留一条「清空 0 条」的空警示带 */
watch(entries, (list) => {
  if (list.length === 0) confirmingClear.value = false;
});

// ---------- 数据加载 ----------

/**
 * 重新拉列表：挂载、`clipboard://new`、窗口 focus 都走这里。
 *
 * 失败时**清空列表并显示原因**（不用旧数据冒充成功）；成功时不动选中项 id，
 * 由上面的可见集 watcher 决定保留还是回落。
 */
async function refresh(initial = false) {
  const token = ++listToken;
  if (initial) loading.value = true;
  try {
    const history = await api.clipboardHistoryList();
    if (disposed || token !== listToken) return;
    entries.value = history.entries;
    listError.value = "";
  } catch (e) {
    if (disposed || token !== listToken) return;
    entries.value = [];
    listError.value = errorMessage(e);
  } finally {
    if (!disposed && token === listToken) loading.value = false;
  }
}

/**
 * 拉某一条的全文。
 *
 * `token` 让「旧的慢请求」在回包时发现自己已过期，直接丢弃：否则快速按 ↓
 * 会看到预览内容跳回上一条 —— 这是这类按需加载最典型的竞态。
 */
async function loadPreview(id: number | null) {
  const token = ++textToken;
  previewText.value = "";
  previewError.value = "";
  if (id === null) {
    previewLoading.value = false;
    return;
  }
  previewLoading.value = true;
  try {
    const text = await api.clipboardHistoryText(id);
    if (disposed || token !== textToken) return;
    previewText.value = text;
  } catch (e) {
    if (disposed || token !== textToken) return;
    previewError.value = errorMessage(e);
  } finally {
    if (!disposed && token === textToken) previewLoading.value = false;
  }
}

// ---------- 操作 ----------

function reportError(e: unknown, retry?: () => void) {
  actionError.value = errorMessage(e);
  retryAction.value = retry ?? null;
}

function retryLast() {
  const retry = retryAction.value;
  if (!retry) return;
  actionError.value = "";
  retryAction.value = null;
  retry();
}

/** 关闭错误条时把「重试」入口一并清掉，避免留一个看不见的旧动作 */
function dismissError() {
  actionError.value = "";
  retryAction.value = null;
}

/** 复制：宿主写回剪贴板后自己隐藏窗口，前端不做任何收尾 */
async function copyEntry(id: number, stripWhitespace = false) {
  if (busy.value) return;
  busy.value = true;
  actionError.value = "";
  try {
    await api.clipboardHistoryCopy(id, stripWhitespace);
  } catch (e) {
    reportError(e, () => void copyEntry(id, stripWhitespace));
  } finally {
    busy.value = false;
  }
}

/** 去空格复制：按钮与 Ctrl+Enter 共用 */
function copyStripped(id: number) {
  void copyEntry(id, true);
}

/** 固定 / 取消固定：宿主成功后先本地改状态（分组立刻跟着动），事件刷新会再校准 */
async function togglePin(id: number) {
  const entry = entries.value.find((item) => item.id === id);
  if (entry === undefined || busy.value) return;
  busy.value = true;
  actionError.value = "";
  try {
    await api.clipboardHistorySetPinned(entry.id, !entry.pinned);
    entries.value = entries.value.map((item) =>
      item.id === entry.id ? { ...item, pinned: !entry.pinned } : item,
    );
  } catch (e) {
    reportError(e, () => void togglePin(entry.id));
  } finally {
    busy.value = false;
  }
}

/**
 * 删除一条：先按「删除前可见顺序」算好回落目标，再本地移除。
 * 宿主对已不存在的条目静默成功，所以重试是安全的。
 */
async function removeEntry(id: number) {
  if (busy.value) return;
  busy.value = true;
  actionError.value = "";
  const prevSelected = selectedId.value;
  const nextId = nextSelectionAfterRemove(visibleIds.value, id);
  selectedId.value = nextId;
  try {
    await api.clipboardHistoryRemove(id);
    entries.value = entries.value.filter((entry) => entry.id !== id);
  } catch (e) {
    selectedId.value = prevSelected;
    reportError(e, () => void removeEntry(id));
  } finally {
    busy.value = false;
  }
}

function openClearConfirm() {
  if (entries.value.length === 0) return;
  actionError.value = "";
  confirmingClear.value = true;
}

/** 清空：全部是固定项时 clear(true)，否则只清未固定项（固定项保留） */
async function clearHistory() {
  if (busy.value || entries.value.length === 0) return;
  const includePinned = clearIncludesPinned.value;
  busy.value = true;
  actionError.value = "";
  try {
    await api.clipboardHistoryClear(includePinned);
    entries.value = includePinned ? [] : entries.value.filter((entry) => entry.pinned);
    confirmingClear.value = false;
  } catch (e) {
    reportError(e, () => void clearHistory());
  } finally {
    busy.value = false;
  }
}

async function syncMaximized() {
  try {
    maximized.value = await clipboardWindow.isMaximized();
  } catch {
    maximized.value = false;
  }
}

function minimizeWindow() {
  clipboardWindow.minimize().catch(() => {});
}

function toggleMaximize() {
  clipboardWindow.toggleMaximize().catch(() => {});
}

function closeWindow() {
  api.closeClipboardWindow().catch(() => {});
}

function selectEntry(id: number) {
  selectedId.value = id;
  if (compactViewport.value) compactPreviewOpen.value = true;
}

function closeCompactPreview() {
  compactPreviewOpen.value = false;
  focusSearch();
}

function syncCompactViewport() {
  compactViewport.value = compactMedia?.matches ?? false;
  if (!compactViewport.value) compactPreviewOpen.value = false;
}

// ---------- 搜索框 ----------

function focusSearch() {
  searchEl.value?.focus();
  searchEl.value?.select();
}

function clearFilters() {
  query.value = "";
  debouncedQuery.value = "";
  kind.value = "all";
  pinnedOnly.value = false;
  focusSearch();
}

// ---------- 键盘 ----------

/**
 * 全局 keydown：结论由 `lib/clipboard.ts` 的 `resolveKey` 给（那边有单测）。
 *
 * 输入法组合（`isComposing`）期间一律不处理：中文输入时按 Enter 是「上屏」，
 * 抢过来当「复制」会把人正在打的字吃掉。
 */
function onKeydown(e: KeyboardEvent) {
  if (e.isComposing) return;

  if (compactPreviewOpen.value && e.key === "Escape") {
    e.preventDefault();
    closeCompactPreview();
    return;
  }

  // 清空确认条比全局键位更靠前：Esc 先关它，避免一次 Esc 连窗口一起关掉
  if (confirmingClear.value && e.key === "Escape") {
    e.preventDefault();
    confirmingClear.value = false;
    return;
  }

  const target = e.target as HTMLElement | null;
  const inInput =
    target !== null &&
    (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);

  flushQueryDebounce();

  const action = resolveKey({
    key: e.key,
    ctrl: e.ctrlKey,
    alt: e.altKey,
    meta: e.metaKey,
    shift: e.shiftKey,
    inInput,
    index: visibleIds.value.indexOf(selectedId.value ?? -1),
    count: visibleIds.value.length,
    // 只要输入框里有字符（哪怕只有空格）就算「有搜索词」：Esc 先清空再关窗
    hasQuery: query.value !== "",
  });
  if (action.kind === "ignore") return;
  e.preventDefault();

  switch (action.kind) {
    case "move":
      selectedId.value = visibleIds.value[action.index] ?? null;
      break;
    case "copy": {
      const id = visibleIds.value[action.index];
      if (id !== undefined) void copyEntry(id);
      break;
    }
    case "copy-stripped": {
      const id = visibleIds.value[action.index];
      if (id !== undefined) copyStripped(id);
      break;
    }
    case "toggle-pin": {
      const id = selectedId.value;
      if (id !== null) void togglePin(id);
      break;
    }
    case "remove": {
      const id = selectedId.value;
      if (id !== null) void removeEntry(id);
      break;
    }
    case "focus-search":
      focusSearch();
      break;
    case "clear-search":
      clearSearch();
      break;
    case "close":
      closeWindow();
      break;
  }
}

/**
 * 窗口重新获得焦点：聚焦并全选搜索框（像 Win+V 一样直接打字搜），
 * 同时刷新一次列表 —— 窗口隐藏期间可能错过 `clipboard://new`。
 */
function onWindowFocus() {
  if (!compactPreviewOpen.value) focusSearch();
  void refresh();
}

/** 宿主事件监听：随组件注销（见 composables/useHostEvents） */
const track = useHostEvents();

function localDayKey(timestamp: number) {
  const date = new Date(timestamp);
  return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
}

function updateClock() {
  if (disposed) return;
  const timestamp = Date.now();
  now.value = timestamp;
  if (localDayKey(timestamp) !== localDayKey(groupingNow.value)) {
    groupingNow.value = timestamp;
  }
}

function startTicker() {
  if (disposed || document.hidden || ticker !== undefined) return;
  // 相对时间每 30 秒重算一次：跨过「1 分钟」「1 小时」的边界时文案才对得上
  ticker = window.setInterval(updateClock, 30_000);
}

function stopTicker() {
  if (ticker !== undefined) {
    window.clearInterval(ticker);
    ticker = undefined;
  }
}

function onVisibilityChange() {
  if (document.hidden) {
    stopTicker();
  } else {
    updateClock();
    startTicker();
  }
}

onMounted(async () => {
  window.addEventListener("keydown", onKeydown);
  compactMedia = window.matchMedia("(max-width: 680px)");
  compactMedia.addEventListener("change", syncCompactViewport);
  syncCompactViewport();

  await syncMaximized();
  if (disposed) return;
  const stopResize = await clipboardWindow.onResized(() => {
    if (disposed) return;
    void syncMaximized();
    syncCompactViewport();
  });
  if (disposed) {
    stopResize();
    return;
  }
  unlistenResize = stopResize;

  startTicker();
  document.addEventListener("visibilitychange", onVisibilityChange);

  focusSearch();
  await refresh(true);
  if (disposed) return;
  window.addEventListener("focus", onWindowFocus);
  const stopNew = await listen(CLIPBOARD_EVENT_NEW, () => {
    if (!disposed) void refresh();
  });
  if (disposed) {
    stopNew();
    return;
  }
  track(stopNew);
});

onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("focus", onWindowFocus);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  unlistenResize?.();
  if (compactMedia) {
    compactMedia.removeEventListener("change", syncCompactViewport);
  }
  window.clearTimeout(queryTimer);
  if (ticker !== undefined) {
    window.clearInterval(ticker);
    ticker = undefined;
  }
});
</script>

<template>
  <div class="panel" :class="{ 'compact-preview': compactViewport && compactPreviewOpen }">
    <!-- 顶部 36px：身份 · 计数 · 窗控。清空属于内容操作，放到工具栏 -->
    <header class="shell-top" data-tauri-drag-region>
      <span class="top-ico" aria-hidden="true">
        <ToolIcon plugin-id="system" feature-id="clipboard-history" />
      </span>
      <h1 id="clipboard-title" class="top-title" data-tauri-drag-region>剪贴板历史</h1>
      <span class="top-count" data-tauri-drag-region :title="`共 ${entries.length} 条记录`">{{
        entries.length
      }}</span>
      <span class="top-local" data-tauri-drag-region>
        <span class="local-dot" aria-hidden="true" />仅保存在本机
      </span>
      <span class="top-spacer" data-tauri-drag-region />
      <button
        class="win-btn"
        type="button"
        title="最小化"
        aria-label="最小化"
        @click="minimizeWindow"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8h9" /></svg>
      </button>
      <button
        class="win-btn"
        type="button"
        :title="maximized ? '还原' : '最大化'"
        :aria-label="maximized ? '还原' : '最大化'"
        @click="toggleMaximize"
      >
        <svg v-if="!maximized" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3.5" y="3.5" width="9" height="9" rx="1.2" />
        </svg>
        <svg v-else viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3" y="5.5" width="7.5" height="7.5" rx="1.2" />
          <path
            d="M5.8 5.5V4.2a1.2 1.2 0 0 1 1.2-1.2h5.8a1.2 1.2 0 0 1 1.2 1.2v5.8a1.2 1.2 0 0 1-1.2 1.2h-1.3"
          />
        </svg>
      </button>
      <button
        class="win-btn close"
        type="button"
        title="关闭（Esc）"
        aria-label="关闭"
        @click="closeWindow"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" />
        </svg>
      </button>
    </header>

    <!-- 内容区：只有内部面板滚动，页面整体不滚 -->
    <main class="shell-main">
      <!-- 清空确认条：内容区顶部的警示带；Esc 等价「取消」 -->
      <div v-if="confirmingClear" class="confirm-band" role="group" aria-label="清空历史确认">
        <span class="confirm-ico" aria-hidden="true">&#xe7ba;</span>
        <span class="confirm-text">{{ clearMessage }}</span>
        <button class="btn sm confirm-danger" type="button" :disabled="busy" @click="clearHistory">
          {{ clearIncludesPinned ? "清空全部" : "清空" }}
        </button>
        <button class="btn sm ghost" type="button" @click="confirmingClear = false">取消</button>
      </div>

      <!-- 宿主命令失败：原文摆出来（不吞），能重试也能关掉 -->
      <div v-if="actionError" class="notice err" role="alert">
        <span class="notice-ico" aria-hidden="true">&#xe7ba;</span>
        <span class="notice-text" :title="actionError">{{ actionError }}</span>
        <button v-if="retryAction" class="notice-btn" type="button" @click="retryLast">重试</button>
        <button
          class="notice-btn notice-x"
          type="button"
          aria-label="关闭错误提示"
          @click="dismissError"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" />
          </svg>
        </button>
      </div>

      <section class="workspace-bar" aria-labelledby="clipboard-title">
        <div class="command-search">
          <span class="search-ico" aria-hidden="true">&#xe721;</span>
          <input
            ref="searchEl"
            v-model="query"
            class="search-input"
            type="text"
            placeholder="搜索内容或来源进程"
            aria-label="搜索剪贴板历史"
            spellcheck="false"
            autocomplete="off"
          />
          <button
            v-if="query"
            class="search-clear"
            type="button"
            aria-label="清空搜索"
            title="清空搜索"
            @click="clearSearch()"
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" />
            </svg>
          </button>
          <span v-else class="search-hint"><span class="kbd">Esc</span>清空</span>
        </div>
        <button
          class="clear-action"
          type="button"
          title="清空历史（先确认）"
          :disabled="busy || entries.length === 0"
          @click="openClearConfirm"
        >
          <span aria-hidden="true">&#xe74d;</span>清空
        </button>
      </section>

      <div class="filter-bar">
        <div class="filters" role="group" aria-label="按类型筛选">
          <button
            v-for="option in KIND_FILTERS"
            :key="option.value"
            class="filter-tab"
            :class="{ active: kind === option.value }"
            type="button"
            :aria-pressed="kind === option.value"
            @click="kind = option.value"
          >
            {{ option.label }}
          </button>
          <button
            class="filter-tab pin-filter"
            :class="{ active: pinnedOnly }"
            type="button"
            :aria-pressed="pinnedOnly"
            title="只看已固定"
            @click="pinnedOnly = !pinnedOnly"
          >
            <span class="filter-ico" aria-hidden="true">&#xe840;</span>已固定
          </button>
        </div>
        <span class="match-count" aria-live="polite">
          {{ filtering ? `${visibleEntries.length} / ${entries.length}` : entries.length }} 条
        </span>
      </div>

      <div class="body">
        <section class="list-pane" aria-label="历史记录" aria-labelledby="clipboard-title">
          <!-- 加载中：3 行骨架，不闪空白 -->
          <div v-if="loading" class="pane-state">
            <div class="skeleton">
              <div v-for="i in 3" :key="i" class="skeleton-row" />
            </div>
          </div>

          <!-- 加载失败：原因 + 重试，不保留旧内容 -->
          <div v-else-if="listError" class="pane-state">
            <div class="empty guide">
              <div class="empty-ico" aria-hidden="true">&#xe7ba;</div>
              <div class="empty-title">历史加载失败</div>
              <div class="err-text">{{ listError }}</div>
              <div class="empty-actions">
                <button class="btn sm" type="button" @click="refresh(true)">重试</button>
              </div>
            </div>
          </div>

          <!-- 真的没有记录：给出下一步 -->
          <div v-else-if="entries.length === 0" class="pane-state">
            <div class="empty guide">
              <div class="empty-ico" aria-hidden="true">&#xe77f;</div>
              <div class="empty-title">还没有记录</div>
              <div>复制点什么，这里就会出现</div>
            </div>
          </div>

          <!-- 有记录但被搜索 / 筛选清空：给「清除筛选」 -->
          <div v-else-if="visibleEntries.length === 0" class="pane-state">
            <div class="empty guide">
              <div class="empty-ico" aria-hidden="true">&#xe721;</div>
              <div class="empty-title">没有匹配的记录</div>
              <div>换个关键词，或放宽筛选条件</div>
              <div class="empty-actions">
                <button class="btn sm" type="button" @click="clearFilters">清除筛选</button>
              </div>
            </div>
          </div>

          <ClipboardList
            v-else
            :groups="groups"
            :selected-id="selectedId"
            :now="now"
            @select="selectEntry"
            @copy="copyEntry"
          />
        </section>

        <ClipboardPreview
          class="preview-pane"
          :entry="selectedEntry"
          :text="previewText"
          :loading="previewLoading"
          :error="previewError"
          :compact="compactViewport"
          @copy="copyEntry"
          @copy-stripped="copyStripped"
          @toggle-pin="togglePin"
          @remove="removeEntry"
          @retry="loadPreview(selectedId)"
          @back="closeCompactPreview"
        />
      </div>
    </main>

    <!-- 底部 ≥32px：统一外壳（surface 底、1px 顶边框、fs-xs、muted） -->
    <footer class="kbd-bar shell-bottom">
      <span class="item"><span class="kbd">↑</span><span class="kbd">↓</span>选择</span>
      <span class="item"><span class="kbd">Enter</span>复制</span>
      <span class="item"><span class="kbd">Ctrl</span><span class="kbd">Enter</span>去空格</span>
      <span class="item"><span class="kbd">Ctrl</span><span class="kbd">P</span>固定</span>
      <span class="item"><span class="kbd">Del</span>删除</span>
      <span class="item"><span class="kbd">Esc</span>关闭</span>
      <span class="spacer" />
      <span class="status">{{ statusText }} · 本机历史</span>
    </footer>
  </div>
</template>

<style>
/* 窗口是透明 + 无装饰的（宿主侧 decorations: false）：body 不能再保留 base.css 的
   --kt-bg 底色，否则面板圆角的四个角会露出一块底色。手法与 QuickLauncher.vue 一致。

   选择器必须是 `html body`（0,0,2）而不是 `body`（0,0,1）：SFC 样式先于 base.css
   注入，同特异性时后者的 `body { background: var(--kt-bg) }` 会赢，四角又会露底色。
   reset / 字体 / 行高已在 base.css。 */
html body {
  background: transparent;
}
body {
  overflow: hidden;
}
</style>

<style scoped>
.panel {
  height: 100vh;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  overflow: hidden;
}

/* ---------- 顶部 36px（统一 chrome 配色） ---------- */
.shell-top {
  flex: 0 0 36px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-left: var(--kt-space-3);
  background: var(--kt-chrome-bg);
  color: var(--kt-chrome-fg);
  border-bottom: 1px solid var(--kt-chrome-border);
  user-select: none;
}
.top-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
  line-height: 1;
}
.top-ico:has(> .tool-pictogram[data-icon-key]) {
  font-size: 22px;
}
.top-title {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 600;
  line-height: 1;
  color: var(--kt-chrome-fg-strong);
}
.top-count {
  min-width: 18px;
  padding: 1px 6px;
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  color: var(--kt-chrome-fg-dim);
  background: var(--kt-chrome-active-bg);
  border: 1px solid var(--kt-chrome-border);
  border-radius: var(--kt-radius-full);
  text-align: center;
}
.top-local {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
}
.local-dot {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}
/* 空白区也带 drag-region：整条标题栏都能拖 */
.top-spacer {
  flex: 1;
  align-self: stretch;
}
.win-btn {
  width: 44px;
  align-self: stretch;
  display: grid;
  place-items: center;
  border: 0;
  background: transparent;
  color: var(--kt-chrome-fg);
  cursor: pointer;
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    color var(--kt-dur-fast) var(--kt-ease);
}
.win-btn:hover {
  background: var(--kt-chrome-hover-bg);
  color: var(--kt-chrome-fg-strong);
}
/* 关闭符号用 SVG 画，不依赖系统字体里那个字符的观感（照 App.vue 标题栏） */
.win-btn svg {
  width: var(--kt-icon-ctl);
  height: var(--kt-icon-ctl);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.25;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.win-btn.close:hover {
  background: var(--kt-chrome-close-hover);
  color: var(--kt-text-inverse);
}

/* ---------- 内容区 ---------- */
.shell-main {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

/* 清空确认条：警示带占内容区顶部一行，不浮在列表上、不遮挡操作 */
.confirm-band {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2) var(--kt-space-3);
  font-size: var(--kt-fs-sm);
  color: var(--kt-text);
  background: var(--kt-warning-soft);
  border-bottom: 1px solid var(--kt-border);
}
.confirm-ico {
  flex-shrink: 0;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
  color: var(--kt-warning);
}
.confirm-text {
  flex: 1;
  min-width: 0;
}
/* 破坏性确认按钮用 danger 实心；hover 只降透明度（没有 danger-hover 令牌） */
.btn.confirm-danger {
  background: var(--kt-danger);
  border-color: var(--kt-danger);
  color: var(--kt-text-inverse);
}
.btn.confirm-danger:hover:not(:disabled) {
  background: var(--kt-danger);
  opacity: 0.88;
}

/* 操作失败条：danger-soft 底 + 原文，能重试 / 关闭 */
.notice.err {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-1) var(--kt-space-2) var(--kt-space-1) var(--kt-space-3);
  font-size: var(--kt-fs-xs);
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-bottom: 1px solid var(--kt-border);
}
.notice-ico {
  flex-shrink: 0;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
  line-height: 1;
}
.notice-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.notice-btn {
  flex-shrink: 0;
  display: grid;
  place-items: center;
  padding: 2px var(--kt-space-2);
  font-size: var(--kt-fs-xs);
  color: var(--kt-danger);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}
.notice-btn:hover {
  background: var(--kt-surface);
  border-color: var(--kt-border);
}
.notice-x {
  padding: 2px;
  width: 22px;
  height: 22px;
}
.notice-x svg {
  width: 12px;
  height: 12px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
}

/* ---------- 工具栏：搜索是主入口，清空是低频次操作 ---------- */
.workspace-bar {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-2);
  background: var(--kt-surface);
}
.command-search {
  position: relative;
  flex: 1;
  min-width: 0;
  height: 38px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 10px 0 12px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    border-color var(--kt-dur-fast) var(--kt-ease),
    box-shadow var(--kt-dur-fast) var(--kt-ease);
}
.command-search:focus-within {
  background: var(--kt-surface);
  border-color: var(--kt-accent);
  box-shadow: 0 0 0 3px var(--kt-accent-soft);
}
.search-ico {
  flex-shrink: 0;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
}
.search-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font: inherit;
  font-size: var(--kt-fs-md);
}
.search-input::placeholder {
  color: var(--kt-text-muted);
}
.search-hint {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.search-clear {
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}
.search-clear:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.search-clear svg {
  width: 12px;
  height: 12px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
}
.clear-action {
  height: 34px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  white-space: nowrap;
}
.clear-action > span {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}
.clear-action:hover:not(:disabled) {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.clear-action:disabled {
  color: var(--kt-text-muted);
  cursor: default;
  opacity: 0.55;
}

.filter-bar {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 0 var(--kt-space-4);
  background: var(--kt-surface);
  border-bottom: 1px solid var(--kt-border);
}
.filters {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: stretch;
  gap: 2px;
  overflow-x: auto;
  scrollbar-width: none;
}
.filters::-webkit-scrollbar {
  display: none;
}
.filter-tab {
  position: relative;
  flex: 0 0 auto;
  min-height: 34px;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  white-space: nowrap;
}
.filter-tab:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.filter-tab.active {
  color: var(--kt-text);
  font-weight: 600;
}
.filter-tab.active::after {
  content: "";
  position: absolute;
  right: 9px;
  bottom: -1px;
  left: 9px;
  height: 2px;
  background: var(--kt-accent);
}
.pin-filter {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.pin-filter::before {
  content: "";
  width: 1px;
  height: 14px;
  margin-right: var(--kt-space-2);
  background: var(--kt-border);
}
.filter-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-xs);
  line-height: 1;
}
.match-count {
  flex-shrink: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

/* ---------- 双区：历史列表 + 稳定宽度的预览检查器 ---------- */
.body {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(288px, 38%);
  overflow: hidden;
}
.list-pane {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
}
.preview-pane {
  min-width: 0;
  min-height: 0;
  border-left: 1px solid var(--kt-border);
}
/* 列表区的三态容器：自己滚动，不撑破内容区 */
.pane-state {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--kt-space-3) var(--kt-space-4);
}
.pane-state .empty {
  margin: 0;
}
.err-text {
  max-width: 100%;
  word-break: break-word;
  color: var(--kt-danger);
}

/* ---------- 底部 32–160px（统一外壳，内容由模块决定） ---------- */
.shell-bottom {
  flex: 0 0 auto;
  min-height: 32px;
  max-height: 160px;
  overflow: auto;
  flex-wrap: wrap;
  row-gap: var(--kt-space-1);
  background: var(--kt-surface);
}
.shell-bottom .spacer {
  flex: 1;
}
.status {
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

/* 窄窗口只用于极端浏览器预览；实际 Tauri 窗口最小宽度为 720px。 */
@media (max-width: 780px) {
  .body {
    grid-template-columns: minmax(0, 1fr) 300px;
  }
  .top-local {
    display: none;
  }
}

@media (max-width: 680px) {
  .body {
    display: flex;
  }
  .list-pane {
    flex: 1;
  }
  .preview-pane {
    display: none;
  }
  .panel.compact-preview .list-pane {
    display: none;
  }
  .panel.compact-preview .workspace-bar,
  .panel.compact-preview .filter-bar {
    display: none;
  }
  .panel.compact-preview .preview-pane {
    width: 100%;
    display: flex;
    border-left: 0;
  }
}

@media (max-width: 520px) {
  .workspace-bar {
    padding-right: var(--kt-space-4);
    padding-left: var(--kt-space-4);
  }
  .filter-bar {
    padding: 0 var(--kt-space-4);
  }
  .clear-action {
    width: 34px;
    justify-content: center;
    padding: 0;
    font-size: 0;
  }
  .clear-action > span {
    font-size: var(--kt-icon-sm);
  }
  .search-hint {
    display: none;
  }
}

/* ---------- 焦点可见（base.css 只给了 .input 的边框反馈） ---------- */
.btn:focus-visible,
.filter-tab:focus-visible,
.search-clear:focus-visible,
.clear-action:focus-visible,
.notice-btn:focus-visible,
.win-btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
/* 顶部按钮 / 错误条按钮贴边，描边向内收才不会被面板裁掉 */
.win-btn:focus-visible,
.notice-btn:focus-visible {
  outline-offset: -2px;
}
</style>
