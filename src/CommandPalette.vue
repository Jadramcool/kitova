<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { api } from "./api";
import ToolIcon from "./components/ToolIcon.vue";
import { useRecentTools } from "./composables/useRecentTools";
import { useToast } from "./composables/useToast";
import {
  catalogNotice,
  filterCatalogEntries,
  isCatalogRunnable,
  stepCatalogIndex,
} from "./lib/featureLauncher";
import type { CatalogEntry } from "./types/toolbox";

const { message: toast, type: toastType, show: showToast } = useToast();
const { rememberTool } = useRecentTools();

/**
 * 主窗口内部命令入口（Ctrl+K）：
 * 只搜索工具箱里的 Kitova 工具，不读取系统应用索引。
 * 全局输入面板独立负责「应用 + 工具」启动。
 */
const open = ref(false);
const query = ref("");
const entries = ref<CatalogEntry[]>([]);
const selected = ref(0);
const running = ref("");
const inputEl = ref<HTMLInputElement | null>(null);

/* 打开时才拉目录：工具箱开关 / 授权状态可能刚变过，不能吃旧缓存 */
async function showPanel() {
  open.value = true;
  query.value = "";
  selected.value = 0;
  entries.value = await api.toolboxCatalog().catch(() => []);
  void nextTick(() => inputEl.value?.focus());
}

function hidePanel() {
  open.value = false;
  running.value = "";
}

const results = computed(() => filterCatalogEntries(entries.value, query.value));
const runnableOf = isCatalogRunnable;
const notice = catalogNotice;

watch(query, () => {
  selected.value = 0;
});

/* 键盘 / 鼠标切换选中项后，把可见行滚进视口 */
watch(selected, () => {
  void nextTick(() => {
    document.querySelector(".cp-item.active")?.scrollIntoView({ block: "nearest" });
  });
});

/* Ctrl+K 全局开关（组件只挂在主窗口，不会影响 quick / dashboard） */
function onGlobalKey(e: KeyboardEvent) {
  if (e.isComposing) return;
  if (open.value && e.key === "Escape") {
    e.preventDefault();
    hidePanel();
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    if (open.value) hidePanel();
    else void showPanel();
  }
}

function onPanelKey(e: KeyboardEvent) {
  if (e.isComposing) return;
  if (e.key === "Escape") {
    e.preventDefault();
    hidePanel();
  } else if (e.key === "ArrowDown") {
    e.preventDefault();
    selected.value = stepCatalogIndex(selected.value, 1, results.value.length);
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    selected.value = stepCatalogIndex(selected.value, -1, results.value.length);
  } else if (e.key === "Enter") {
    e.preventDefault();
    const it = results.value[selected.value];
    if (it) void run(it);
  }
}

async function run(e: CatalogEntry) {
  const why = notice(e);
  if (why) {
    showToast(why);
    return;
  }
  if (running.value) return;
  running.value = e.key;
  try {
    const msg = await api.runFeature(e.source);
    rememberTool(e.key);
    showToast(msg || `已执行：${e.name}`);
    hidePanel();
  } catch (err) {
    showToast(String(err), "err");
  } finally {
    running.value = "";
  }
}

onMounted(() => window.addEventListener("keydown", onGlobalKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onGlobalKey));
</script>

