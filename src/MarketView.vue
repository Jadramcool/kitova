<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import { listen } from "@tauri-apps/api/event";
import ToolIcon from "./components/ToolIcon.vue";
import { useHostEvents } from "./composables/useHostEvents";
import { api } from "./api";
import { useToast } from "./composables/useToast";
import type { MarketEntry, MarketSource, MarketSourceStatus, PluginMeta } from "./types";
import { EVENTS } from "./types/events";

const { message: toast, type: toastType, show: showToast } = useToast();

const sources = ref<MarketSource[]>([]);
const entries = shallowRef<MarketEntry[]>([]);
const sourceResults = ref<MarketSourceStatus[]>([]);
const sourceFilter = ref("all");
const plugins = shallowRef<PluginMeta[]>([]);
const loading = ref(false);
const installing = ref("");
const updatingAll = ref(false);
const batchTotal = ref(0);
const batchIndex = ref(0);
const error = ref("");
const loaded = ref(false);
const cat = ref("all");
const editingSources = ref(false);
let sourceSnapshot: MarketSource[] = [];
let sourceDraftSeq = 0;

const pluginById = computed(() => new Map(plugins.value.map((plugin) => [plugin.id, plugin])));
const sourceEntryCounts = computed(() => {
  const counts = new Map<string, number>();
  for (const entry of entries.value) {
    counts.set(entry.sourceId, (counts.get(entry.sourceId) ?? 0) + 1);
  }
  return counts;
});

function installedState(e: MarketEntry): "installed" | "update" | "none" {
  const p = pluginById.value.get(e.id);
  if (!p) return "none";
  return p.version === e.version ? "installed" : "update";
}

const counts = computed(() => {
  let installed = 0;
  let update = 0;
  for (const e of entries.value) {
    const s = installedState(e);
    if (s === "installed") installed++;
    else if (s === "update") update++;
  }
  return {
    all: entries.value.length,
    none: entries.value.length - installed - update,
    installed,
    update,
  };
});

const CATS = computed(() => [
  { key: "all", label: "全部条目", icon: "\ue7bf", count: counts.value.all },
  { key: "none", label: "未安装", icon: "\ue896", count: counts.value.none },
  { key: "installed", label: "已安装", icon: "\ue73e", count: counts.value.installed },
  { key: "update", label: "可更新", icon: "\ue72c", count: counts.value.update },
]);

const enabledSources = computed(() =>
  sources.value.filter((source) => source.enabled && source.location.trim()),
);
const sourceSummary = computed(() => {
  if (!sources.value.length) return "内置默认源";
  if (!enabledSources.value.length) return "没有启用的源";
  return enabledSources.value.map((source) => source.name || source.location).join(" · ");
});
const disabledSourceCount = computed(
  () => sources.value.filter((source) => !source.enabled).length,
);
const sourceOptions = computed(() => [
  { id: "all", name: "全部来源", count: entries.value.length, ok: true },
  ...sourceResults.value.map((source) => ({
    id: source.id,
    name: source.name,
    count: sourceEntryCounts.value.get(source.id) ?? 0,
    ok: source.ok,
  })),
]);
const sourceIssues = computed(() => sourceResults.value.filter((source) => !source.ok));
const duplicateCount = computed(() =>
  sourceResults.value.reduce((sum, source) => sum + source.duplicateCount, 0),
);
const filtered = computed(() =>
  entries.value.filter((entry) => {
    if (cat.value !== "all" && installedState(entry) !== cat.value) return false;
    if (sourceFilter.value !== "all" && entry.sourceId !== sourceFilter.value) return false;
    return true;
  }),
);

const updatable = computed(() => entries.value.filter((e) => installedState(e) === "update"));

const updateAllLabel = computed(() => {
  if (updatingAll.value) {
    return `更新中 ${Math.min(batchIndex.value + 1, batchTotal.value)}/${batchTotal.value}…`;
  }
  if (!loaded.value || loading.value) return "一键更新";
  return counts.value.update ? `一键更新 (${counts.value.update})` : "已是最新";
});

let installedRequest = 0;
let marketRequest = 0;
let disposed = false;

async function refreshInstalled() {
  const request = ++installedRequest;
  try {
    const installed = await api.listPlugins();
    if (disposed || request !== installedRequest) return;
    plugins.value = installed;
  } catch {
    /* 忽略：授权状态由插件面板负责 */
  }
}

