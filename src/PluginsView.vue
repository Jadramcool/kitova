<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import ConfirmDialog from "./components/ConfirmDialog.vue";
import ToolIcon from "./components/ToolIcon.vue";
import { useHostEvents } from "./composables/useHostEvents";
import { api } from "./api";
import { useToast } from "./composables/useToast";
import {
  MAX_ICON_BYTES,
  clearPluginIconOverride,
  pluginIconOverrides,
  setPluginIconOverride,
} from "./composables/usePluginIconOverrides";
import { useListReflow } from "./composables/useListReflow";
import { KIND_LABEL } from "./lib/catalog";
import { formatHotkey } from "./lib/hotkey";
import { formatBytes } from "./lib/systemInfo";
import {
  countPlugins,
  enabledFeatureCount,
  filterPlugins,
  isAuthorized,
  isDraft,
  isFeatureOn,
  isPluginActive,
  permLabel,
  sortPlugins,
} from "./lib/plugins";
import type { PluginMeta, PluginRuntimeStatus } from "./types";
import type { PluginPageFocus } from "./types/navigation";
import { EVENTS } from "./types/events";

const { message: toast, type: toastType, show: showToast } = useToast();
const props = defineProps<{ focusTarget?: PluginPageFocus | null }>();
const emit = defineEmits<{ "focus-handled": [] }>();

const plugins = shallowRef<PluginMeta[]>([]);
const runtimeById = shallowRef<Record<string, PluginRuntimeStatus>>({});
const iconInput = ref<HTMLInputElement | null>(null);
const iconTarget = ref<PluginMeta | null>(null);
const busy = ref("");
const keyword = ref("");
const cat = ref("all");
/** 展开权限详情的那一行（渐进披露：默认收起） */
const expanded = ref("");
/** 展开「功能」配置浮层的插件 ID */
const featurePanel = ref("");
const loading = ref(true);
const reflowRoot = ref<HTMLElement | null>(null);
const locatedPlugin = ref("");
const locatedFeature = ref("");
const confirmAction = ref<{ kind: "uninstall" | "disable"; plugin: PluginMeta } | null>(null);
const keepPluginData = ref(true);
let locateTimer: number | undefined;
let runtimeTimer: number | undefined;
let runtimeRequest = 0;

const confirmContent = computed(() => {
  const action = confirmAction.value;
  if (!action) return null;
  const { kind, plugin } = action;
  return kind === "uninstall"
    ? {
        title: `卸载「${plugin.name}」？`,
        message: "插件会被关闭，并从本机删除。是否保留数据由你决定。",
        confirmLabel: "卸载",
        tone: "danger" as const,
        details: `${plugin.id} · v${plugin.version}`,
      }
    : {
        title: `禁用「${plugin.name}」？`,
        message: "插件窗口会被关闭，功能和全局热键立即停用。授权与功能配置会保留。",
        confirmLabel: "禁用",
        tone: "warning" as const,
        details: `${plugin.id} · v${plugin.version}`,
      };
});

const runningSummary = computed(() => {
  const list = Object.values(runtimeById.value).filter((item) => item.running);
  return {
    count: list.length,
    memory: list.reduce((sum, item) => sum + item.memoryBytes, 0),
    cpu: list.reduce((sum, item) => sum + item.cpuPercent, 0),
  };
});

const confirmBusy = computed(
  () => !!confirmAction.value && busy.value === confirmAction.value.plugin.id,
);

/** 展开「功能」浮层的那个插件 */
const featurePanelPlugin = computed(() =>
  plugins.value.find((p) => p.id === featurePanel.value && !isDraft(p)),
);

const enabledCount = computed(() => enabledFeatureCount(featurePanelPlugin.value));

/** 开关一个功能：立即落盘，宿主同步更新注册表后返回该插件新的停用列表 */
async function toggleFeature(p: PluginMeta, featureId: string, next: boolean) {
  busy.value = p.id;
  const feat = p.features.find((f) => f.id === featureId);
  try {
    const disabled = await api.setFeatureEnabled(p.id, featureId, next);
    plugins.value = plugins.value.map((plugin) =>
      plugin.id === p.id ? { ...plugin, disabledFeatures: disabled } : plugin,
    );
    showToast(
      next
        ? `已放进工具箱：${feat?.name || featureId}`
        : `已移出工具箱：${feat?.name || featureId}`,
    );
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
  }
}

