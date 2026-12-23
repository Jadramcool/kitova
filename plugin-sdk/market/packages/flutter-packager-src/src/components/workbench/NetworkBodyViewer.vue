<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import JsonTreeView from "./JsonTreeView.vue";
import {
  collectJsonContainerPaths,
  isJsonPathWithin,
  parseNetworkBody,
  type ParsedNetworkBody,
} from "../../lib/networkFormatting";
import { splitTextHighlights } from "../../lib/captureFormatting";
import { formatBytes } from "../../lib/presentation";

const props = defineProps<{
  title: string;
  body: string;
  contentType: string;
  contentLength?: number | null;
  binary: boolean;
  truncated: boolean;
  searchable?: boolean;
}>();

const emit = defineEmits<{
  copyText: [text: string, label: string];
}>();

type DisplayMode = "formatted" | "raw";

const mode = shallowRef<DisplayMode>("formatted");
const searchQuery = shallowRef("");
const expandedPaths = shallowRef<ReadonlySet<string>>(new Set(["$"]));
const parsed = computed<ParsedNetworkBody>(() =>
  parseNetworkBody(props.body, props.contentType),
);
const canFormat = computed(() => parsed.value.kind === "json" || parsed.value.kind === "form");
const formattedText = computed(() => {
  if (parsed.value.kind !== "json") return props.body;
  return JSON.stringify(parsed.value.value, null, 2);
});
const displayedText = computed(() =>
  parsed.value.kind === "json" ? formattedText.value : props.body,
);
const highlightResult = computed(() =>
  splitTextHighlights(displayedText.value, searchQuery.value),
);
const effectiveMode = computed<DisplayMode>(() =>
  searchQuery.value.trim() && parsed.value.kind === "json" ? "raw" : mode.value,
);
const allJsonPaths = computed(() =>
  parsed.value.kind === "json" ? collectJsonContainerPaths(parsed.value.value) : [],
);
const defaultExpandedPaths = computed(() => {
  if (parsed.value.kind !== "json") return new Set<string>();
  return new Set(
    collectJsonContainerPaths(parsed.value.value).filter(
      (path) => path.split("/").length <= 2,
    ),
  );
});
const emptyMessage = computed(() => {
  if (props.binary) return "二进制内容不直接展开";
  if (props.truncated) return "正文超过读取上限，当前内容已截断";
  return "（空）";
});
const sizeLabel = computed(() => formatBytes(props.contentLength));

watch(parsed, () => {
  mode.value = "formatted";
  expandedPaths.value = defaultExpandedPaths.value;
});

function togglePath(path: string): void {
  const next = new Set(expandedPaths.value);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  expandedPaths.value = next;
}

function expandAll(): void {
  expandedPaths.value = new Set(allJsonPaths.value);
}

function collapseAll(): void {
  expandedPaths.value = new Set(["$"]);
}

function expandSubtree(path: string): void {
  const next = new Set(expandedPaths.value);
  for (const candidate of allJsonPaths.value) {
    if (isJsonPathWithin(path, candidate)) next.add(candidate);
  }
  expandedPaths.value = next;
}

function collapseSubtree(path: string): void {
  const next = new Set(expandedPaths.value);
  for (const candidate of expandedPaths.value) {
    if (isJsonPathWithin(path, candidate)) next.delete(candidate);
  }
  expandedPaths.value = next;
}

function forwardCopy(text: string, label: string): void {
  emit("copyText", text, label);
}

function copyBody(): void {
  emit(
    "copyText",
    mode.value === "formatted" && parsed.value.kind === "json" ? formattedText.value : props.body,
    mode.value === "formatted" && parsed.value.kind === "json" ? "已复制格式化 JSON" : "已复制正文",
  );
}

</script>

