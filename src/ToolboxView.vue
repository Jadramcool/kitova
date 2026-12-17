<script setup lang="ts">
import {
  computed,
  nextTick,
  onActivated,
  onBeforeUnmount,
  onDeactivated,
  onMounted,
  ref,
  shallowRef,
  watch,
} from "vue";
import { listen } from "@tauri-apps/api/event";
import { useHostEvents } from "./composables/useHostEvents";
import { useRecentTools } from "./composables/useRecentTools";
import { api } from "./api";
import ToolIcon from "./components/ToolIcon.vue";
import ToolCardActions from "./components/ToolCardActions.vue";
import { formatHotkey, formatHotkeyParts, resolveHotkeyInput } from "./lib/hotkey";
import { permLabel } from "./lib/plugins";
import { useToast } from "./composables/useToast";
import { useListReflow } from "./composables/useListReflow";
import type { PluginPageTarget } from "./types/navigation";
import {
  KIND_LABEL,
  countByKind,
  countHidden,
  countPending,
  filterEntries,
  groupByOrigin,
  visibleEntries,
} from "./lib/catalog";
import type { CatalogEntry, HiddenWindow } from "./types/toolbox";
import { EVENTS } from "./types/events";

const { message: toast, type: toastType, show: showToast } = useToast();
const { rememberTool } = useRecentTools();

/** 普通跳转，以及从功能卡片进入插件管理的定向跳转。 */
const emit = defineEmits<{
  navigate: [view: "plugins"];
  "manage-plugin": [target: PluginPageTarget];
}>();

const entries = shallowRef<CatalogEntry[]>([]);
const busy = ref("");
const keyword = ref("");
const cat = ref("all");
const loading = ref(true);
const reflowRoot = ref<HTMLElement | null>(null);
const COLLAPSED_GROUPS_STORAGE_KEY = "kitova.toolbox.collapsedGroups";

function readCollapsedGroups() {
  try {
    const value = JSON.parse(localStorage.getItem(COLLAPSED_GROUPS_STORAGE_KEY) ?? "[]");
    return Array.isArray(value)
      ? value.filter((item): item is string => typeof item === "string")
      : [];
  } catch {
    return [];
  }
}

const collapsedGroups = ref<string[]>(readCollapsedGroups());

/** 折叠状态按插件来源持久化；搜索只更新组内命中数与标题计数。 */
function isGroupCollapsed(origin: string) {
  return collapsedGroups.value.includes(origin);
}

function toggleGroup(origin: string) {
  collapsedGroups.value = isGroupCollapsed(origin)
    ? collapsedGroups.value.filter((item) => item !== origin)
    : [...collapsedGroups.value, origin];
  localStorage.setItem(COLLAPSED_GROUPS_STORAGE_KEY, JSON.stringify(collapsedGroups.value));
}

/**
 * 「隐藏过、但还能唤回来」的窗口。
 *
 * 必须显眼：`SW_HIDE` 会把窗口从任务栏和 Alt-Tab 一起收走，
 * 除非用户记得回来点这一下，否则只能去任务管理器结束那个进程。
 * 记录落盘在 hidden-windows.json（宿主持久化），不随本视图销毁而丢。
 */
const hiddenWindows = ref<HiddenWindow[]>([]);

/**
 * 功能快捷键：键是 `plugin:<插件>:<功能>`，值是宿主规范化后的小写组合键。
 *
 * 录入就在卡片上（见 `recording`）：快捷键是「这个功能」的属性，
 * 而用户在挑功能时才想得到它 —— 把它放去设置页，得先知道有这回事才会去找。
 */
const hotkeys = ref<Record<string, string>>({});

/** 正在录制快捷键的功能键（同一时刻只有一个） */
const recording = ref("");
/** 录制框的 DOM 引用：进入录制态要立刻拿到焦点，否则键盘事件落在卡片上 */
const recInput = ref<HTMLInputElement | null>(null);
/** 保存中的功能键：录制框按完后要等宿主回话，期间不许再按 */
const hkBusy = ref("");

watch(recording, async (key) => {
  if (!key) return;
  await nextTick();
  recInput.value?.focus();
});

/** v-for 里的 ref 会被收集成数组，这里用函数 ref 保证只拿到当前那一个录制框 */
function setRecInput(el: unknown) {
  recInput.value = (el as HTMLInputElement | null) ?? null;
}