/** 左栏角标的计数（口径见 `lib/plugins.ts`） */
const counts = computed(() => countPlugins(plugins.value));

const filtered = computed(() => filterPlugins(plugins.value, keyword.value, cat.value));

/** 加载失败的排最前（最需要处理），其次待授权 */
const sorted = computed(() => sortPlugins(filtered.value));
const reflowKeys = computed(() => sorted.value.map((plugin) => plugin.id));
useListReflow(reflowRoot, reflowKeys);

const CATS = computed(() => [
  { key: "all", label: "全部插件", icon: "\ue7b8", count: counts.value.all },
  { key: "pending", label: "待授权", icon: "\ue72e", count: counts.value.pending },
  { key: "authorized", label: "已授权", icon: "\ue73e", count: counts.value.authorized },
  { key: "dev", label: "开发中", icon: "\ue90f", count: counts.value.dev },
  { key: "draft", label: "加载失败", icon: "\ue7ba", count: counts.value.draft },
]);

let refreshRequest = 0;
let disposed = false;

async function refresh() {
  const request = ++refreshRequest;
  try {
    const result = await api.listPlugins();
    if (disposed || request !== refreshRequest) return;
    plugins.value = result;
  } catch (e) {
    if (disposed || request !== refreshRequest) return;
    showToast(String(e), "err");
  } finally {
    if (!disposed && request === refreshRequest) loading.value = false;
  }
}

function clearLocatedState() {
  if (locateTimer !== undefined) window.clearTimeout(locateTimer);
  locateTimer = window.setTimeout(() => {
    locateTimer = undefined;
    locatedPlugin.value = "";
    locatedFeature.value = "";
  }, 2200);
}

/**
 * 从工具箱卡片进入时，定位到来源插件；如果目标带 featureId，
 * 直接展开功能清单并把焦点放到对应功能行。
 */
async function applyFocusTarget() {
  const target = props.focusTarget;
  if (!target || loading.value) return;

  keyword.value = "";
  cat.value = "all";
  const plugin = plugins.value.find((p) => p.id === target.pluginId);
  if (!plugin || isDraft(plugin)) {
    showToast(`未找到插件「${target.pluginId}」`, "err");
    emit("focus-handled");
    return;
  }

  const hasFeature = !!target.featureId && plugin.features.some((f) => f.id === target.featureId);
  featurePanel.value = hasFeature ? plugin.id : "";
  locatedPlugin.value = plugin.id;
  locatedFeature.value = hasFeature ? target.featureId! : "";
  clearLocatedState();

  await nextTick();
  const selector = hasFeature
    ? `.feat-row[data-feature-id="${CSS.escape(target.featureId!)}"]`
    : `.plugin-row[data-plugin-id="${CSS.escape(plugin.id)}"]`;
  const element = document.querySelector<HTMLElement>(selector);
  element?.scrollIntoView({ block: "center" });
  element?.focus({ preventScroll: true });
  emit("focus-handled");
}

async function grantPlugin(p: PluginMeta) {
  busy.value = p.id;
  try {
    await api.grantPlugin(p.id);
    if (p.disabled) await api.setPluginEnabled(p.id, true);
    await api.openPlugin(p.id);
    showToast(`已授权并打开插件「${p.id}」`);
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
    refresh();
  }
}

async function setPluginEnabled(p: PluginMeta, enabled: boolean) {
  busy.value = p.id;
  try {
    await api.setPluginEnabled(p.id, enabled);
    showToast(enabled ? `已启用插件「${p.name}」` : `已禁用插件「${p.name}」`);
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
    await refresh();
  }
}

async function revokePlugin(id: string) {
  busy.value = id;
  try {
    await api.revokePlugin(id);
    showToast(`已撤销插件「${id}」的授权`);
    // 浮层里显示的正是这个插件：关掉它，否则会停在一个已经变了的权限状态上
    if (expanded.value === id) expanded.value = "";
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
    refresh();
  }
}

/** 权限浮层里的「撤销授权」（列表行已经把撤销收进浮层，这里只做转发） */
const revoke = revokePlugin;

async function openPlugin(id: string) {
  busy.value = id;
  try {
    await api.openPlugin(id);
    showToast(`已打开插件「${id}」`);
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
  }
}