async function loadMarket(showSuccessToast = true, persistSources = true) {
  const request = ++marketRequest;
  loading.value = true;
  error.value = "";
  try {
    if (persistSources) {
      const saved = await api.setConfig({ marketSources: sources.value });
      if (disposed || request !== marketRequest) return;
      sources.value = cloneSources(saved.marketSources);
    }
    const requestSources = cloneSources(sources.value);
    const result = await api.marketFetch(requestSources);
    if (disposed || request !== marketRequest) return;
    entries.value = result.entries;
    sourceResults.value = result.sources;
    loaded.value = true;
    if (
      sourceFilter.value !== "all" &&
      !sourceResults.value.some((s) => s.id === sourceFilter.value)
    ) {
      sourceFilter.value = "all";
    }
    await refreshInstalled();
    if (disposed || request !== marketRequest) return;
    if (!result.sources.some((source) => source.ok)) {
      error.value = "所有市场源都加载失败，请检查源地址或网络连接。";
    }
    if (showSuccessToast) {
      const sourceCount = result.sources.filter((source) => source.ok).length;
      showToast(`市场已加载：${result.entries.length} 个插件，${sourceCount} 个源可用`);
    }
  } catch (e) {
    if (disposed || request !== marketRequest) return;
    error.value = String(e);
    entries.value = [];
    sourceResults.value = [];
  } finally {
    if (!disposed && request === marketRequest) loading.value = false;
  }
}

async function install(e: MarketEntry) {
  installing.value = e.id;
  error.value = "";
  try {
    const msg = await api.marketInstall(e);
    await refreshInstalled();
    showToast(msg || `已安装「${e.name}」，请到「插件」页完成授权`);
  } catch (err) {
    error.value = String(err);
    showToast(String(err), "err");
  } finally {
    installing.value = "";
  }
}

/** 按清单顺序串行更新，避免多个安装事务同时改写插件目录。 */
async function updateAll() {
  const targets = updatable.value;
  if (updatingAll.value || loading.value || !targets.length) return;

  updatingAll.value = true;
  batchTotal.value = targets.length;
  batchIndex.value = 0;
  error.value = "";
  const failures: string[] = [];
  let succeeded = 0;

  try {
    for (const [index, entry] of targets.entries()) {
      batchIndex.value = index;
      installing.value = entry.id;
      try {
        await api.marketInstall(entry);
        succeeded++;
      } catch (err) {
        failures.push(`${entry.name}：${String(err)}`);
      }
    }
    await refreshInstalled();
  } finally {
    installing.value = "";
    updatingAll.value = false;
  }

  if (failures.length) {
    error.value = `已更新 ${succeeded}/${targets.length} 个插件。失败：${failures.join("；")}`;
    showToast(`有 ${failures.length} 个插件更新失败`, "err");
  } else {
    showToast(`已更新 ${succeeded} 个插件`);
  }
}

function actionLabel(e: MarketEntry) {
  if (installing.value === e.id) return "安装中…";
  const s = installedState(e);
  if (s === "update") return "更新";
  if (s === "installed") return "重装";
  return "安装";
}

function cloneSources(items: readonly MarketSource[]): MarketSource[] {
  return items.map((source) => ({ ...source }));
}

function beginEditSources() {
  sourceSnapshot = cloneSources(sources.value);
  editingSources.value = true;
}

function cancelEditSources() {
  sources.value = sourceSnapshot;
  editingSources.value = false;
}

function addSource() {
  if (sources.value.length >= 16) {
    showToast("最多配置 16 个市场源", "err");
    return;
  }
  sourceDraftSeq += 1;
  sources.value.push({
    id: `draft-${sourceDraftSeq}`,
    name: "",
    location: "",
    enabled: true,
  });
}

function removeSource(index: number) {
  sources.value.splice(index, 1);
}

function moveSource(index: number, offset: number) {
  const target = index + offset;
  if (target < 0 || target >= sources.value.length) return;
  const [item] = sources.value.splice(index, 1);
  sources.value.splice(target, 0, item);
}

function resetSources() {
  sources.value = [];
}

/** 编辑态「加载」：拉取并聚合全部源，再收起编辑区。 */
async function submitSources() {
  await loadMarket();
  if (!error.value) editingSources.value = false;
}

/** 宿主事件监听：切页会销毁组件，必须随组件注销（见 composables/useHostEvents） */
const track = useHostEvents();