function startRecord(key: string) {
  if (busy.value) return;
  recording.value = key;
}

function cancelRecord() {
  recording.value = "";
}

/**
 * 保存 / 清除一条功能快捷键。
 *
 * 宿主是唯一裁判：格式非法、与主窗 / 面板 / 插件热键撞车都会回一句人话，
 * 这里原样弹给用户，不自己预判 —— 组合键的合法集与占用者只有宿主知道。
 */
async function saveHotkey(entry: CatalogEntry, value: string | null) {
  hkBusy.value = entry.key;
  try {
    await api.setFeatureHotkey(entry.source, value);
    if (value) hotkeys.value = { ...hotkeys.value, [entry.key]: value.toLowerCase() };
    else {
      const next = { ...hotkeys.value };
      delete next[entry.key];
      hotkeys.value = next;
    }
    showToast(
      value
        ? `「${entry.name}」快捷键已设为 ${formatHotkey(value)}`
        : `已清除「${entry.name}」的快捷键`,
    );
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    hkBusy.value = "";
    recording.value = "";
  }
}

/**
 * 录制态的一次按键。
 *
 * Escape 是**取消**而不是清除：`resolveHotkeyInput` 把 Escape 与 Backspace 都判成
 * 「清除」（设置页的输入框里那是唯一合理语义），但卡片里录错了更想原样退出。
 */
function onRecordKey(e: KeyboardEvent, entry: CatalogEntry) {
  e.preventDefault();
  e.stopPropagation();
  if (e.code === "Escape" && !e.ctrlKey && !e.altKey && !e.metaKey) {
    cancelRecord();
    return;
  }
  if (hkBusy.value) return;
  const r = resolveHotkeyInput(e);
  if (r.kind === "ignore") return;
  if (r.kind === "clear") void saveHotkey(entry, null);
  else void saveHotkey(entry, r.value);
}

/** 把功能移出工具箱（可在「插件」页恢复）：与插件页同一个命令，两处状态同源 */
async function disable(entry: CatalogEntry) {
  busy.value = entry.key;
  try {
    await api.setFeatureEnabled(entry.source.pluginId, entry.source.featureId, false);
    showToast(`已把「${entry.name}」移出工具箱（可在「插件」页恢复）`);
    await refresh();
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
  }
}

/** 复制功能 key：排查快捷键 / 权限问题时，用户要的是能直接贴出去的标识 */
async function copyFeatureId(key: string) {
  try {
    await navigator.clipboard.writeText(key);
    showToast(`已复制：${key}`);
  } catch {
    showToast("复制失败，请手动选中文本", "err");
  }
}

/** 去「插件」页管理这个功能的来源；定位与展开由插件页完成。 */
function gotoPluginPage(target: PluginPageTarget) {
  emit("manage-plugin", target);
}

/** 目录里在工具箱中显示的部分（口径见 `lib/catalog.ts`） */
const visible = computed(() => visibleEntries(entries.value));

/** 被移出工具箱的功能数量（页脚据此给出「还有 N 个未启用」的线索） */
const hiddenCount = computed(() => countHidden(entries.value));

/** 来自未授权插件的功能数量（授权后会自动出现） */
const pendingCount = computed(() => countPending(entries.value));

/**
 * 搜索：支持空格分词，逐词 AND 匹配。
 * 「剪贴 历史」这类多词查询才符合直觉。
 */
const filtered = computed(() => filterEntries(visible.value, keyword.value, cat.value));

/** 分类计数始终基于全量数据，不随搜索变化（否则数字会「跳」） */
const counts = computed(() => countByKind(visible.value));

const CATS = computed(() => [
  { key: "all", label: "全部功能", icon: "\ue8fd", count: counts.value.all },
  { key: "action", label: "动作", icon: "\ue945", count: counts.value.action },
  { key: "widget", label: "组件", icon: "\ue8f1", count: counts.value.widget },
  { key: "module", label: "模块", icon: "\ue8a7", count: counts.value.module },
]);

/** 按来源分组：系统插件（宿主自带）排最前，其余按注册表顺序 */
const groups = computed(() => groupByOrigin(filtered.value));