/** 卸载已安装插件；开发目录 / 系统插件会被宿主拒绝。 */
async function uninstallPlugin(p: PluginMeta) {
  busy.value = p.id;
  try {
    const msg = await api.removePlugin(p.id, keepPluginData.value);
    showToast(msg || `已卸载「${p.name}」`);
    expanded.value = "";
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    busy.value = "";
    await refresh();
  }
}

function requestUninstall(p: PluginMeta) {
  keepPluginData.value = true;
  confirmAction.value = { kind: "uninstall", plugin: p };
}

function requestDisable(p: PluginMeta) {
  confirmAction.value = { kind: "disable", plugin: p };
}

async function runConfirmedAction() {
  const action = confirmAction.value;
  if (!action) return;
  if (action.kind === "uninstall") await uninstallPlugin(action.plugin);
  else await setPluginEnabled(action.plugin, false);
  confirmAction.value = null;
}

async function openPluginsDir() {
  try {
    await api.openPluginsDir();
  } catch (e) {
    showToast(String(e), "err");
  }
}

/** 复制草稿项的错误信息，方便贴到 issue / 问人 */
async function copyError(p: PluginMeta) {
  const text = `${p.dir}\n${p.loadError || ""}`;
  try {
    await navigator.clipboard.writeText(text);
    showToast("错误信息已复制到剪贴板");
  } catch {
    showToast("复制失败，请手动选中文本", "err");
  }
}

function pickPluginIcon(plugin: PluginMeta) {
  iconTarget.value = plugin;
  iconInput.value?.click();
}

function onIconFileChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  const plugin = iconTarget.value;
  iconTarget.value = null;
  if (!file || !plugin) return;
  if (file.size > MAX_ICON_BYTES) {
    showToast("图标文件不能超过 256 KB", "err");
    return;
  }
  const reader = new FileReader();
  reader.onload = () => {
    try {
      setPluginIconOverride(plugin.id, String(reader.result || ""));
      showToast(`已更新「${plugin.name}」的图标`);
    } catch (error) {
      showToast(String(error), "err");
    }
  };
  reader.onerror = () => showToast("读取图标文件失败", "err");
  reader.readAsDataURL(file);
}

function resetPluginIcon(plugin: PluginMeta) {
  clearPluginIconOverride(plugin.id);
  showToast(`已恢复「${plugin.name}」的默认图标`);
}

async function refreshRuntime() {
  const request = ++runtimeRequest;
  try {
    const list = await api.pluginRuntimeStatus();
    if (disposed || request !== runtimeRequest) return;
    const map: Record<string, PluginRuntimeStatus> = {};
    for (const item of list) map[item.id] = item;
    runtimeById.value = map;
  } catch {
    /* 运行状态是辅助信息，失败时不打断插件管理 */
  }
}

/** 宿主事件监听：切页会销毁组件，必须随组件注销（见 composables/useHostEvents） */
const track = useHostEvents();

onMounted(async () => {
  await refresh();
  await applyFocusTarget();
  await refreshRuntime();
  runtimeTimer = window.setInterval(() => void refreshRuntime(), 3000);
  // 插件目录热重载：宿主检测到变更后广播事件，自动刷新列表
  track(
    await listen(EVENTS.PLUGINS_CHANGED, () => {
      refresh();
      void refreshRuntime();
    }),
  );
});

watch(
  () => props.focusTarget?.requestId,
  () => void applyFocusTarget(),
  { flush: "post" },
);

onBeforeUnmount(() => {
  disposed = true;
  refreshRequest += 1;
  runtimeRequest += 1;
  window.clearTimeout(locateTimer);
  if (runtimeTimer !== undefined) {
    window.clearInterval(runtimeTimer);
    runtimeTimer = undefined;
  }
});
</script>

