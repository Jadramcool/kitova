<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  shallowRef,
  useTemplateRef,
  watch,
} from "vue";
import {
  browseLauncherItems,
  ensurePinyinLoaded,
  isPinyinLoaded,
  moveLauncherSelection,
  rankLauncherItems,
  rankLauncherItemsForInput,
} from "../../lib/launcher";
import type { LauncherMoveDirection, LauncherNavigationSection } from "../../lib/launcher";
import { openContextMenu } from "../../composables/useContextMenu";
import {
  QuickInputError,
  quickInputChipLabel,
  quickInputSummary,
  readClipboardPayload,
  replaceQuickInputText,
  type PendingQuickInput,
} from "../../lib/quickInput";
import type { LauncherItem, LauncherQueryError, LauncherResult } from "../../types/launcher";
import LauncherCard from "./LauncherCard.vue";
import LauncherPinnedItem from "./LauncherPinnedItem.vue";
import LauncherResultsSection from "./LauncherResultsSection.vue";
import LauncherToolChip from "./LauncherToolChip.vue";

const props = withDefaults(
  defineProps<{
    items: LauncherItem[];
    results?: LauncherResult[];
    loading?: boolean;
    scanning?: boolean;
    runningKey?: string;
    resultLoading?: boolean;
    resultStale?: boolean;
    resultRunningKey?: string;
    warning?: string;
    error?: string;
    resultError?: string;
    resultErrors?: LauncherQueryError[];
    placeholder?: string;
    iconEpoch?: number;
  }>(),
  {
    results: () => [],
    loading: false,
    scanning: false,
    runningKey: "",
    resultLoading: false,
    resultStale: false,
    resultRunningKey: "",
    warning: "",
    error: "",
    resultError: "",
    resultErrors: () => [],
    placeholder: "搜索应用、工具或拼音首字母…",
    iconEpoch: 0,
  },
);

const emit = defineEmits<{
  activate: [item: LauncherItem, quickInput: PendingQuickInput | null];
  activateResult: [result: LauncherResult];
  close: [];
  openMain: [];
  refresh: [];
  pin: [item: LauncherItem];
  queryChange: [query: string];
}>();

const query = shallowRef("");
const selected = shallowRef(0);
const pinyinReady = shallowRef(isPinyinLoaded());
let disposed = false;
const quickInput = shallowRef<PendingQuickInput | null>(null);
const quickInputError = shallowRef("");
const inputEl = useTemplateRef<HTMLInputElement>("launcherInput");
const inlineText = computed(() =>
  Boolean(quickInput.value?.textPreview && !quickInput.value.files.length),
);
const hasInputContent = computed(
  () => inlineText.value || query.value.length > 0 || Boolean(quickInput.value),
);
const inputValue = computed({
  get: () => (inlineText.value ? (quickInput.value?.text ?? "") : query.value),
  set: (value: string) => {
    if (!inlineText.value || !quickInput.value) {
      query.value = value;
      return;
    }
    try {
      quickInput.value = replaceQuickInputText(quickInput.value, value);
      quickInputError.value = "";
    } catch (error) {
      quickInputError.value =
        error instanceof QuickInputError ? error.message : `更新粘贴内容失败：${String(error)}`;
    }
  },
});

const browsing = computed(() => !query.value.trim() && !quickInput.value);
const searchResults = computed(() => {
  void pinyinReady.value;
  return quickInput.value
    ? rankLauncherItemsForInput(props.items, query.value, quickInput.value.types).slice(0, 12)
    : rankLauncherItems(props.items, query.value).slice(0, 12);
});
const browse = computed(() => browseLauncherItems(props.items));
const MAX_VISIBLE_PLUGIN_RESULTS = 5;
const visibleResults = computed(() =>
  quickInput.value || !query.value.trim() ? [] : props.results.slice(0, MAX_VISIBLE_PLUGIN_RESULTS),
);
const coreItems = computed(() => (browsing.value ? browse.value.flat : searchResults.value));
type LauncherSelection =
  { kind: "result"; result: LauncherResult } | { kind: "item"; item: LauncherItem };