const reflowKeys = computed(() =>
  groups.value.flatMap((group) => [
    `group:${group.origin}`,
    ...(isGroupCollapsed(group.origin) ? [] : group.items.map((entry) => entry.key)),
  ]),
);
useListReflow(reflowRoot, reflowKeys);

const searchEmpty = computed(() => !!keyword.value.trim() && filtered.value.length === 0);

let refreshRequest = 0;
let disposed = false;

async function refresh() {
  const request = ++refreshRequest;
  try {
    // 快捷键是辅助信息：读不到就不显示角标，不该连带把目录也判成失败
    const [catalog, config] = await Promise.all([
      api.toolboxCatalog(),
      api.getConfig().catch(() => null),
    ]);
    if (disposed || request !== refreshRequest) return;
    entries.value = catalog;
    hotkeys.value = config?.featureHotkeys ?? {};
  } catch (e) {
    if (disposed || request !== refreshRequest) return;
    showToast(String(e), "err");
  } finally {
    if (!disposed && request === refreshRequest) loading.value = false;
  }
}

/**
 * 刷新「已隐藏的窗口」。
 *
 * 失败不弹 toast：这是辅助信息，宿主没初始化成功时整块不出现即可，
 * 不该因为一个列表读不到就打断用户正在做的事。
 */
async function refreshHidden() {
  try {
    const windows = await api.hiddenWindows();
    if (!disposed) hiddenWindows.value = windows;
  } catch {
    if (!disposed) hiddenWindows.value = [];
  }
}

/** 按句柄唤回：逐条挑，比「只留最近一个」能救回更早隐藏的窗口 */
async function restoreHidden(win: HiddenWindow) {
  const key = `hidden:${win.hwnd}`;
  busy.value = key;
  try {
    const msg = await api.restoreHiddenWindow(win.hwnd);
    showToast(msg);
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
    await refreshHidden();
  }
}

/** 执行：action 直接跑，module 打开独立窗口，已实现的 widget（剪贴板历史）也打开窗口 */
async function run(entry: CatalogEntry) {
  busy.value = entry.key;
  try {
    const msg = await api.runFeature(entry.source);
    rememberTool(entry.key);
    showToast(msg || `已执行：${entry.name}`);
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
    // 隐藏 / 唤回都会改动这份列表，执行完立即对齐真实状态
    void refreshHidden();
  }
}

/** 卡片动作按钮的 title：动作是「立即执行」，窗口类说清打开的是什么 */
function runTitle(entry: CatalogEntry): string {
  if (entry.kind === "action") return "立即执行";
  return entry.kind === "module" ? "在独立窗口中打开" : `打开${entry.name}`;
}

/**
 * 这张卡此刻是否忙（执行中 / 保存快捷键中）。
 * 统一驱动主操作的加载态：状态只出现在用户刚按下的那个按钮上，
 * 不在卡片边缘挂边条、也不染整卡 —— 短暂状态染底会让一屏闪一下。
 */
function isRunning(entry: CatalogEntry): boolean {
  return busy.value === entry.key || hkBusy.value === entry.key;
}

function permissionText(entry: CatalogEntry): string {
  return entry.permissions.map(permLabel).join(" · ");
}

/**
 * 事件驱动的刷新，**同一批事件合并成一次**。
 *
 * 插件增删 / 授权变化 / 启停开关都会广播事件，而本页几个都听；
 * 不合并的话同一份目录要连算好几遍 —— 每遍都是磁盘读 + 全量插件克隆，
 * 而结果是一样的。排到下一个任务里执行，整批事件只跑一次。
 */
let active = true;
let dirty = false;
let pending: number | undefined;

function scheduleSync() {
  if (!active) {
    dirty = true;
    return;
  }
  if (pending !== undefined) return;
  pending = window.setTimeout(() => {
    pending = undefined;
    void refresh();
    void refreshHidden();
  }, 0);
}

/** 宿主事件监听：切页会缓存或销毁组件，必须随组件注销（见 composables/useHostEvents） */
const track = useHostEvents();

onMounted(async () => {
  await Promise.all([refresh(), refreshHidden()]);
  // 插件增删 / 授权变化也会改变工具箱内容：停在工具箱页时不要显示过期列表
  track(await listen(EVENTS.PLUGINS_CHANGED, () => scheduleSync()));
  // 在本页之外（插件页）改了开关时同步
  track(await listen(EVENTS.TOOLBOX_CHANGED, () => scheduleSync()));
});