<template>
  <div class="view">
    <header class="view-head">
      <div class="view-heading">
        <h1 class="view-title">插件</h1>
        <p class="view-sub">管理插件授权、功能入口与运行状态。双击行可快速打开。</p>
        <p v-if="runningSummary.count" class="runtime-summary">
          运行中 {{ runningSummary.count }} 个插件 · 内存
          {{ formatBytes(runningSummary.memory, { compact: false }) }} · CPU
          {{ runningSummary.cpu.toFixed(1) }}%
        </p>
      </div>
      <div class="view-actions">
        <div class="search keyword">
          <input v-model="keyword" class="input" placeholder="搜索插件…" spellcheck="false" />
          <button v-if="keyword" class="clear" title="清空" @click="keyword = ''">&#xe711;</button>
        </div>
        <button class="btn ghost" title="重新扫描插件目录" @click="refresh">
          <span class="btn-ico">&#xe72c;</span>
        </button>
        <button class="btn ghost" @click="openPluginsDir">
          <span class="btn-ico">&#xe8b7;</span>打开目录
        </button>
      </div>
    </header>

    <div class="split">
      <aside class="side">
        <div class="side-group">授权状态</div>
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
      </aside>

      <section class="pane">
        <div class="pane-body">
          <div ref="reflowRoot" class="pane-inner">
            <div v-if="loading" class="skeleton">
              <div v-for="i in 6" :key="i" class="skeleton-row" />
            </div>

            <div v-else-if="plugins.length === 0" class="empty">
              <div class="empty-ico">&#xe7b8;</div>
              <div class="empty-title">还没有安装任何插件</div>
              <div>
                把插件文件夹放入插件目录（每个插件含
                <code>plugin.json</code>），然后点右上角的刷新按钮。
              </div>
              <div class="empty-hint">也可以到「插件市场」安装。</div>
              <button class="btn ghost empty-btn" @click="openPluginsDir">
                <span class="btn-ico">&#xe8b7;</span>打开插件目录
              </button>
            </div>

            <div v-else-if="sorted.length === 0" class="empty">
              <div class="empty-ico">&#xe721;</div>
              <div class="empty-title">没有匹配的插件</div>
              <div>换个关键词，或点搜索框右侧的清除按钮清空筛选。</div>
            </div>

            <div v-else class="list">
              <div
                v-for="p in sorted"
                :key="p.id"
                :data-reflow-key="p.id"
                :data-plugin-id="p.id"
                class="trow plugin-row"
                :class="{
                  attn: !isDraft(p) && !isAuthorized(p),
                  draft: isDraft(p),
                  busy: busy === p.id,
                  off: p.disabled,
                  located: locatedPlugin === p.id,
                }"
                tabindex="-1"
                @dblclick="isPluginActive(p) && openPlugin(p.id)"
              >
                <span class="row-ico" :class="{ err: isDraft(p) }">
                  <ToolIcon v-if="!isDraft(p)" :plugin-id="p.id" :name="p.name" />
                  <template v-else>&#xe7ba;</template>
                </span>

                <div class="row-main">
                  <!-- 清单加载失败：直接给出原因与路径，别再让用户去翻宿主控制台 -->
                  <template v-if="isDraft(p)">
                    <div class="row-name">
                      <span>{{ p.name }}</span>
                      <span class="tag err">加载失败</span>
                    </div>
                    <div class="row-desc err-text" :title="p.loadError || ''">
                      {{ p.loadError }}
                    </div>
                    <div class="row-desc path">{{ p.dir }}</div>
                  </template>

                  <template v-else>
                    <div class="row-name">
                      <span>{{ p.name }}</span>
                      <span
                        v-if="p.system"
                        class="tag on"
                        title="宿主自带的系统插件：免授权、不可卸载"
                      >
                        系统
                      </span>
                      <span v-else-if="p.disabled" class="tag warn">已禁用</span>
                      <span v-else class="tag" :class="isAuthorized(p) ? 'ok' : 'warn'">
                        {{ isAuthorized(p) ? "已授权" : "待授权" }}
                      </span>
                      <span v-if="p.dev" class="tag on" title="来自开发目录（KITOVA_PLUGIN_DIR）">
                        开发中
                      </span>
                    </div>
                    <div v-if="p.description" class="row-desc" :title="p.description">
                      {{ p.description }}
                    </div>
                    <div class="plugin-facts">
                      <span
                        v-if="p.hotkey"
                        class="kbd"
                        :title="`全局热键：${formatHotkey(p.hotkey)}`"
                      >
                        {{ formatHotkey(p.hotkey) }}
                      </span>
                      <!-- 只留版本号：插件 ID 移到「权限」浮层里（行长，且日常并不需要） -->
                      <span class="ver" :title="`插件 ID：${p.id}`">v{{ p.version }}</span>
                    </div>
                    <div v-if="runtimeById[p.id]" class="plugin-runtime">
                      <span
                        class="tag"
                        :class="
                          runtimeById[p.id].visible
                            ? 'ok'
                            : runtimeById[p.id].background
                              ? 'on'
                              : ''
                        "
                      >
                        {{
                          runtimeById[p.id].visible
                            ? "运行中"
                            : runtimeById[p.id].background
                              ? "后台运行"
                              : "未运行"
                        }}
                      </span>
                      <span v-if="runtimeById[p.id].processCount" class="runtime-metrics">
                        {{ formatBytes(runtimeById[p.id].memoryBytes, { compact: false }) }} · CPU
                        {{ runtimeById[p.id].cpuPercent.toFixed(1) }}% ·
                        {{ runtimeById[p.id].processCount }} 进程
                      </span>
                    </div>
                  </template>
                </div>

                <template v-if="!isDraft(p)">
                  <div class="row-actions">
                    <button
                      class="btn sm ghost"
                      :title="
                        p.features.length
                          ? '配置这个插件的哪些功能放进工具箱'
                          : '这个插件没有声明任何功能（features）'
                      "
                      :disabled="!p.features.length"
                      @click="featurePanel = featurePanel === p.id ? '' : p.id"
                    >
                      功能<template v-if="p.features.length">
                        {{ p.features.filter((f) => isFeatureOn(p, f.id)).length }}/{{
                          p.features.length
                        }}</template
                      >
                    </button>
                    <button
                      class="btn sm ghost"
                      :title="expanded === p.id ? '收起权限详情' : '查看权限详情'"
                      @click="expanded = expanded === p.id ? '' : p.id"
                    >
                      {{ expanded === p.id ? "收起" : "权限" }}
                    </button>
                    <button
                      class="btn sm ghost"
                      title="上传自定义插件图标（PNG / JPEG / WebP / SVG，≤256 KB）"
                      @click="pickPluginIcon(p)"
                    >
                      图标
                    </button>
                    <button
                      v-if="pluginIconOverrides[p.id]"
                      class="btn sm ghost"
                      title="恢复默认插件图标"
                      @click="resetPluginIcon(p)"
                    >
                      默认图标
                    </button>
                    <button
                      v-if="!p.system && isAuthorized(p) && !p.disabled"
                      class="btn sm ghost"
                      :disabled="busy === p.id"
                      title="关闭插件窗口并停用其功能与全局热键，保留授权"
                      @click="requestDisable(p)"
                    >
                      禁用
                    </button>
                    <button
                      v-if="!p.system && !p.dev"
                      class="btn sm ghost danger"
                      :disabled="busy === p.id"
                      title="关闭并卸载插件，可选择是否保留插件数据与工具箱配置"
                      @click="requestUninstall(p)"
                    >
                      卸载
                    </button>
                    <button
                      v-if="!p.system && p.disabled"
                      class="btn sm"
                      :disabled="busy === p.id"
                      title="恢复插件运行；原授权与功能开关保持不变"
                      @click="setPluginEnabled(p, true)"
                    >
                      启用
                    </button>
                    <button
                      v-else-if="!p.system && !isAuthorized(p)"
                      class="btn sm"
                      :disabled="busy === p.id"
                      @click="grantPlugin(p)"
                    >
                      授权并启用
                    </button>
                    <button
                      v-else
                      class="btn sm"
                      :disabled="busy === p.id"
                      @click="openPlugin(p.id)"
                    >
                      打开
                    </button>
                  </div>
                </template>

                <button v-else class="btn sm ghost" title="复制错误信息" @click="copyError(p)">
                  复制错误
                </button>
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>

    <input
      ref="iconInput"
      type="file"
      accept="image/png,image/jpeg,image/webp,image/svg+xml"
      hidden
      @change="onIconFileChange"
    />

    <!-- 权限详情：独立浮层，避免把密列表撑高 -->
    <transition name="fade">
      <div v-if="expanded" class="perm-bar" @click.self="expanded = ''">
        <div class="perm-card">
          <template v-for="p in plugins" :key="p.id">
            <div v-if="p.id === expanded" class="perm-inner">
              <div class="perm-head">
                <span class="row-ico">
                  <ToolIcon :plugin-id="p.id" :name="p.name" />
                </span>
                <div>
                  <div class="row-name">{{ p.name }}</div>
                  <div class="perm-path">
                    {{ p.id }} · v{{ p.version }} · API v{{ p.apiVersion
                    }}<template v-if="p.minHostVersion">
                      · 需宿主 ≥ {{ p.minHostVersion }}</template
                    >
                  </div>
                  <div class="perm-path">{{ p.dir }}</div>
                </div>
                <span class="spacer" />
                <button class="btn sm ghost" @click="expanded = ''">关闭</button>
              </div>
              <div class="perm-grid">
                <span
                  v-for="perm in p.permissions"
                  :key="perm"
                  class="perm-chip"
                  :class="{ granted: p.system || p.granted.includes(perm) }"
                >
                  <span class="perm-ico" :class="{ on: p.system || p.granted.includes(perm) }">
                    {{ p.system || p.granted.includes(perm) ? "\ue73e" : "\ue739" }}
                  </span>
                  {{ permLabel(perm) }}
                </span>
                <span v-if="p.permissions.length === 0" class="perm-chip granted">
                  <span class="perm-ico on">&#xe73e;</span> 无需任何权限
                </span>
                <span v-if="p.system" class="perm-chip granted">
                  <span class="perm-ico on">&#xe73e;</span> 随应用分发，无需授权
                </span>
              </div>
              <!-- 撤销是低频 + 有副作用的操作，放在这里比天天占着列表行更合适 -->
              <div v-if="!p.system" class="perm-foot">
                <button
                  v-if="isAuthorized(p)"
                  class="btn sm ghost danger"
                  :disabled="busy === p.id"
                  @click="revoke(p.id)"
                >
                  撤销授权
                </button>
                <button
                  v-if="!p.dev"
                  class="btn sm ghost danger"
                  :disabled="busy === p.id"
                  @click="requestUninstall(p)"
                >
                  卸载
                </button>
                <span class="perm-note">
                  {{
                    isAuthorized(p)
                      ? "撤销后会关闭它的窗口并注销热键，下次使用需重新授权"
                      : "尚未授权：这个插件的功能不会出现在工具箱里"
                  }}
                </span>
              </div>
            </div>
          </template>
        </div>
      </div>
    </transition>

    <!-- 功能配置：插件能提供什么（声明）→ 我要看到什么（放进工具箱） -->
    <transition name="fade">
      <div v-if="featurePanelPlugin" class="perm-bar" @click.self="featurePanel = ''">
        <div class="perm-card">
          <div class="perm-inner">
            <div class="perm-head">
              <span class="row-ico">
                <ToolIcon :plugin-id="featurePanelPlugin.id" :name="featurePanelPlugin.name" />
              </span>
              <div>
                <div class="row-name">
                  {{ featurePanelPlugin.name }}
                  <span class="tag" :class="{ on: enabledCount > 0 }">
                    启用 {{ enabledCount }}/{{ featurePanelPlugin.features.length }}
                  </span>
                </div>
                <div class="perm-path">
                  {{ featurePanelPlugin.id }} · 放进工具箱的功能会出现在「工具箱」页
                </div>
              </div>
              <span class="spacer" />
              <button class="btn sm ghost" @click="featurePanel = ''">关闭</button>
            </div>

            <div class="feat-list">
              <div
                v-for="f in featurePanelPlugin.features"
                :key="f.id"
                :data-feature-id="f.id"
                class="feat-row"
                :class="{
                  off: !isFeatureOn(featurePanelPlugin, f.id),
                  located: locatedFeature === f.id,
                }"
                tabindex="-1"
              >
                <span class="row-ico">
                  <ToolIcon
                    :plugin-id="featurePanelPlugin.id"
                    :feature-id="f.id"
                    :name="f.name"
                    :glyph="f.icon"
                  />
                </span>
                <div class="row-main">
                  <div class="row-name">
                    <span>{{ f.name }}</span>
                    <span class="tag">{{ KIND_LABEL[f.kind] || f.kind }}</span>
                    <span v-if="f.host" class="tag on" title="由宿主实现的功能">宿主</span>
                  </div>
                  <div v-if="f.description" class="row-desc">{{ f.description }}</div>
                </div>
                <button
                  class="switch"
                  :class="{ on: isFeatureOn(featurePanelPlugin, f.id) }"
                  :disabled="busy === featurePanelPlugin.id"
                  :title="isFeatureOn(featurePanelPlugin, f.id) ? '移出工具箱' : '放进工具箱'"
                  @click="
                    toggleFeature(featurePanelPlugin, f.id, !isFeatureOn(featurePanelPlugin, f.id))
                  "
                >
                  <span class="knob" />
                </button>
              </div>
            </div>

            <p class="perm-note">
              缺省全部启用：插件升级新增的功能会自动出现在工具箱里。<br />
              关掉的功能不会出现在工具箱，随时可以在这里重新打开。
            </p>
          </div>
        </div>
      </div>
    </transition>

    <ConfirmDialog
      :open="!!confirmContent"
      :title="confirmContent?.title ?? ''"
      :message="confirmContent?.message ?? ''"
      :details="confirmContent?.details ?? ''"
      :confirm-label="confirmContent?.confirmLabel ?? ''"
      :tone="confirmContent?.tone ?? 'danger'"
      :busy="confirmBusy"
      :show-data-option="confirmAction?.kind === 'uninstall'"
      :keep-data="keepPluginData"
      @cancel="confirmAction = null"
      @confirm="runConfirmedAction"
      @update:keep-data="keepPluginData = $event"
    />

    <transition name="fade">
      <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