onMounted(async () => {
  try {
    const cfg = await api.getConfig();
    sources.value = cloneSources(cfg.marketSources ?? []);
  } catch {
    /* 无配置 */
  }
  track(await listen(EVENTS.PLUGINS_CHANGED, refreshInstalled));
  // 进入市场页时自动拉取一次最新清单；首次加载不弹成功提示，避免切页噪音。
  // 配置已在上面读过，挂载刷新不应再写一次盘；安装状态也由本次加载统一刷新一次。
  await loadMarket(false, false);
});

onBeforeUnmount(() => {
  disposed = true;
  marketRequest += 1;
  installedRequest += 1;
});
</script>

<template>
  <div class="view">
    <header class="view-head market-head">
      <div class="market-head-main">
        <div class="view-heading">
          <h1 class="view-title">插件市场</h1>
          <p class="view-sub">
            多源聚合安装 · 同 ID 插件优先采用上方市场源 · {{ entries.length }} 个条目可用
          </p>
        </div>
        <div class="view-actions">
          <button
            class="btn warn update-all"
            :disabled="loading || updatingAll || editingSources || counts.update === 0"
            @click="updateAll"
          >
            <span class="btn-ico">&#xe896;</span>
            {{ updateAllLabel }}
          </button>
          <button
            class="btn ghost"
            :disabled="loading || updatingAll || editingSources"
            @click="loadMarket()"
          >
            <span class="btn-ico">&#xe72c;</span>
            {{ loading ? "加载中…" : "刷新市场" }}
          </button>
        </div>
      </div>

      <div class="source">
        <span class="source-label">市场源</span>
        <div class="source-chips" :title="sourceSummary">
          <span v-for="sourceItem in enabledSources" :key="sourceItem.id" class="source-chip">
            {{ sourceItem.name || sourceItem.location }}
          </span>
          <span v-if="!sources.length" class="source-chip muted">内置默认源</span>
          <span v-if="disabledSourceCount" class="source-chip muted">
            +{{ disabledSourceCount }} 个已停用
          </span>
        </div>
        <button class="btn sm ghost" :disabled="updatingAll || loading" @click="beginEditSources">
          管理源
        </button>
      </div>

      <div v-if="editingSources" class="source-editor" role="group" aria-label="市场源管理">
        <div class="source-editor-head">
          <div>
            <strong>市场源与优先级</strong>
            <span>越靠前优先级越高；同 ID 插件只展示最先出现的那条。</span>
          </div>
          <button class="btn sm ghost" :disabled="sources.length >= 16" @click="addSource">
            + 添加源
          </button>
        </div>

        <div v-if="sources.length" class="source-rows">
          <div v-for="(sourceItem, index) in sources" :key="sourceItem.id" class="source-row">
            <label class="source-enabled">
              <input v-model="sourceItem.enabled" type="checkbox" />
              启用
            </label>
            <input
              v-model="sourceItem.name"
              class="input source-name-input"
              placeholder="显示名称，可留空自动生成"
              spellcheck="false"
            />
            <input
              v-model="sourceItem.location"
              class="input source-location-input"
              placeholder="本地 index.json 路径或 https URL"
              spellcheck="false"
            />
            <div class="source-row-actions">
              <button
                class="icon-button"
                type="button"
                title="上移，提高优先级"
                aria-label="上移"
                :disabled="index === 0"
                @click="moveSource(index, -1)"
              >
                ↑
              </button>
              <button
                class="icon-button"
                type="button"
                title="下移，降低优先级"
                aria-label="下移"
                :disabled="index === sources.length - 1"
                @click="moveSource(index, 1)"
              >
                ↓
              </button>
              <button
                class="icon-button danger"
                type="button"
                title="删除市场源"
                aria-label="删除市场源"
                @click="removeSource(index)"
              >
                ×
              </button>
            </div>
          </div>
        </div>
        <div v-else class="source-empty">当前没有自定义源，将使用 Kitova 内置默认市场。</div>

        <div class="source-editor-actions">
          <button class="btn sm ghost" type="button" @click="resetSources">恢复默认源</button>
          <span class="source-editor-hint"> 加载时会自动清洗空地址、重复地址和无效 ID。 </span>
          <button class="btn sm ghost" type="button" @click="cancelEditSources">取消</button>
          <button class="btn sm" type="button" :disabled="loading" @click="submitSources">
            加载全部源
          </button>
        </div>
      </div>
    </header>

    <div class="split">
      <aside class="side">
        <div class="side-group">安装状态</div>
        <button
          v-for="c in CATS"
          :key="c.key"
          class="side-item"
          :class="{ active: cat === c.key }"
          @click="cat = c.key"
        >
          <span class="side-ico">{{ c.icon }}</span>
          <span class="side-label">{{ c.label }}</span>
          <span class="side-count">{{ c.count }}</span>
        </button>

        <template v-if="sourceResults.length">
          <div class="side-group source-group">来源优先级</div>
          <button
            v-for="sourceItem in sourceOptions"
            :key="sourceItem.id"
            class="side-item"
            :class="{ active: sourceFilter === sourceItem.id, failed: !sourceItem.ok }"
            @click="sourceFilter = sourceItem.id"
          >
            <span class="source-state-dot" :class="{ failed: !sourceItem.ok }" aria-hidden="true" />
            <span class="side-label" :title="sourceItem.name">{{ sourceItem.name }}</span>
            <span class="side-count">{{ sourceItem.count }}</span>
          </button>
        </template>
      </aside>

      <section class="pane">
        <div class="pane-body">
          <div class="pane-inner">
            <div v-if="error" class="banner err">
              <span class="dot err" />
              <span class="banner-text">{{ error }}</span>
            </div>

            <div v-if="sourceIssues.length" class="banner warn source-errors">
              <span class="dot warn" />
              <div class="banner-text">
                <strong>{{ sourceIssues.length }} 个市场源加载失败</strong>
                <span
                  v-for="sourceItem in sourceIssues"
                  :key="sourceItem.id"
                  class="source-error-line"
                >
                  {{ sourceItem.name }}：{{ sourceItem.error }}
                </span>
              </div>
            </div>

            <div v-if="duplicateCount" class="banner info">
              <span class="dot info" />
              <span class="banner-text"> {{ duplicateCount }} 个同 ID 条目按优先级去重隐藏。 </span>
            </div>

            <div v-if="loading" class="skeleton">
              <div v-for="i in 6" :key="i" class="skeleton-row" />
            </div>

            <!-- 首次进入：还没加载过清单 -->
            <div v-else-if="!loaded" class="empty">
              <div class="empty-ico">&#xe7bf;</div>
              <div class="empty-title">还没有加载市场清单</div>
              <div>
                点右上角「刷新市场」从 {{ sources.length ? "已配置市场源" : "内置默认源" }} 拉取。
              </div>
            </div>

            <div v-else-if="entries.length === 0 && !error" class="empty">
              <div class="empty-ico">&#xe715;</div>
              <div class="empty-title">市场清单为空</div>
              <div>已启用的市场源里没有可安装条目，检查源地址或刷新重试。</div>
            </div>

            <div v-else-if="filtered.length === 0" class="empty">
              <div class="empty-ico">&#xe721;</div>
              <div class="empty-title">当前筛选没有条目</div>
              <div>切换安装状态或来源筛选，查看其它市场条目。</div>
            </div>

            <div v-else class="list">
              <div
                v-for="e in filtered"
                :key="e.id"
                class="row"
                :class="{ busy: installing === e.id }"
              >
                <span class="row-ico">
                  <ToolIcon :plugin-id="e.id" :name="e.name" />
                </span>

                <div class="row-main">
                  <div class="row-name">
                    <span>{{ e.name }}</span>
                    <span class="tag">v{{ e.version }}</span>
                    <span v-if="e.author" class="row-meta">by {{ e.author }}</span>
                    <span v-if="e.sourceName" class="source-tag" :title="e.sourceLocation">{{
                      e.sourceName
                    }}</span>
                  </div>
                  <div class="row-desc market-desc">{{ e.description || "（无描述）" }}</div>
                </div>

                <div class="row-actions">
                  <span
                    v-if="installedState(e) === 'installed'"
                    class="state ok"
                    title="版本与已安装的一致"
                  >
                    <span class="row-ico">&#xe73e;</span>
                    <span>已安装</span>
                  </span>
                  <span v-else-if="installedState(e) === 'update'" class="state warn">可更新</span>
                  <button
                    class="btn sm"
                    :class="{ warn: installedState(e) === 'update' }"
                    :disabled="loading || updatingAll || editingSources || installing === e.id"
                    @click="install(e)"
                  >
                    {{ actionLabel(e) }}
                  </button>
                </div>
              </div>
            </div>

            <p v-if="loaded && counts.installed" class="hint foot-hint">
              已安装的插件处于未授权状态，请到「插件」页完成授权后才能使用。
            </p>
          </div>
        </div>
      </section>
    </div>

    <transition name="fade">
      <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