onDeactivated(() => {
  active = false;
  window.clearTimeout(pending);
  pending = undefined;
});

onActivated(() => {
  active = true;
  if (dirty) {
    dirty = false;
    void refresh();
    void refreshHidden();
  }
});

onBeforeUnmount(() => {
  disposed = true;
  refreshRequest += 1;
  window.clearTimeout(pending);
});
</script>
<template>
  <div class="view">
    <header class="view-head">
      <div class="view-heading">
        <h1 class="view-title">工具库</h1>
        <p class="view-sub">管理工具入口、全局快捷键与来源分组。</p>
      </div>
      <div class="view-actions">
        <div class="search keyword">
          <input
            v-model="keyword"
            class="input"
            placeholder="搜索功能（空格分词）…"
            spellcheck="false"
          />
          <button v-if="keyword" class="clear" title="清空" @click="keyword = ''">&#xe711;</button>
        </div>
      </div>
    </header>

    <div class="split">
      <!-- 二级分类：动作 / 组件 / 模块 -->
      <aside class="side">
        <div class="side-group">功能类型</div>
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

        <div class="side-group">来源</div>
        <button class="side-item" :class="{ active: cat === 'system' }" @click="cat = 'system'">
          <span class="side-ico">&#xea80;</span>
          <span class="side-label">只看系统工具</span>
        </button>
      </aside>

      <section class="pane">
        <div class="pane-body">
          <div ref="reflowRoot" class="pane-inner">
            <!-- 隐藏窗口的唯一回来入口：`SW_HIDE` 之后它们不在任务栏、不在
                 Alt-Tab，也不在这个列表之外的地方出现。因此这一块不受搜索 /
                 分类过滤影响，只要还有记录就一直摆在最上面。 -->
            <section v-if="hiddenWindows.length" class="hidden-strip">
              <h2 class="section-title">
                已隐藏的窗口<span class="count">{{ hiddenWindows.length }}</span>
              </h2>
              <ul class="hidden-list">
                <li v-for="w in hiddenWindows" :key="w.hwnd" class="hidden-row">
                  <span class="hidden-name" :title="w.title || '（无标题窗口）'">
                    {{ w.title || "（无标题窗口）" }}
                  </span>
                  <button
                    class="btn sm subtle-primary"
                    :disabled="busy === `hidden:${w.hwnd}`"
                    title="把这个窗口重新显示出来"
                    @click="restoreHidden(w)"
                  >
                    {{ busy === `hidden:${w.hwnd}` ? "唤回中" : "唤回" }}
                  </button>
                </li>
              </ul>
            </section>

            <div v-if="loading" class="skeleton">
              <div v-for="i in 8" :key="i" class="skeleton-row" />
            </div>

            <template v-else-if="filtered.length">
              <section
                v-for="(g, groupIndex) in groups"
                :key="g.origin"
                class="tool-group"
                :data-reflow-key="`group:${g.origin}`"
              >
                <h2 class="section-title tool-group-title">
                  <button
                    class="tool-group-toggle"
                    type="button"
                    :aria-expanded="!isGroupCollapsed(g.origin)"
                    :aria-controls="`tool-group-${groupIndex}`"
                    :title="isGroupCollapsed(g.origin) ? `展开 ${g.origin}` : `折叠 ${g.origin}`"
                    @click="toggleGroup(g.origin)"
                  >
                    <svg
                      class="tool-group-chevron"
                      viewBox="0 0 16 16"
                      aria-hidden="true"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <path d="m4 6 4 4 4-4" />
                    </svg>
                    <span class="tool-group-name">{{ g.origin }}</span>
                    <span class="count">{{ g.items.length }}</span>
                    <span v-if="g.system" class="tag on" title="宿主自带的能力，免授权、随应用分发">
                      系统
                    </span>
                  </button>
                </h2>

                <div
                  :id="`tool-group-${groupIndex}`"
                  v-show="!isGroupCollapsed(g.origin)"
                  class="grid"
                >
                  <article
                    v-for="e in g.items"
                    :key="e.key"
                    :data-reflow-key="e.key"
                    class="tcard"
                    :class="{ run: isRunning(e) }"
                  >
                    <!-- 槽位一：图标块 · 名称 + 类型 · 来源 + 版本 · 侧操作 -->
                    <header class="tc-head">
                      <span class="tc-ico">
                        <ToolIcon
                          :plugin-id="e.source.pluginId"
                          :feature-id="e.source.featureId"
                          :name="e.name"
                          :glyph="e.icon"
                        />
                      </span>
                      <div class="tc-title">
                        <span class="tc-line">
                          <span class="tc-name" :title="e.name">{{ e.name }}</span>
                          <span class="tag" :class="{ on: e.kind === 'action' }">
                            {{ KIND_LABEL[e.kind] || e.kind }}
                          </span>
                        </span>
                        <span class="tc-meta">
                          <span class="tc-org" :title="`来自 ${e.origin}`">{{ e.origin }}</span>
                          <span v-if="e.pluginVersion" class="tc-ver">v{{ e.pluginVersion }}</span>
                          <span class="tc-meta-divider" aria-hidden="true" />
                          <span
                            class="tc-impl"
                            :title="e.host ? '由宿主直接执行' : '由插件页面实现'"
                          >
                            {{ e.host ? "内置" : "插件页面" }}
                          </span>
                        </span>
                      </div>
                      <!-- 低频动作收进 ⋯ 菜单：卡头宽度不随动作数量增长。
                           操作组默认隐去，hover / 键盘聚焦 / 菜单展开时显形。 -->
                      <ToolCardActions
                        :name="e.name"
                        :feature-key="e.key"
                        :plugin-id="e.source.pluginId"
                        :feature-id="e.source.featureId"
                        :disabled="!!busy"
                        @copy-id="copyFeatureId"
                        @navigate-plugins="gotoPluginPage"
                        @remove="disable(e)"
                      />
                    </header>

                    <!-- 槽位二：描述（三行；再长进 title） -->
                    <p v-if="e.description" class="tc-desc" :title="e.description">
                      {{ e.description }}
                    </p>

                    <!-- 槽位三：只保留权限。实现方已在头部元信息里压缩成
                         「内置 / 插件页面」，不再单独占一行重复表达。 -->
                    <ul v-if="e.permissions.length" class="tc-facts">
                      <li class="tc-fact perm" :title="permissionText(e)">
                        <span class="tc-fact-k">需要</span>
                        <span class="tc-fact-v">{{ permissionText(e) }}</span>
                      </li>
                    </ul>

                    <!-- 槽位四：通栏操作条 —— 快捷键 · 主操作。快捷键是本卡可编辑的
                         另一件事：点一下就地录制，按下组合键即保存，宿主是唯一裁判。 -->
                    <footer class="tc-foot">
                      <input
                        v-if="recording === e.key"
                        :ref="setRecInput"
                        class="tc-hk rec"
                        readonly
                        :aria-label="`${e.name} 的快捷键`"
                        placeholder="按下组合键…"
                        :disabled="hkBusy === e.key"
                        @keydown="onRecordKey($event, e)"
                        @blur="cancelRecord"
                      />
                      <div v-else-if="hotkeys[e.key]" class="tc-hk-group">
                        <button
                          class="tc-hk set"
                          :title="`${formatHotkey(hotkeys[e.key])} —— 点击重设`"
                          :aria-label="`修改 ${e.name} 的快捷键，当前为 ${formatHotkey(hotkeys[e.key])}`"
                          @click="startRecord(e.key)"
                        >
                          <span class="tc-hk-keys">
                            <kbd
                              v-for="(part, index) in formatHotkeyParts(hotkeys[e.key])"
                              :key="`${part}-${index}`"
                            >
                              {{ part }}
                            </kbd>
                          </span>
                        </button>
                        <button
                          class="tc-hk-clear"
                          :title="`清除 ${e.name} 的快捷键`"
                          :aria-label="`清除 ${e.name} 的快捷键`"
                          @click="saveHotkey(e, null)"
                        >
                          &#xe711;
                        </button>
                      </div>
                      <button
                        v-else
                        class="tc-hk add"
                        title="配一个全局快捷键（点击后按下组合键）"
                        @click="startRecord(e.key)"
                      >
                        ＋ 快捷键
                      </button>

                      <span class="spacer" />

                      <!-- 动作 / 模块 / 宿主已实现的组件：可以「直接用」。
                           执行中由主操作自己变成加载态（脉冲点 +「处理中…」），
                           不再另挂 tag，也不在卡片边缘加状态竖条。 -->
                      <button
                        v-if="e.runnable"
                        class="btn sm subtle-primary"
                        :class="{ 'is-busy': isRunning(e) }"
                        :disabled="isRunning(e)"
                        :title="runTitle(e)"
                        @click="run(e)"
                      >
                        {{ isRunning(e) ? "处理中…" : e.kind === "action" ? "执行" : "打开" }}
                      </button>
                    </footer>
                  </article>
                </div>
              </section>
            </template>

            <!-- 空状态：区分「搜索无果」和「分类为空」，并给出下一步动作 -->
            <div v-else class="empty guide">
              <div class="empty-ico">{{ searchEmpty ? "\ue721" : "\ue7c4" }}</div>
              <div class="empty-title">
                {{
                  searchEmpty
                    ? "没有匹配的功能"
                    : cat === "module"
                      ? "还没有可用的模块"
                      : "这个分类还没有内容"
                }}
              </div>
              <div>
                {{
                  searchEmpty
                    ? "换个关键词试试，或清空搜索"
                    : cat === "module"
                      ? "模块由插件提供；当前没有已启用的模块（安装插件并授权后会出现）"
                      : "安装插件并授权后，它提供的功能会出现在这里"
                }}
              </div>
              <div v-if="searchEmpty" class="empty-actions">
                <button class="btn sm ghost" @click="keyword = ''">清空搜索</button>
              </div>
            </div>

            <!-- 被移出工具箱的功能不在这里列出来，但要让用户知道它们存在 -->
            <p v-if="!loading && hiddenCount" class="hint foot-hint">
              还有 <b>{{ hiddenCount }}</b> 个功能未启用（已被移出工具箱）——
              <button class="btn sm ghost goto" @click="emit('navigate', 'plugins')">
                去「插件」页开启
              </button>
            </p>

            <!-- 未授权插件的功能一律不列：列出来也打不开 -->
            <p v-if="!loading && pendingCount" class="hint foot-hint">
              还有 <b>{{ pendingCount }}</b> 个功能来自<b>未授权</b>的插件（授权后会自动出现）——
              <button class="btn sm ghost goto" @click="emit('navigate', 'plugins')">
                去「插件」页授权
              </button>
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
.keyword {
  width: 260px;
}
/* 搜索框右侧清除按钮 */
.clear {
  position: absolute;
  right: 6px;
  top: 50%;
  transform: translateY(-50%);
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-xs);
  line-height: 1;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-full);
  cursor: pointer;
}
.clear:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.keyword .input {
  padding-right: 30px;
}