/* ---------- 插件列表：比工具箱那种密列表更宽松 ----------
   工具箱一行是「名称 + 描述 + 两个按钮」；插件行多了状态标签、热键、版本与
   三个操作，照搬行高会把内容挤成一团。共享的 12px 行内留白在这里再加一档，
   并让描述最多两行 —— 宁可少显示几行，也不要挤到读不出来。 */
.plugin-row {
  display: grid;
  grid-template-columns: 30px minmax(0, 1fr) auto;
  align-items: start;
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-3) var(--kt-space-5);
}
.plugin-row .row-ico {
  width: 30px;
  height: 30px;
  font-size: var(--kt-icon-md);
}
.plugin-row .row-ico:has(> .tool-pictogram[data-icon-key]) {
  font-size: 30px;
  background: transparent;
}
.plugin-row .row-main {
  min-width: 0;
}
.plugin-row .row-name {
  margin-bottom: 2px;
  flex-wrap: wrap;
  row-gap: var(--kt-space-1);
}
.plugin-row .row-name > span:first-child {
  flex: 0 1 auto;
  min-width: 6ch;
}
.plugin-row .row-desc {
  line-height: 1.55;
  /* 描述最多两行：截成半句话比省 12px 更糟 */
  white-space: normal;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
.plugin-row .row-actions {
  flex-wrap: wrap;
  justify-content: flex-end;
  row-gap: var(--kt-space-1);
  margin-left: var(--kt-space-2);
}
.plugin-facts {
  min-width: 0;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-1) var(--kt-space-2);
}
.runtime-summary {
  margin: 4px 0 0;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}