const currentSelections = computed<LauncherSelection[]>(() => [
  ...coreItems.value.map((item): LauncherSelection => ({ kind: "item", item })),
  ...visibleResults.value.map((result): LauncherSelection => ({ kind: "result", result })),
]);
const resultSelectionIndex = computed(() => selected.value - coreItems.value.length);
const currentCount = computed(() => currentSelections.value.length);
const navigationSections = computed<LauncherNavigationSection[]>(() => {
  const sections: LauncherNavigationSection[] = [];
  if (browsing.value) {
    if (browse.value.apps.length) {
      sections.push({ start: 0, count: browse.value.apps.length, columns: 6 });
    }
    if (browse.value.tools.length) {
      sections.push({
        start: browse.value.apps.length,
        count: browse.value.tools.length,
        columns: 4,
      });
    }
    if (browse.value.pinned.length) {
      sections.push({
        start: browse.value.apps.length + browse.value.tools.length,
        count: browse.value.pinned.length,
        columns: 6,
      });
    }
  } else if (searchResults.value.length) {
    sections.push({ start: 0, count: searchResults.value.length, columns: 6 });
  }

  if (visibleResults.value.length) {
    sections.push({
      start: coreItems.value.length,
      count: visibleResults.value.length,
      columns: 1,
    });
  }
  return sections;
});
const appSectionLabel = computed(() =>
  browse.value.apps.some((item) => item.recentAt > 0) ? "最近使用" : "全部应用",
);
const statusText = computed(() => props.error || props.warning);
const activePlaceholder = computed(() =>
  quickInput.value ? "搜索能处理这次粘贴内容的工具…" : props.placeholder,
);
const selectedEntry = computed(() => currentSelections.value[selected.value]);
const waitingForPluginResults = computed(
  () => !quickInput.value && (props.resultLoading || props.resultStale),
);
const pluginResultsUnavailable = computed(
  () => !quickInput.value && (Boolean(props.resultError) || props.resultErrors.length > 0),
);
const showPluginResults = computed(() => !quickInput.value && query.value.trim().length > 0);

watch(query, (value) => {
  if (!quickInput.value) emit("queryChange", value);
  if (value.trim() && !pinyinReady.value) {
    void ensurePinyinLoaded().then((loaded) => {
      if (loaded && !disposed) pinyinReady.value = true;
    });
  }
});

onBeforeUnmount(() => {
  disposed = true;
});

watch(
  query,
  () => {
    selected.value = 0;
  },
  { immediate: true },
);

watch(currentCount, (count) => {
  if (count === 0) {
    selected.value = 0;
  } else if (selected.value >= count) {
    selected.value = count - 1;
  }
});

watch(selected, () => {
  void nextTick(() => {
    document
      .querySelector(
        ".launcher-result-row.selected, .launcher-card.selected, .launcher-tool-chip.selected, .launcher-pinned-item.selected",
      )
      ?.scrollIntoView({ block: "nearest" });
  });
});

function activate(item: LauncherItem | undefined) {
  if (item) emit("activate", item, quickInput.value);
}

function activateResult(result: LauncherResult) {
  if (!quickInput.value && !props.resultLoading && !props.resultStale) {
    emit("activateResult", result);
  }
}

function activateSelected() {
  const entry = selectedEntry.value;
  if (entry?.kind === "result") {
    activateResult(entry.result);
  } else {
    activate(entry?.item);
  }
}

function clearQuickInput() {
  quickInput.value = null;
  quickInputError.value = "";
  selected.value = 0;
  if (query.value.trim()) {
    emit("queryChange", query.value);
  }
  void nextTick(() => inputEl.value?.focus());
}

function clearInput() {
  if (inlineText.value) {
    clearQuickInput();
    return;
  }
  if (query.value.length > 0) {
    query.value = "";
    selected.value = 0;
    void nextTick(() => inputEl.value?.focus());
    return;
  }
  if (quickInput.value) {
    clearQuickInput();
  }
}

function onPaste(event: ClipboardEvent) {
  try {
    const parsed = readClipboardPayload(event.clipboardData);
    if (!parsed) return;
    event.preventDefault();
    quickInput.value = parsed;
    quickInputError.value = "";
    query.value = "";
    emit("queryChange", "");
    selected.value = 0;
    void nextTick(() => {
      inputEl.value?.focus();
      if (!parsed.files.length) {
        inputEl.value?.setSelectionRange(parsed.text.length, parsed.text.length);
      }
    });
  } catch (error) {
    event.preventDefault();
    quickInput.value = null;
    quickInputError.value =
      error instanceof QuickInputError ? error.message : `读取粘贴内容失败：${String(error)}`;
  }
}