.tool-group + .tool-group {
  margin-top: var(--kt-space-8);
}
.tool-group-title {
  margin: 0 0 var(--kt-space-3);
}
.tool-group-toggle {
  width: 100%;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 0;
  color: inherit;
  background: transparent;
  border: 0;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.tool-group-toggle:hover {
  color: var(--kt-text);
}
.tool-group-toggle:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 3px;
  border-radius: var(--kt-radius-xs);
}
.tool-group-chevron {
  width: 14px;
  height: 14px;
  flex: 0 0 14px;
  color: var(--kt-text-muted);
  transition: transform var(--kt-dur-fast) linear;
}
.tool-group-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tool-group-toggle[aria-expanded="false"] .tool-group-chevron {
  transform: rotate(-90deg);
}

/* ---------- 功能卡片 ----------
   工具箱是「挑功能」的地方：卡片比列表行更适合并列比较（图标 / 名称 / 粒度 /
   描述 / 操作一屏看清），也不必为了省一行高度把描述截掉。
   注意：卡片内只有按钮可点，点空白处不会有动作。 */
.grid {
  display: grid;
  /* 常见窗口只排 2 列：卡片要装四行信息，宽度不够就只能被迫截断
     描述与事实胶囊；窗口再窄会自动降到 1 列。列宽下限与卡片尺寸都在
     tokens.css，改密度时两者一起收 */
  grid-template-columns: repeat(auto-fill, minmax(min(100%, var(--kt-tool-min-w)), 1fr));
  gap: var(--kt-space-3);
}
/* 卡片本体（.tcard / .tc-*）已抽到 base.css，本视图只负责「哪张卡是什么状态」的绑定。 */