.plugin-runtime {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-1) var(--kt-space-2);
  margin-top: 4px;
}
.runtime-metrics {
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  color: var(--kt-text-muted);
}
.plugin-facts .kbd {
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
}
/* 版本号：弱化成一个不抢视线的角标 */
.ver {
  flex-shrink: 0;
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  color: var(--kt-text-muted);
}
/* 失败行：错误原因与路径各占一行，行距不要挤在一起 */
.plugin-row .row-desc.err-text {
  line-height: 1.5;
  -webkit-line-clamp: 3;
}
.plugin-row .row-desc.path {
  margin-top: 2px;
  line-height: 1.4;
}

/* 主内容极窄时才收起右侧操作列；普通窄窗口先保留一屏可扫的横向结构。 */
.list {
  container-name: plugin-list;
  container-type: inline-size;
}
@container plugin-list (max-width: 420px) {
  .plugin-row {
    grid-template-columns: 30px minmax(0, 1fr);
  }
  .plugin-row .row-actions {
    grid-column: 2;
    flex-wrap: wrap;
    margin-top: var(--kt-space-1);
    margin-left: 0;
  }
}

/* 权限浮层底部：撤销授权 + 说明 */
.perm-foot {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}
.btn.danger {
  color: var(--kt-danger);
  border-color: var(--kt-danger);
}
.btn.danger:hover {
  background: var(--kt-danger-soft);
}