function openItemContextMenu(item: LauncherItem, event: MouseEvent) {
  openContextMenu(
    [
      {
        id: "open",
        label: item.runnable ? "打开" : (item.notice ?? "当前不可打开"),
        shortcut: "Enter",
        disabled: !item.runnable,
        action: () => activate(item),
      },
      {
        id: "pin",
        label: item.pinned ? "取消固定" : "固定到入口",
        shortcut: "Ctrl+P",
        action: () => emit("pin", item),
      },
      { kind: "separator" },
      {
        id: "copy-name",
        label: "复制名称",
        action: () => void navigator.clipboard.writeText(item.name).catch(() => {}),
      },
    ],
    event.clientX,
    event.clientY,
  );
}

function moveSelection(direction: LauncherMoveDirection) {
  selected.value = moveLauncherSelection(selected.value, direction, navigationSections.value);
}

function onKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    if (hasInputContent.value) {
      clearInput();
    } else {
      emit("close");
    }
    return;
  }
  if (
    inlineText.value &&
    event.target === inputEl.value &&
    (event.key === "ArrowLeft" || event.key === "ArrowRight")
  ) {
    return;
  }
  if (event.key === "ArrowRight") {
    event.preventDefault();
    moveSelection("right");
    return;
  }
  if (event.key === "ArrowLeft") {
    event.preventDefault();
    moveSelection("left");
    return;
  }
  if (event.key === "ArrowDown") {
    event.preventDefault();
    moveSelection("down");
    return;
  }
  if (event.key === "ArrowUp") {
    event.preventDefault();
    moveSelection("up");
    return;
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "p") {
    event.preventDefault();
    if (selectedEntry.value?.kind === "item") emit("pin", selectedEntry.value.item);
    return;
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "r") {
    event.preventDefault();
    if (!props.scanning) emit("refresh");
    return;
  }
  if (event.key === "Enter") {
    event.preventDefault();
    activateSelected();
  }
}

function reset() {
  query.value = "";
  selected.value = 0;
  quickInput.value = null;
  quickInputError.value = "";
  void nextTick(() => inputEl.value?.focus());
}

onMounted(() => {
  void nextTick(() => inputEl.value?.focus());
});

defineExpose({ reset });
</script>