/* ---------- 已隐藏的窗口 ----------
   刻意做得像「系统抽屉」而不是卡片：它不是功能，是刚被藏起来的窗口清单，
   视觉上要比下面的功能卡更轻，但必须在滚动区顶部第一屏可见。 */
.hidden-strip {
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  background: var(--kt-surface-2);
  padding: var(--kt-space-3);
  margin-bottom: var(--kt-space-4);
}
.hidden-strip .section-title {
  margin: 0 0 var(--kt-space-2);
}
.hidden-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-2);
}
.hidden-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}
/* 标题可能很长（浏览器标签、编辑器文件名）：单行省略，完整标题进 title */
.hidden-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-sm);
  color: var(--kt-text);
}

/* ---------- 卡片上的快捷键（可编辑键帽） ----------
   三种状态：.add 未配（虚线占位）· .set 已配（逐键键帽 + 独立清除键）
   · .rec 录制中（accent 高亮）。 */
.tc-hk-group {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
  max-width: 100%;
}
.tc-hk {
  display: inline-flex;
  align-items: center;
  gap: var(--kt-space-1);
  min-width: 0;
  max-width: 100%;
  height: 22px;
  padding: 0 var(--kt-space-2);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1;
  color: var(--kt-text-muted);
  background: transparent;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  overflow: hidden;
  white-space: nowrap;
  transition:
    border-color var(--kt-dur-fast) var(--kt-ease),
    color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}