/* ---------- 多源市场（页头内渐进披露） ---------- */
.market-head {
  flex-direction: column;
  align-items: stretch;
  gap: var(--kt-space-3);
}

.market-head-main {
  width: 100%;
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-4);
}

.market-head-main .view-heading {
  flex: 1;
  min-width: 0;
}

.source {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-height: 28px;
}

.source-label {
  flex-shrink: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.source-chips {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.source-chip {
  max-width: 240px;
  overflow: hidden;
  padding: 2px 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.source-chip.muted {
  color: var(--kt-text-muted);
  border-style: dashed;
}

.source-editor {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
  padding: var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.source-editor-head,
.source-editor-actions {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.source-editor-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
}

.source-editor-head strong {
  font-size: var(--kt-fs-sm);
}

.source-editor-head span,
.source-empty,
.source-editor-hint {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.source-rows {
  display: flex;
  flex-direction: column;
  gap: 5px;
  max-height: 180px;
  overflow-y: auto;
  padding-right: 2px;
}

.source-row {
  display: grid;
  grid-template-columns: 56px minmax(120px, 0.75fr) minmax(220px, 1.7fr) auto;
  align-items: center;
  gap: 6px;
}

.source-enabled {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.source-enabled input {
  accent-color: var(--kt-accent);
}

.source-name-input,
.source-location-input {
  width: 100%;
  min-width: 0;
  height: 30px;
  background: var(--kt-surface);
}

.source-location-input {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.source-row-actions {
  display: inline-flex;
  align-items: center;
  gap: 3px;
}

.icon-button {
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  padding: 0;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.icon-button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.icon-button:disabled {
  opacity: 0.35;
  cursor: default;
}

.icon-button.danger {
  color: var(--kt-danger);
}

.source-empty {
  padding: 12px;
  text-align: center;
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.source-editor-actions {
  justify-content: flex-end;
  border-top: 1px solid var(--kt-border);
  padding-top: var(--kt-space-2);
}

.source-editor-hint {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 980px) {
  .source-row {
    grid-template-columns: 56px minmax(100px, 0.8fr) minmax(180px, 1.5fr) auto;
  }

  .source-editor-hint {
    display: none;
  }
}

/* ---------- 错误条 ---------- */
/* ---------- 错误条 ---------- */
.banner {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin-bottom: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-3);
  font-size: var(--kt-fs-sm);
  border-radius: var(--kt-radius-md);
}
.banner.err {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.banner.warn {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
}
.banner.info {
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
}
.banner-text {
  min-width: 0;
  word-break: break-word;
}
.source-errors {
  align-items: flex-start;
}
.source-errors .banner-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.source-error-line {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
}
.dot.warn {
  background: var(--kt-warning);
}
.dot.info {
  background: var(--kt-text-muted);
}
.source-tag {
  max-width: 180px;
  overflow: hidden;
  padding: 1px 6px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid color-mix(in srgb, var(--kt-accent) 24%, var(--kt-border));
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.source-group {
  margin-top: var(--kt-space-4);
}
.side-item.failed {
  color: var(--kt-warning);
}
.source-state-dot {
  width: 7px;
  height: 7px;
  flex: 0 0 7px;
  margin: 0 8px 0 7px;
  background: var(--kt-success);
  border-radius: 50%;
}
.source-state-dot.failed {
  background: var(--kt-warning);
}

/* 市场描述可能较长，允许折到两行；右侧给状态与按钮留出安全距离 */
.market-desc {
  white-space: normal;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  padding-right: var(--kt-space-3);
}

.state {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.state .row-ico {
  font-size: var(--kt-fs-sm);
}

/* 按钮内的小图标：与文字基线对齐，颜色跟随按钮（不额外定色） */
.btn-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
  line-height: 1;
  margin-right: 4px;
}
.state.ok {
  color: var(--kt-success);
}
.state.warn {
  color: var(--kt-warning);
}

.btn.warn {
  background: var(--kt-warning);
}
.btn.warn:hover:not(:disabled) {
  background: var(--kt-warning);
  filter: brightness(1.1);
}

.row.busy {
  opacity: 0.6;
}

.foot-hint {
  margin-top: var(--kt-space-4);
}
</style>