<template>
  <div class="launcher-panel" @keydown="onKeydown" @paste="onPaste">
    <div class="launcher-search" :class="{ 'has-quick-input': quickInput }">
      <span class="search-logo" aria-hidden="true">
        <svg class="launcher-icon launcher-icon-search" viewBox="0 0 24 24" fill="currentColor">
          <path
            fill-rule="evenodd"
            d="M10.5 3a7.5 7.5 0 1 0 4.66 13.36l4.49 4.49a1.1 1.1 0 0 0 1.56-1.56l-4.49-4.49A7.5 7.5 0 0 0 10.5 3Zm0 2.1a5.4 5.4 0 1 1 0 10.8 5.4 5.4 0 0 1 0-10.8Z"
            clip-rule="evenodd"
          />
        </svg>
      </span>
      <div
        v-if="quickInput && !inlineText"
        class="quick-input-chip"
        :title="quickInputSummary(quickInput)"
        aria-live="polite"
      >
        <span class="quick-input-chip-icon" aria-hidden="true">&#xe77f;</span>
        <span class="quick-input-chip-label">{{ quickInputChipLabel(quickInput) }}</span>
        <button
          class="quick-input-clear"
          type="button"
          title="清除粘贴内容"
          aria-label="清除粘贴内容"
          @click="clearQuickInput"
        >
          <span aria-hidden="true">&#xe711;</span>
        </button>
      </div>
      <input
        ref="launcherInput"
        v-model="inputValue"
        class="search-input"
        :placeholder="activePlaceholder"
        spellcheck="false"
        autocomplete="off"
        aria-label="搜索应用、Kitova 工具或插件结果"
      />
      <button
        v-if="inlineText"
        class="inline-input-clear"
        type="button"
        title="清除粘贴文本"
        aria-label="清除粘贴文本"
        @click="clearQuickInput"
      >
        <span aria-hidden="true">&#xe711;</span>
      </button>
      <button
        class="home-button"
        type="button"
        title="打开 Kitova 主页面"
        aria-label="打开 Kitova 主页面"
        @click="emit('openMain')"
      >
        <svg class="launcher-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <path
            fill-rule="evenodd"
            d="M12 3 3 10.5V21h6v-6h6v6h6V10.5L12 3Zm-2 12h4v6h-4v-6Z"
            clip-rule="evenodd"
          />
        </svg>
      </button>
      <button
        class="refresh-button"
        :class="{ spinning: scanning }"
        type="button"
        :disabled="scanning"
        title="重新扫描开始菜单（Ctrl+R）"
        aria-label="重新扫描开始菜单"
        @click="emit('refresh')"
      >
        <svg class="launcher-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <path
            d="M17.65 6.35A7.95 7.95 0 0 0 12 4a8 8 0 1 0 7.73 10h-2.08A6 6 0 1 1 12 6c1.66 0 3.14.69 4.22 1.78L13 11h7V4l-2.35 2.35Z"
          />
        </svg>
      </button>
      <span class="kbd">Esc</span>
    </div>

    <div v-if="statusText" class="launcher-alert" role="status">{{ statusText }}</div>
    <div v-if="quickInputError" class="launcher-alert err" role="alert">{{ quickInputError }}</div>

    <div class="launcher-content">
      <template v-if="loading && items.length === 0">
        <div class="skeleton-grid" aria-hidden="true">
          <div v-for="index in 12" :key="index" class="skeleton-tile">
            <span class="skeleton-icon" />
            <span class="skeleton-name" />
          </div>
        </div>
      </template>

      <template v-else>
        <template v-if="browsing">
          <section v-if="browse.apps.length" class="launcher-section">
            <div class="section-head">
              <span>{{ appSectionLabel }}</span>
              <span v-if="scanning">正在扫描…</span>
            </div>
            <div class="card-grid" role="listbox" aria-label="应用">
              <LauncherCard
                v-for="(item, index) in browse.apps"
                :key="item.key"
                :item="item"
                :selected="index === selected"
                :running="runningKey === item.key"
                :icon-epoch="iconEpoch"
                @contextmenu.prevent.stop="openItemContextMenu(item, $event)"
                @activate="activate"
              />
            </div>
          </section>

          <section v-if="browse.tools.length" class="launcher-section tools-section">
            <div class="section-head">
              <span>Kitova 工具</span>
            </div>
            <div class="tool-grid" role="listbox" aria-label="Kitova 工具">
              <LauncherToolChip
                v-for="(item, index) in browse.tools"
                :key="item.key"
                class="launcher-tool-chip"
                :item="item"
                :selected="browse.apps.length + index === selected"
                :running="runningKey === item.key"
                @contextmenu.prevent.stop="openItemContextMenu(item, $event)"
                @activate="activate"
              />
            </div>
          </section>

          <section class="launcher-section pinned-section">
            <div class="section-head">
              <span>固定入口</span>
            </div>
            <div
              v-if="browse.pinned.length"
              class="pinned-grid"
              role="listbox"
              aria-label="固定入口"
            >
              <LauncherPinnedItem
                v-for="(item, index) in browse.pinned"
                :key="item.key"
                class="launcher-pinned-item"
                :item="item"
                :selected="browse.apps.length + browse.tools.length + index === selected"
                :running="runningKey === item.key"
                :icon-epoch="iconEpoch"
                @contextmenu.prevent.stop="openItemContextMenu(item, $event)"
                @activate="activate"
              />
            </div>
            <div v-else class="pinned-empty">
              在应用或 Kitova 工具上按
              <span class="kbd">Ctrl</span>
              <span class="kbd">P</span>
              固定到这里
            </div>
          </section>
        </template>

        <section v-else-if="searchResults.length" class="launcher-section">
          <div class="section-head">
            <span>应用与 Kitova 工具</span>
          </div>
          <div class="card-grid result-grid" role="listbox" aria-label="应用与 Kitova 工具搜索结果">
            <LauncherCard
              v-for="(item, index) in searchResults"
              :key="item.key"
              :item="item"
              :selected="index === selected"
              :running="runningKey === item.key"
              :icon-epoch="iconEpoch"
              @contextmenu.prevent.stop="openItemContextMenu(item, $event)"
              @activate="activate"
            />
          </div>
        </section>

        <LauncherResultsSection
          v-if="showPluginResults"
          :results="visibleResults"
          :errors="resultErrors"
          :selected-index="resultSelectionIndex"
          :loading="resultLoading"
          :stale="resultStale"
          :running-key="resultRunningKey"
          :transport-error="resultError"
          @activate="activateResult"
        />
      </template>

      <div
        v-if="
          !loading && !waitingForPluginResults && !pluginResultsUnavailable && currentCount === 0
        "
        class="launcher-empty"
      >
        <span class="empty-icon" aria-hidden="true">&#xe721;</span>
        <strong>{{
          quickInput
            ? query.trim()
              ? `没有工具能同时处理「${query.trim()}」和这次粘贴内容`
              : "没有工具支持这次粘贴的内容"
            : query.trim()
              ? `没有匹配「${query.trim()}」的条目`
              : "还没有可启动的条目"
        }}</strong>
        <span>{{
          quickInput
            ? "换个内容，或清除粘贴内容后重试。"
            : query.trim()
              ? "试试应用名、拼音首字母或工具关键字"
              : "重新扫描 Windows 应用列表后再试"
        }}</span>
        <div class="empty-actions">
          <button v-if="quickInput" class="empty-button" type="button" @click="clearQuickInput">
            清除粘贴内容
          </button>
          <button v-if="query" class="empty-button" type="button" @click="query = ''">
            清空搜索
          </button>
          <button
            class="empty-button primary"
            type="button"
            :disabled="scanning"
            @click="emit('refresh')"
          >
            重新扫描
          </button>
        </div>
      </div>
    </div>

    <div class="kbd-bar">
      <span class="key-hint"> <span class="kbd">←↑↓→</span>选择 </span>
      <span class="key-hint"><span class="kbd">Enter</span>打开</span>
      <span class="key-hint"><span class="kbd">Ctrl</span><span class="kbd">V</span>粘贴内容</span>
      <span v-if="selectedEntry?.kind === 'item'" class="key-hint">
        <span class="kbd">Ctrl</span><span class="kbd">P</span>固定
      </span>
      <span class="key-hint"><span class="kbd">Ctrl</span><span class="kbd">R</span>扫描</span>
      <span class="footer-spacer" />
      <span v-if="runningKey || resultRunningKey" class="footer-running">正在处理…</span>
    </div>
  </div>