.tc-hk:hover {
  color: var(--kt-text);
  border-color: var(--kt-border-strong);
  background: var(--kt-surface-2);
}
/* 未配：虚线 + 更轻，读作「这里可以加东西」而不是一个已存在的设置 */
.tc-hk.add {
  font-family: var(--kt-font);
  border-style: dashed;
}
.tc-hk.add:hover {
  color: var(--kt-accent);
  border-color: var(--kt-accent);
  background: var(--kt-accent-soft);
}
/* 已配置：外层只负责交互，不画第二层胶囊；每个键各自成一个键帽。 */
.tc-hk.set,
.tc-hk.set:hover {
  gap: 3px;
  padding: 0;
  border-color: transparent;
  background: transparent;
}
.tc-hk.set:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.tc-hk-keys {
  display: flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
  overflow: hidden;
}
.tc-hk-keys kbd {
  display: inline-grid;
  place-items: center;
  min-width: 18px;
  height: 20px;
  padding: 0 5px;
  font: inherit;
  line-height: 1;
  color: var(--kt-kbd-fg);
  background: var(--kt-kbd-bg);
  border: 1px solid var(--kt-kbd-border);
  border-radius: var(--kt-radius-xs);
}
.tc-hk.set:hover .tc-hk-keys kbd {
  color: var(--kt-text);
  border-color: var(--kt-border-strong);
}
/* 清除按钮：hover 才显形，避免和「点击重设」抢同一个光标位置 */
.tc-hk-clear {
  display: grid;
  place-items: center;
  flex: 0 0 22px;
  width: 22px;
  height: 22px;
  padding: 0;
  font-family: var(--kt-font-icon);
  font-size: 10px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-full);
  opacity: 0;
  cursor: pointer;
  transition:
    opacity var(--kt-dur-fast) var(--kt-ease),
    color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}
.tc-hk-group:hover .tc-hk-clear,
.tc-hk-clear:focus-visible {
  opacity: 1;
}
.tc-hk-clear:hover {
  color: var(--kt-danger);
  background: var(--kt-surface-hover);
}
.tc-hk-clear:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
/* 录制中：读作输入框 —— 等宽、accent 边框、光标由宿主键盘事件接管 */
.tc-hk.rec {
  flex: 1;
  min-width: 96px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
  outline: none;
  cursor: text;
}
.tc-hk.rec::placeholder {
  font-family: var(--kt-font);
  color: var(--kt-accent);
}

.foot-hint {
  margin-top: var(--kt-space-4);
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  flex-wrap: wrap;
}
/* 页脚里的「去插件页开启」做成轻量链接感，避免和主操作抢注意力 */
.goto {
  padding: 2px 8px;
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity var(--kt-dur) var(--kt-ease);
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .tool-group-chevron {
    transition: none;
  }
}
</style>
