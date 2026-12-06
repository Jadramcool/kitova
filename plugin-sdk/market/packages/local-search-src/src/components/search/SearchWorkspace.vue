<script setup lang="ts">
import { computed, nextTick, useTemplateRef } from "vue";
import { categoryDefinition } from "../../lib/search";
import type {
  EverythingHealth,
  FilePreview,
  SearchCategory,
  SearchItem,
} from "../../types";
import SearchCategoryRail from "./SearchCategoryRail.vue";
import SearchCommandBar from "./SearchCommandBar.vue";
import SearchPreviewPane from "./SearchPreviewPane.vue";
import SearchResultList from "./SearchResultList.vue";
import SearchStatusBar from "./SearchStatusBar.vue";

interface SearchCommandBarApi {
  focus(): void;
}

const props = defineProps<{
  category: SearchCategory;
  items: SearchItem[];
  selectedId: string | null;
  selectedItem: SearchItem | null;
  loading: boolean;
  total: number;
  elapsedMs: number;
  truncated: boolean;
  error: string;
  health: EverythingHealth | null;
  recentQueries: string[];
  previewEnabled: boolean;
  preview: FilePreview | null;
  previewLoading: boolean;
  previewError: string;
  sortLabel: string;
}>();

const query = defineModel<string>("query", { required: true });

const emit = defineEmits<{
  select: [item: SearchItem];
  open: [item: SearchItem];
  reveal: [item: SearchItem];
  copy: [item: SearchItem];
  retry: [];
  openSettings: [];
  categorySelect: [category: SearchCategory];
  togglePreview: [];
  cycleSort: [];
  recentQuery: [value: string];
}>();

const commandBarRef = useTemplateRef<SearchCommandBarApi>("commandBar");
const hasQuery = computed(() => Boolean(query.value.trim()));
const connectionReady = computed(() => props.health?.state === "ready");
const placeholder = computed(() => {
  const category = categoryDefinition(props.category);
  return category.id === "all" ? "全盘搜索" : `在${category.label}中搜索`;
});

function focusSearch() {
  void nextTick(() => commandBarRef.value?.focus());
}

function chooseRecent(value: string) {
  emit("recentQuery", value);
  focusSearch();
}

defineExpose({ focusSearch });
</script>

<template>
  <div class="finder-shell">
    <SearchCommandBar
      ref="commandBar"
      v-model:query="query"
      :placeholder="placeholder"
      @open-settings="emit('openSettings')"
    />

    <div class="finder-body" :class="{ 'with-preview': previewEnabled }">
      <SearchCategoryRail
        :active-category="category"
        @select="emit('categorySelect', $event)"
        @open-settings="emit('openSettings')"
      />

      <main class="result-column">
        <div v-if="!connectionReady" class="connection-strip">
          <span class="connection-dot" aria-hidden="true" />
          <span>{{ health?.message ?? "正在检查 Everything 连接…" }}</span>
          <button type="button" @click="emit('openSettings')">检查连接</button>
        </div>

        <div v-if="error && !items.length" class="center-state error-state" role="alert">
          <span class="state-mark">!</span>
          <strong>搜索没有完成</strong>
          <p>{{ error }}</p>
          <button type="button" @click="emit('retry')">重试</button>
        </div>

        <div v-else-if="!hasQuery" class="center-state start-state">
          <span class="start-glyph" aria-hidden="true">&#xe721;</span>
          <strong>输入文件名开始搜索</strong>
          <p>支持 Everything 通配符。Tab 切换分类，↑↓ 选择，Enter 打开，Ctrl+Enter 定位。</p>
          <div v-if="recentQueries.length" class="recent-list">
            <button
              v-for="recent in recentQueries"
              :key="recent"
              type="button"
              @click="chooseRecent(recent)"
            >
              {{ recent }}
            </button>
          </div>
        </div>

        <SearchResultList
          v-else
          :items="items"
          :selected-id="selectedId"
          :loading="loading"
          :query="query"
          @select="emit('select', $event)"
          @open="emit('open', $event)"
          @reveal="emit('reveal', $event)"
        />
      </main>

      <SearchPreviewPane
        v-if="previewEnabled"
        :item="selectedItem"
        :preview="preview"
        :loading="previewLoading"
        :error="previewError"
        @open="emit('open', $event)"
        @reveal="emit('reveal', $event)"
        @copy="emit('copy', $event)"
      />
    </div>

    <SearchStatusBar
      :sort-label="sortLabel"
      :preview-enabled="previewEnabled"
      :total="total"
      :shown="items.length"
      :elapsed-ms="elapsedMs"
      :loading="loading"
      :truncated="truncated"
      @cycle-sort="emit('cycleSort')"
      @toggle-preview="emit('togglePreview')"
    />
  </div>
</template>

<style scoped>
.finder-shell {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
}

.finder-body {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: 132px minmax(0, 1fr);
}

.finder-body.with-preview {
  grid-template-columns: 132px minmax(360px, 1fr) minmax(360px, 42%);
}

.result-column {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
}

.result-column > :deep(.result-list) {
  flex: 1;
}

.connection-strip {
  flex: 0 0 34px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0 12px;
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-bottom: 1px solid color-mix(in srgb, var(--kt-warning) 24%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

.connection-strip button {
  margin-left: auto;
  color: inherit;
  background: transparent;
  border: 0;
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}

.connection-dot {
  width: 7px;
  height: 7px;
  background: var(--kt-warning);
  border-radius: var(--kt-radius-full);
}

.center-state {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: var(--kt-space-8);
  text-align: center;
}

.center-state strong {
  margin-top: var(--kt-space-3);
  color: var(--kt-text);
  font-size: var(--kt-fs-lg);
}

.center-state p {
  max-width: 480px;
  margin: var(--kt-space-2) 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.65;
}

.center-state button {
  min-height: 30px;
  margin-top: var(--kt-space-4);
  padding: 0 14px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-md);
  font: inherit;
  font-size: var(--kt-fs-sm);
  cursor: pointer;
}

.center-state button:hover {
  background: var(--kt-surface-hover);
}

.start-glyph,
.state-mark {
  display: grid;
  place-items: center;
}

.start-glyph {
  width: 54px;
  height: 54px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: var(--kt-radius-lg);
  font-family: var(--kt-font-icon);
  font-size: 28px;
}

.state-mark {
  width: 40px;
  height: 40px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-radius: var(--kt-radius-md);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-lg);
  font-weight: 700;
}

.recent-list {
  max-width: 620px;
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 7px;
  margin-top: var(--kt-space-5);
}

.recent-list button {
  min-height: 26px;
  margin: 0;
  padding: 0 10px;
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
}

@media (max-width: 1080px) {
  .finder-body.with-preview {
    grid-template-columns: 122px minmax(320px, 1fr) minmax(320px, 40%);
  }
}
</style>