</template>

<style scoped>
.launcher-panel {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 0;
  box-shadow:
    inset 0 1px 12px color-mix(in srgb, #ffffff 18%, transparent),
    inset 0 0 0 1px color-mix(in srgb, var(--kt-border) 16%, transparent);
  /* 与 Windows 11 DWM 的窗口圆角对齐；12px 会大于原生窗口轮廓。 */
  border-radius: var(--kt-radius-md);
}

.launcher-search {
  position: relative;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4);
}

.launcher-search::after {
  content: "";
  position: absolute;
  right: var(--kt-space-4);
  bottom: 0;
  left: var(--kt-space-4);
  height: 1px;
  pointer-events: none;
  background: linear-gradient(
    90deg,
    transparent 0%,
    color-mix(in srgb, var(--kt-border) 42%, transparent) 18%,
    color-mix(in srgb, var(--kt-border) 42%, transparent) 82%,
    transparent 100%
  );
}

.search-logo {
  flex: 0 0 auto;
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
}

.launcher-icon {
  width: 18px;
  height: 18px;
  display: block;
}

.launcher-icon-search {
  width: 20px;
  height: 20px;
}

.search-input {
  flex: 1;
  min-width: 0;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font: inherit;
  font-size: var(--kt-fs-xl);
}

.search-input::placeholder {
  color: var(--kt-text-muted);
}

.has-quick-input .search-input {
  font-size: var(--kt-fs-lg);
}

.refresh-button,
.home-button {
  flex: 0 0 auto;
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  transition:
    color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}

.refresh-button:hover,
.home-button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.home-button:focus-visible,
.refresh-button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.refresh-button:disabled {
  cursor: default;
  opacity: 0.55;
}

.refresh-button.spinning .launcher-icon {
  animation: spin 0.9s linear infinite;
  transform-origin: center;
}

.inline-input-clear {
  flex: 0 0 auto;
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}

.inline-input-clear:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.launcher-alert {
  flex: 0 0 auto;
  padding: 6px var(--kt-space-4);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-bottom: 0;
  font-size: var(--kt-fs-xs);
}

.launcher-alert.err {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}

.launcher-search.has-quick-input {
  gap: 8px;
}