<template>
  <section class="body-viewer">
    <header class="body-toolbar">
      <div class="body-identity">
        <strong>{{ title }}</strong>
        <span>{{ contentType || (binary ? "二进制" : "未知 Content-Type") }}</span>
        <span v-if="contentLength !== null && contentLength !== undefined">{{ sizeLabel }}</span>
      </div>

      <div class="body-actions">
        <label v-if="searchable && !binary && body" class="body-search">
          <input
            v-model="searchQuery"
            type="search"
            placeholder="查找正文…"
            aria-label="在正文中查找"
          />
          <span v-if="searchQuery.trim()" class="match-count">
            {{ highlightResult.count }}
          </span>
        </label>
        <div v-if="canFormat" class="mode-switch" role="group" :aria-label="`${title} 展示模式`">
          <button
            type="button"
            :aria-pressed="effectiveMode === 'formatted'"
            :class="{ active: effectiveMode === 'formatted' }"
            @click="searchQuery = ''; mode = 'formatted'"
          >
            {{ parsed.kind === "form" ? "参数" : "格式化" }}
          </button>
          <button
            type="button"
            :aria-pressed="effectiveMode === 'raw'"
            :class="{ active: effectiveMode === 'raw' }"
            @click="mode = 'raw'"
          >
            原始
          </button>
        </div>
        <button type="button" :disabled="!body || binary" @click="copyBody">复制</button>
      </div>
    </header>

    <div v-if="parsed.error" class="parse-warning">{{ parsed.error }}，已切换为原始文本。</div>
    <div v-if="truncated" class="truncate-warning">正文超过单次读取上限，当前内容已截断。</div>

    <div v-if="binary" class="body-state">
      <span aria-hidden="true">BIN</span>
      <strong>二进制内容</strong>
      <p>当前面板不尝试解码图片、压缩包或其他二进制响应。</p>
    </div>
    <div v-else-if="parsed.kind === 'empty'" class="body-state">
      <span aria-hidden="true">EMPTY</span>
      <strong>{{ emptyMessage }}</strong>
      <p>请求或响应没有返回可展示的正文。</p>
    </div>

    <template v-else-if="effectiveMode === 'formatted' && parsed.kind === 'json'">
      <div class="tree-actions">
        <span>JSON · 右键节点可复制子树</span>
        <button type="button" @click="expandAll">全部展开</button>
        <button type="button" @click="collapseAll">全部折叠</button>
      </div>
      <div class="json-tree-scroll">
        <JsonTreeView
          :value="parsed.value"
          :expanded-paths="expandedPaths"
          @toggle="togglePath"
          @expand-subtree="expandSubtree"
          @collapse-subtree="collapseSubtree"
          @copy-text="forwardCopy"
        />
      </div>
    </template>

    <div v-else-if="effectiveMode === 'formatted' && parsed.kind === 'form'" class="parameter-scroll">
      <dl class="parameter-list">
        <div v-for="([index, entry]) in (parsed.entries ?? []).entries()" :key="index">
          <dt>{{ entry.name }}</dt>
          <dd>{{ entry.value }}</dd>
        </div>
      </dl>
    </div>

    <pre v-else class="raw-body"><template v-if="searchQuery.trim()"><template v-for="(seg, idx) in highlightResult.segments" :key="idx"><mark v-if="seg.match" class="body-hit">{{ seg.text }}</mark><template v-else>{{ seg.text }}</template></template></template><template v-else>{{ displayedText || emptyMessage }}</template></pre>
  </section>
</template>

<style scoped>
.body-viewer {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.body-toolbar {
  min-height: 38px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 8px 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.body-identity {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
}

.body-identity strong {
  flex: 0 0 auto;
  font-size: var(--kt-fs-xs);
}

.body-identity span {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.body-actions {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 6px;
}

.body-actions > button,
.mode-switch button,
.tree-actions button {
  min-height: 26px;
  padding: 0 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.body-actions > button:hover:not(:disabled),
.mode-switch button:hover,
.tree-actions button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.body-actions > button:disabled {
  cursor: default;
  opacity: 0.45;
}

.mode-switch {
  display: flex;
}

.mode-switch button {
  border-radius: 0;
}

.mode-switch button:first-child {
  border-radius: var(--kt-radius-xs) 0 0 var(--kt-radius-xs);
}

.mode-switch button:last-child {
  margin-left: -1px;
  border-radius: 0 var(--kt-radius-xs) var(--kt-radius-xs) 0;
}

.mode-switch button.active {
  position: relative;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 38%, var(--kt-border));
}

.parse-warning,
.truncate-warning {
  flex: 0 0 auto;
  padding: 6px 10px;
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-warning) 7%, var(--kt-surface));
  border-bottom: 1px solid color-mix(in srgb, var(--kt-warning) 24%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

.truncate-warning {
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-color: var(--kt-border);
}

.tree-actions {
  min-height: 31px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 70%, transparent);
}

.tree-actions span {
  margin-right: auto;
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.json-tree-scroll,
.parameter-scroll {
  min-width: 0;
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 7px 10px 10px;
}

.parameter-list {
  min-width: 0;
  margin: 0;
}

.parameter-list > div {
  display: grid;
  grid-template-columns: minmax(120px, 0.36fr) minmax(0, 1fr);
  gap: 12px;
  padding: 7px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 65%, transparent);
}

.parameter-list dt,
.parameter-list dd {
  min-width: 0;
  margin: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.parameter-list dt {
  color: var(--kt-accent);
}

.parameter-list dd {
  color: var(--kt-text-dim);
}

.raw-body {
  min-width: 0;
  min-height: 0;
  flex: 1;
  overflow: auto;
  margin: 0;
  padding: 9px 10px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.body-state {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 20px;
  color: var(--kt-text-muted);
  text-align: center;
}

.body-state > span {
  min-width: 46px;
  padding: 4px 7px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 6px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.body-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.body-state p {
  max-width: 420px;
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.body-search {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 6px;
  height: 24px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
}

.body-search input {
  width: 112px;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: none;
  font-size: var(--kt-fs-xs);
}

.match-count {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.body-hit {
  padding: 0 1px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-warning) 36%, transparent);
  border-radius: 2px;
}
</style>