<template>
  <transition name="cp-fade">
    <div v-if="open" class="cp-mask" @mousedown.self="hidePanel">
      <div class="cp" @keydown="onPanelKey">
        <div class="cp-search">
          <span class="cp-logo">&#xe7b8;</span>
          <input
            ref="inputEl"
            v-model="query"
            placeholder="搜索 Kitova 工具，回车执行…"
            spellcheck="false"
          />
          <span class="kbd">Esc</span>
        </div>

        <div class="cp-list">
          <div
            v-for="(e, i) in results"
            :key="e.key"
            class="cp-item"
            :class="{ active: i === selected, off: !runnableOf(e) }"
            @mouseenter="selected = i"
            @click="run(e)"
          >
            <span class="cp-ico">
              <ToolIcon
                :plugin-id="e.source.pluginId"
                :feature-id="e.source.featureId"
                :name="e.name"
                :glyph="e.icon"
              />
            </span>
            <div class="cp-meta">
              <div class="cp-name">
                <span class="cp-name-text">{{ e.name }}</span>
                <span class="cp-origin">{{ e.origin }}</span>
              </div>
              <div class="cp-desc" :class="{ warn: !runnableOf(e) }">
                {{ notice(e) ?? e.description }}
              </div>
            </div>
            <span v-if="e.kind === 'widget'" class="cp-kind">卡片</span>
            <span v-else-if="e.kind === 'module'" class="cp-kind">窗口</span>
          </div>

          <div v-if="results.length === 0" class="empty guide">
            <div class="empty-ico">&#xe721;</div>
            <div class="empty-title">没有匹配「{{ query.trim() }}」的工具</div>
            <div>试试功能名、来源或描述关键字</div>
          </div>
        </div>

        <div class="kbd-bar">
          <span class="item"><span class="kbd">↑</span><span class="kbd">↓</span>选择</span>
          <span class="item"><span class="kbd">Enter</span>执行</span>
          <span class="item"><span class="kbd">Esc</span>关闭</span>
          <span class="cp-spacer" />
          <span class="cp-count">{{ results.length }} 项</span>
        </div>
      </div>
    </div>
  </transition>

  <transition name="cp-fade">
    <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
  </transition>
</template>

<style scoped>
.cp-mask {
  position: fixed;
  inset: 0;
  z-index: var(--kt-z-popup);
  display: flex;
  justify-content: center;
  /* 面板放上半区：命令面板的惯例 —— 视线不用下移，列表向下生长 */
  align-items: flex-start;
  padding-top: 14vh;
  background: rgba(15, 23, 42, 0.32);
  backdrop-filter: blur(2px);
}
.cp {
  width: 560px;
  max-width: calc(100vw - 48px);
  max-height: 60vh;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-board);
  overflow: hidden;
}
.cp-search {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4);
  border-bottom: 1px solid var(--kt-border);
}
.cp-logo {
  font-size: var(--kt-icon-md);
}
.cp-search input {
  flex: 1;
  min-width: 0;
  background: transparent;
  border: 0;
  outline: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-family: inherit;
}
.cp-search input::placeholder {
  color: var(--kt-text-muted);
}
.cp-list {
  flex: 1;
  min-height: 120px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
  padding: var(--kt-space-3);
}
.cp-item {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-3);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  color: var(--kt-text);
}
.cp-item.active {
  background: var(--kt-accent);
  color: var(--kt-accent-fg);
}
/* 不可执行项：整行降饱和，但保留在列表里（要知道它存在、为什么点不动） */
.cp-item.off {
  opacity: 0.62;
}
.cp-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
  line-height: 1;
  flex-shrink: 0;
  width: 24px;
  text-align: center;
}
.cp-ico:has(> .tool-pictogram[data-icon-key]) {
  font-size: 22px;
}
.cp-meta {
  flex: 1;
  min-width: 0;
}
.cp-name {
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
  min-width: 0;
  font-size: var(--kt-fs-md);
  font-weight: 600;
}
.cp-name-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cp-origin {
  flex-shrink: 0;
  font-size: var(--kt-fs-xs);
  font-weight: 400;
  color: var(--kt-text-muted);
}
.cp-item.active .cp-origin {
  color: var(--kt-accent-fg);
  opacity: 0.82;
}
.cp-desc {
  margin-top: 1px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cp-item.active .cp-desc {
  color: var(--kt-accent-fg);
  opacity: 0.82;
}
/* 守卫提示（待授权 / 已停用 / 去看板）是「需要处理」的信号，用警示色点亮 */
.cp-desc.warn {
  color: var(--kt-warning);
}
.cp-item.active .cp-desc.warn {
  color: var(--kt-accent-fg);
}
.cp-kind {
  flex-shrink: 0;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  padding: 0 6px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
}
.cp-item.active .cp-kind {
  color: var(--kt-accent-fg);
  border-color: rgba(255, 255, 255, 0.45);
}
.cp-spacer {
  flex: 1;
}
.cp-count {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}

/* ---------- 过渡 ---------- */
.cp-fade-enter-active,
.cp-fade-leave-active {
  transition: opacity var(--kt-dur-fast) var(--kt-ease);
}
.cp-fade-enter-from,
.cp-fade-leave-to {
  opacity: 0;
}
</style>