.keyword {
  width: 200px;
}
.clear {
  position: absolute;
  right: 6px;
  top: 50%;
  transform: translateY(-50%);
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  font-size: var(--kt-fs-xs);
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

.plugin-row {
  cursor: default;
  /* 所有插件行都留这个下限：插件行比工具箱行多带状态标签、热键、版本，
     内容更多；描述又是两行，行高不够时会挤成一团。 */
  min-height: 60px;
}
.plugin-row.located,
.plugin-row:focus {
  background: var(--kt-accent-soft);
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.plugin-meta {
  white-space: nowrap;
}

/* 热键标签用 base.css 的全局 .kbd（快捷键胶囊）—— 之前这里有一份 scoped 副本，
   值与全局几乎相同，留着会让「改一处忘另一处」。 */

.trow.busy {
  opacity: 0.6;
}

/* ---------- 加载失败的草稿项 ---------- */
.trow.draft {
  background: var(--kt-danger-soft);
  cursor: default;
}
/* 与「待授权」(.trow.attn) 同构：都用左侧色条表达「这一行需要你注意」，
   只是颜色不同 —— 红=坏了要修，琥珀=等你批。 */
.trow.draft::before {
  background: var(--kt-danger);
}

/* 行内用红色显示原因；错误信息可能很长，允许它压过 meta 一栏 */
.err-text {
  color: var(--kt-danger);
  white-space: normal;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
.path {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  direction: rtl;
  text-align: left;
}

.warn-text {
  color: var(--kt-warning);
}
.empty-hint {
  margin-top: var(--kt-space-2);
  color: var(--kt-text-muted);
}
.empty-btn {
  margin-top: var(--kt-space-4);
}

/* ---------- 权限详情浮层 ---------- */
.perm-bar {
  position: fixed;
  inset: 0;
  z-index: var(--kt-z-popup);
  display: grid;
  place-items: center;
  background: rgba(15, 23, 42, 0.32);
  padding: var(--kt-space-5);
}
.perm-card {
  width: min(520px, 100%);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-pop);
  padding: var(--kt-space-4);
}
.perm-inner {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}
.perm-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
}
.perm-head .spacer {
  flex: 1;
}
.perm-path {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  word-break: break-all;
}
.perm-grid {
  display: flex;
  flex-wrap: wrap;
  gap: var(--kt-space-2);
}
.perm-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  padding: 3px 8px;
}
.perm-chip.granted {
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-color: transparent;
}
/* 权限小图标：勾 / 空框都由图标字体给，未授权保持弱化色 */
.perm-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
  line-height: 1;
}
.perm-ico:not(.on) {
  color: var(--kt-text-muted);
  opacity: 0.7;
}

