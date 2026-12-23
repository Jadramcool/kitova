<script setup lang="ts">
import {
  onBeforeUnmount,
  onMounted,
  shallowRef,
  useTemplateRef,
} from "vue";
import EverythingSettings from "./components/EverythingSettings.vue";
import SearchWorkspace from "./components/search/SearchWorkspace.vue";
import { useLocalSearch } from "./composables/useLocalSearch";
import { isSensitiveExtension } from "./lib/format";
import { closePluginWindow } from "./lib/window";
import type { SearchCategory, SearchItem } from "./types";

interface SearchWorkspaceApi {
  focusSearch(): void;
}

const {
  query,
  category,
  matchPath,
  previewEnabled,
  items,
  total,
  elapsedMs,
  truncated,
  loading,
  error,
  selectedId,
  selectedItem,
  recentQueries,
  health,
  healthLoading,
  clientStarting,
  preview,
  previewLoading,
  previewError,
  hasQuery,
  sortLabelText,
  runSearch,
  refreshHealth,
  startClient,
  openClient,
  openItem,
  revealItem,
  copyItemPath,
  togglePreview,
  cycleSort,
  moveSelection,
  selectItem,
  cycleCategory,
  clearQuery,
  useRecentQuery,
} = useLocalSearch();

const settingsOpen = shallowRef(false);
const workspaceRef = useTemplateRef<SearchWorkspaceApi>("workspace");

function focusSearch() {
  settingsOpen.value = false;
  workspaceRef.value?.focusSearch();
}

function openSettings() {
  settingsOpen.value = true;
}

function closeWindow() {
  void closePluginWindow();
}

function confirmSensitive(item: SearchItem): boolean {
  return !(
    item.kind === "file" &&
    isSensitiveExtension(item.extension) &&
    !window.confirm(`“${item.name}”可能是可执行文件或脚本，仍然打开吗？`)
  );
}

function openItemSafely(item: SearchItem) {
  if (!confirmSensitive(item)) return;
  void openItem(item);
}

function applyOpenedQuery(nextQuery: string) {
  const normalized = nextQuery.trim();
  if (!normalized) return;
  settingsOpen.value = false;
  useRecentQuery(normalized);
  focusSearch();
}

function onOpenQueryEvent(event: Event) {
  const detail = (event as CustomEvent<{ query?: string }>).detail;
  if (typeof detail?.query === "string") {
    applyOpenedQuery(detail.query);
  }
}

function openSelected() {
  if (selectedItem.value) openItemSafely(selectedItem.value);
}

function revealSelected() {
  if (selectedItem.value) void revealItem(selectedItem.value);
}

function copySelected() {
  if (selectedItem.value) void copyItemPath(selectedItem.value);
}

function chooseRecent(value: string) {
  useRecentQuery(value);
  focusSearch();
}

function selectCategory(next: SearchCategory) {
  category.value = next;
}

function isSearchInput(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && Boolean(target.closest(".command-bar input"));
}

function onKeydown(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (command && event.key.toLocaleLowerCase() === "f") {
    event.preventDefault();
    focusSearch();
    return;
  }
  if (event.key === "/" && !(event.target instanceof HTMLInputElement)) {
    event.preventDefault();
    focusSearch();
    return;
  }
  if (command && event.key === ",") {
    event.preventDefault();
    openSettings();
    return;
  }
  if (settingsOpen.value) {
    if (event.key === "Escape") {
      event.preventDefault();
      settingsOpen.value = false;
    }
    return;
  }
  if (event.key === "Tab" && isSearchInput(event.target)) {
    event.preventDefault();
    cycleCategory(event.shiftKey ? -1 : 1);
    return;
  }
  if (event.key === "ArrowDown") {
    event.preventDefault();
    moveSelection(1);
    return;
  }
  if (event.key === "ArrowUp") {
    event.preventDefault();
    moveSelection(-1);
    return;
  }
  if (event.key === "Enter") {
    event.preventDefault();
    if (loading.value || !selectedItem.value) {
      void runSearch();
    } else if (event.ctrlKey) {
      revealSelected();
    } else {
      openSelected();
    }
    return;
  }
  if (command && event.key.toLocaleLowerCase() === "p") {
    event.preventDefault();
    togglePreview();
    return;
  }
  if (command && event.shiftKey && event.key.toLocaleLowerCase() === "c" && selectedItem.value) {
    event.preventDefault();
    copySelected();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    if (hasQuery.value) {
      clearQuery();
      focusSearch();
    } else {
      closeWindow();
    }
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("kitova:open-query", onOpenQueryEvent);
  window.KitovaAction?.onRun(() => focusSearch());
  window.KitovaFeature?.onOpen(() => focusSearch());
  const initialQuery = new URLSearchParams(window.location.search).get("kt_query");
  if (initialQuery) applyOpenedQuery(initialQuery);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("kitova:open-query", onOpenQueryEvent);
});
</script>

<template>
  <div class="local-search-app">
    <SearchWorkspace
      ref="workspace"
      v-model:query="query"
      :category="category"
      :items="items"
      :selected-id="selectedId"
      :selected-item="selectedItem"
      :loading="loading"
      :total="total"
      :elapsed-ms="elapsedMs"
      :truncated="truncated"
      :error="error"
      :health="health"
      :recent-queries="recentQueries"
      :preview-enabled="previewEnabled"
      :preview="preview"
      :preview-loading="previewLoading"
      :preview-error="previewError"
      :sort-label="sortLabelText"
      @select="selectItem"
      @open="openItemSafely"
      @reveal="revealItem"
      @copy="copyItemPath"
      @retry="runSearch"
      @open-settings="openSettings"
      @category-select="selectCategory"
      @toggle-preview="togglePreview"
      @cycle-sort="cycleSort"
      @recent-query="chooseRecent"
    />

    <div v-if="settingsOpen" class="settings-overlay" @click.self="settingsOpen = false">
      <section class="settings-sheet" aria-label="本地搜索设置">
        <EverythingSettings
          :health="health"
          :loading="healthLoading"
          :client-starting="clientStarting"
          :match-path="matchPath"
          @refresh="refreshHealth"
          @start="startClient"
          @open="openClient"
          @close="settingsOpen = false"
          @toggle-match-path="matchPath = !matchPath"
        />
      </section>
    </div>
  </div>
</template>

<style>
html,
body {
  background: transparent;
}

html[data-skin="acrylic"] .local-search-app {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="liquid-glass"] .local-search-app {
  background:
    var(--kt-lg-mesh, none),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="custom"] .local-search-app {
  background: color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}
</style>

<style scoped>
.local-search-app {
  position: relative;
  height: 100vh;
  min-height: 0;
  overflow: hidden;
  background: var(--kt-surface);
}

.settings-overlay {
  position: absolute;
  inset: 52px 0 34px;
  z-index: var(--kt-z-popup);
  display: flex;
  justify-content: flex-end;
  background: rgb(10 14 16 / 24%);
  backdrop-filter: blur(1px);
}

.settings-sheet {
  width: min(560px, 100%);
  height: 100%;
  padding: var(--kt-space-4);
  overflow-y: auto;
  background: var(--kt-bg);
  border-left: 1px solid var(--kt-border-strong);
  box-shadow: -12px 0 32px rgb(0 0 0 / 14%);
}
</style>