.quick-input-chip {
  min-width: 0;
  max-width: 48%;
  flex: 0 1 auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 4px 3px 8px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 0;
  box-shadow: inset 0 1px 4px color-mix(in srgb, #ffffff 28%, transparent);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.quick-input-chip-icon {
  flex: 0 0 auto;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}

.quick-input-chip-label {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-input-clear {
  flex: 0 0 auto;
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-family: var(--kt-font-icon);
}

.quick-input-clear:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.launcher-content {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--kt-space-3) var(--kt-space-4);
}

.launcher-section + .launcher-section {
  margin-top: var(--kt-space-3);
}

.launcher-results-section {
  margin-top: var(--kt-space-3);
  margin-bottom: var(--kt-space-3);
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 24px;
  padding: 0 var(--kt-space-1);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.section-head span:first-child {
  color: var(--kt-text-dim);
  font-weight: 600;
}

.card-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 3px;
}

.tool-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--kt-space-2);
}

.pinned-section {
  position: relative;
  padding-top: var(--kt-space-2);
}

.pinned-section::before {
  content: "";
  position: absolute;
  top: 0;
  right: 4px;
  left: 4px;
  height: 1px;
  pointer-events: none;
  background: linear-gradient(
    90deg,
    transparent 0%,
    color-mix(in srgb, var(--kt-border) 36%, transparent) 18%,
    color-mix(in srgb, var(--kt-border) 36%, transparent) 82%,
    transparent 100%
  );
}

.pinned-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 4px;
}

.pinned-empty {
  min-height: 38px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  color: var(--kt-text-muted);
  background: color-mix(in srgb, var(--kt-surface-2) 55%, transparent);
  border: 0;
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.result-grid {
  align-content: start;
}

.launcher-empty {
  min-height: 240px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-sm);
}

.launcher-empty strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
}

.empty-icon {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-xl);
}

.empty-actions {
  margin-top: var(--kt-space-2);
  display: flex;
  gap: var(--kt-space-2);
}

.empty-button {
  padding: 5px 10px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 0;
  box-shadow: 0 1px 4px color-mix(in srgb, var(--kt-text) 8%, transparent);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font: inherit;
}

.empty-button.primary {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
}

.launcher-panel .kbd-bar {
  position: relative;
  border-top: 0;
  background: linear-gradient(
    180deg,
    transparent,
    color-mix(in srgb, var(--kt-surface-2) 40%, transparent)
  );
}

.launcher-panel .kbd-bar::before {
  content: "";
  position: absolute;
  top: 0;
  right: var(--kt-space-4);
  left: var(--kt-space-4);
  height: 1px;
  pointer-events: none;
  background: linear-gradient(
    90deg,
    transparent 0%,
    color-mix(in srgb, var(--kt-border) 36%, transparent) 18%,
    color-mix(in srgb, var(--kt-border) 36%, transparent) 82%,
    transparent 100%
  );
}

.launcher-panel .kbd {
  border: 0;
  background: color-mix(in srgb, var(--kt-surface-2) 76%, transparent);
  box-shadow:
    0 1px 3px color-mix(in srgb, var(--kt-text) 7%, transparent),
    inset 0 1px 0 color-mix(in srgb, #ffffff 42%, transparent);
}

.key-hint {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  white-space: nowrap;
}

.footer-spacer {
  flex: 1;
}

.footer-running {
  color: var(--kt-running);
}

.skeleton-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 3px;
}

.skeleton-tile {
  min-height: 64px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
}

.skeleton-icon,
.skeleton-name {
  background: var(--kt-surface-2);
  animation: skeleton-pulse 1.3s ease-in-out infinite;
}

.skeleton-icon {
  width: 30px;
  height: 30px;
  border-radius: var(--kt-radius-sm);
}

.skeleton-name {
  width: 52%;
  height: 9px;
  border-radius: var(--kt-radius-xs);
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@keyframes skeleton-pulse {
  50% {
    opacity: 0.45;
  }
}

@media (max-width: 560px) {
  .card-grid,
  .tool-grid,
  .pinned-grid,
  .skeleton-grid {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }

  .quick-input-chip {
    max-width: 38%;
  }
}

@media (prefers-reduced-motion: reduce) {
  .refresh-button.spinning .launcher-icon,
  .skeleton-icon,
  .skeleton-name {
    animation: none;
  }
}
</style>