/* 按钮内的小图标：与文字基线对齐，颜色跟随按钮 */
.btn-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
  line-height: 1;
  margin-right: 4px;
}

/* ---------- 功能配置浮层 ---------- */
.feat-list {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-1);
  max-height: min(52vh, 420px);
  overflow-y: auto;
}
.feat-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-2);
  border-radius: var(--kt-radius-sm);
}
.feat-row:hover {
  background: var(--kt-surface-2);
}
.feat-row.located,
.feat-row:focus {
  background: var(--kt-accent-soft);
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}
/* 已移出工具箱：整行降饱和，一眼看出「它现在不在工具箱里」 */
.feat-row.off .row-ico,
.feat-row.off .row-main {
  opacity: 0.5;
}
.feat-row .row-main {
  flex: 1;
  min-width: 0;
}
.perm-note {
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.7;
  color: var(--kt-text-muted);
}

/* 开关：宽 34px 轨道 + 圆钮，纯 CSS 状态由 .on 控制 */
.switch {
  flex-shrink: 0;
  position: relative;
  width: 34px;
  height: 20px;
  padding: 0;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  background: var(--kt-surface-2);
  cursor: pointer;
  transition: background var(--kt-dur) var(--kt-ease);
}
.switch .knob {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 14px;
  height: 14px;
  border-radius: var(--kt-radius-full);
  background: var(--kt-text-muted);
  transition:
    left var(--kt-dur) var(--kt-ease),
    background var(--kt-dur) var(--kt-ease);
}
.switch.on {
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}
.switch.on .knob {
  left: 16px;
  background: var(--kt-accent);
}
.switch:disabled {
  opacity: 0.5;
  cursor: default;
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
