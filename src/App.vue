<script setup lang="ts">
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTheme, type ThemeMode } from "./composables/useTheme";
import { hostToolRoute, hostToolViewForHash } from "./lib/hostTools";
import ContextMenuHost from "./components/contextmenu/ContextMenuHost.vue";
import { initialSidebarCollapsed } from "./lib/layout";
import type { HostPage, PluginPageFocus, PluginPageTarget } from "./types/navigation";
import { EVENTS, type MainPageRequestedPayload } from "./types/events";
import brandIcon from "./assets/brand/kitova-app.svg";

const QuickLauncher = defineAsyncComponent(() => import("./QuickLauncher.vue"));
const PluginHostView = defineAsyncComponent(() => import("./PluginHostView.vue"));
const WorkbenchView = defineAsyncComponent(() => import("./WorkbenchView.vue"));
const CommandPalette = defineAsyncComponent(() => import("./CommandPalette.vue"));
const DevStatusBar = defineAsyncComponent(() => import("./DevStatusBar.vue"));
const PluginsView = defineAsyncComponent(() => import("./PluginsView.vue"));
const ToolboxView = defineAsyncComponent(() => import("./ToolboxView.vue"));
const MarketView = defineAsyncComponent(() => import("./MarketView.vue"));
const SettingsView = defineAsyncComponent(() => import("./SettingsView.vue"));
const RuntimeMonitorView = defineAsyncComponent(() => import("./RuntimeMonitorView.vue"));

/** 开发环境（Vite DEV）：底部多一条资源监控状态栏，发布构建里不存在 */
const isDev = import.meta.env.DEV;

// 路由分流：quick 面板与宿主工具窗口都从 hash 启动。
// 工具视图在 `lib/hostTools.ts` 注册，并按需动态加载。
const isQuickPanel = hostToolRoute(window.location.hash) === "quick";
const hostToolView = hostToolViewForHash(window.location.hash);
const isPluginHostWindow = hostToolRoute(window.location.hash) === "plugin-host";

// 版本号来自 vite.config.ts 的 define（单一来源：package.json）
const APP_VERSION = __APP_VERSION__;

type ViewKey = HostPage;

const NAV: { key: ViewKey; icon: string; label: string; svg?: string }[] = [
  { key: "workbench", icon: "\ue7c4", label: "工作台" },
  { key: "plugins", icon: "\ue7b8", label: "插件" },
  { key: "toolbox", icon: "\ue8fd", label: "工具库" },
  { key: "market", icon: "\ue719", label: "插件市场" },
  {
    key: "monitor",
    icon: "",
    label: "资源监控",
    svg: "M1.5 8h2.6l1.5-4 3 8 1.5-4h4.4",
  },
  { key: "settings", icon: "\ue713", label: "设置" },
];

const view = ref<ViewKey>("workbench");
const pluginPageFocus = ref<PluginPageFocus | null>(null);
let pluginPageRequest = 0;
const { mode, setMode } = useTheme();
const SIDEBAR_STORAGE_KEY = "kitova.sidebarCollapsed";
const savedSidebarState = localStorage.getItem(SIDEBAR_STORAGE_KEY);
const sidebarCollapsed = ref(initialSidebarCollapsed(savedSidebarState, window.innerWidth));

/** 主题三态循环：浅色 → 深色 → 跟随系统 */
const THEME_CYCLE: ThemeMode[] = ["light", "dark", "system"];
const THEME_META: Record<ThemeMode, { icon: string; label: string }> = {
  light: { icon: "\ue706", label: "浅色" },
  dark: { icon: "\ue708", label: "深色" },
  system: { icon: "\uf13b", label: "跟随系统" },
};
const themeMeta = computed(() => THEME_META[mode.value]);

function cycleTheme() {
  const next = THEME_CYCLE[(THEME_CYCLE.indexOf(mode.value) + 1) % THEME_CYCLE.length];
  setMode(next);
}

function openCommandPalette() {
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true }));
}

function toggleSidebar() {
  sidebarCollapsed.value = !sidebarCollapsed.value;
  localStorage.setItem(SIDEBAR_STORAGE_KEY, sidebarCollapsed.value ? "1" : "0");
}

/** 普通导航不保留上一次的插件管理目标。 */
function navigate(next: ViewKey) {
  pluginPageFocus.value = null;
  view.value = next;
}

/** 从功能卡片进入插件页时，带稳定身份用于定位与展开。 */
function managePlugin(target: PluginPageTarget) {
  pluginPageFocus.value = { ...target, requestId: ++pluginPageRequest };
  view.value = "plugins";
}

/* ---------- 自绘标题栏 ----------
   主窗口关掉了系统装饰（tauri.conf.json 的 decorations: false），所以窗口按钮要自己画。
   - 拖动与双击最大化交给 `data-tauri-drag-region`（宿主处理）。
   - 关闭按钮走 `close()`：销毁窗口，宿主通过托盘保持运行。
   - 这些按钮不能带 drag-region，否则点不动。 */
const win = getCurrentWindow();
const maximized = ref(false);

async function syncMaximized() {
  try {
    maximized.value = await win.isMaximized();
  } catch {
    /* 拿不到就显示「最大化」 */
  }
}

function minimize() {
  win.minimize().catch(() => {});
}
function toggleMaximize() {
  win.toggleMaximize().catch(() => {});
}
function closeWindow() {
  win.close().catch(() => {});
}

let unlistenResize: (() => void) | undefined;
let unlistenMainPage: (() => void) | undefined;
let resizeTimer: ReturnType<typeof setTimeout> | null = null;
let disposed = false;
onMounted(async () => {
  if (isQuickPanel || hostToolView || isPluginHostWindow) return;
  const unlistenPage = await listen<MainPageRequestedPayload>(
    EVENTS.MAIN_PAGE_REQUESTED,
    (event) => {
      pluginPageFocus.value = null;
      view.value = event.payload.page;
    },
  );
  if (disposed) {
    unlistenPage();
    return;
  }
  unlistenMainPage = unlistenPage;
  await syncMaximized();
  if (disposed) return;
  const unlistenResizeEvent = await win.onResized(() => {
    if (disposed) return;
    if (resizeTimer) clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      resizeTimer = null;
      if (!disposed) void syncMaximized();
    }, 80);
  });
  if (disposed) unlistenResizeEvent();
  else unlistenResize = unlistenResizeEvent;
});
onUnmounted(() => {
  disposed = true;
  if (resizeTimer) {
    clearTimeout(resizeTimer);
    resizeTimer = null;
  }
  unlistenMainPage?.();
  unlistenResize?.();
});
</script>

<template>
  <PluginHostView v-if="isPluginHostWindow" />
  <component :is="hostToolView" v-else-if="hostToolView" />
  <QuickLauncher v-else-if="isQuickPanel" />

  <div v-else class="app" :class="{ 'sidebar-collapsed': sidebarCollapsed }">
    <header class="titlebar" data-tauri-drag-region>
      <span class="tb-brand" data-tauri-drag-region :title="`Kitova v${APP_VERSION}`">
        <span class="tb-logo" aria-hidden="true">
          <img :src="brandIcon" alt="" draggable="false" />
        </span>
        <span class="tb-name">Kitova</span>
      </span>

      <button
        class="global-find"
        type="button"
        aria-label="打开命令面板"
        title="搜索 Kitova 工具（Ctrl+K）"
        @click="openCommandPalette"
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <circle cx="8.5" cy="8.5" r="5.2" />
          <path d="m12.3 12.3 4.2 4.2" />
        </svg>
        <span>搜索 Kitova 工具</span>
        <span class="kbd">Ctrl K</span>
      </button>

      <div class="titlebar-tools">
        <button
          class="tb-btn"
          :title="`主题：${themeMeta.label}（点击切换）`"
          aria-label="切换主题"
          @click="cycleTheme"
        >
          <svg v-if="mode === 'light'" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="2.9" />
            <path
              d="M8 3.2v1.4M8 11.4v1.4M3.2 8h1.4M11.4 8h1.4M4.6 4.6l1 1M10.4 10.4l1 1M11.4 4.6l-1 1M5.6 10.4l-1 1"
            />
          </svg>
          <svg v-else-if="mode === 'dark'" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M12.8 9.6A4.4 4.4 0 0 1 6.4 3.2a4.6 4.6 0 1 0 6.4 6.4z" />
          </svg>
          <svg v-else viewBox="0 0 16 16" aria-hidden="true">
            <rect x="3.4" y="4" width="9.2" height="6.6" rx="1.2" />
            <path d="M6.4 13.2h3.2M8 10.6v2.6" />
          </svg>
        </button>
        <span class="tb-divider" />
        <button class="tb-btn" title="最小化" aria-label="最小化" @click="minimize">
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8h9" /></svg>
        </button>
        <button
          class="tb-btn"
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
          class="tb-btn close"
          title="隐藏到托盘（程序继续运行）"
          aria-label="隐藏到托盘"
          @click="closeWindow"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" />
          </svg>
        </button>
      </div>
    </header>

    <div class="shell">
      <aside class="sidebar" id="app-sidebar" aria-label="主导航">
        <nav class="nav">
          <button
            v-for="n in NAV"
            :key="n.key"
            class="nav-item"
            :class="{ active: view === n.key }"
            type="button"
            :title="n.label"
            :aria-label="n.label"
            :aria-current="view === n.key ? 'page' : undefined"
            @click="navigate(n.key)"
          >
            <span class="nav-ico" aria-hidden="true">
              <svg v-if="n.svg" viewBox="0 0 16 16"><path :d="n.svg" /></svg>
              <template v-else>{{ n.icon }}</template>
            </span>
            <span class="nav-text">{{ n.label }}</span>
          </button>
        </nav>

        <div class="sidebar-spacer" />

        <button
          class="sidebar-collapse-action"
          type="button"
          :aria-expanded="!sidebarCollapsed"
          aria-controls="app-sidebar"
          :title="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
          :aria-label="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
          @click="toggleSidebar"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path v-if="sidebarCollapsed" d="m6 3.8 4.2 4.2L6 12.2" />
            <path v-else d="M10 3.8 5.8 8l4.2 4.2" />
          </svg>
          <span class="sidebar-collapse-label">{{
            sidebarCollapsed ? "展开侧栏" : "收起侧栏"
          }}</span>
        </button>
      </aside>

      <main class="stage">
        <div class="workspace-sheet">
          <Transition name="view-switch">
            <KeepAlive :max="4" exclude="RuntimeMonitorView,SettingsView">
              <WorkbenchView v-if="view === 'workbench'" key="workbench" @navigate="navigate" />
              <PluginsView
                v-else-if="view === 'plugins'"
                key="plugins"
                :focus-target="pluginPageFocus"
                @focus-handled="pluginPageFocus = null"
              />
              <ToolboxView
                v-else-if="view === 'toolbox'"
                key="toolbox"
                @navigate="navigate"
                @manage-plugin="managePlugin"
              />
              <MarketView v-else-if="view === 'market'" key="market" />
              <RuntimeMonitorView v-else-if="view === 'monitor'" key="monitor" />
              <SettingsView v-else key="settings" />
            </KeepAlive>
          </Transition>
        </div>
      </main>
    </div>

    <CommandPalette />
    <DevStatusBar v-if="isDev" />
  </div>
  <ContextMenuHost />
</template>

<style scoped>
.app {
  --kt-sidebar-current: var(--kt-side-w);
  --kt-sidebar-motion: 180ms;
  display: flex;
  flex-direction: column;
  height: 100vh;
  overflow: hidden;
  background: var(--kt-bg);
}

.app.sidebar-collapsed {
  --kt-sidebar-current: 64px;
}

.shell {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.titlebar {
  flex: 0 0 48px;
  position: relative;
  display: flex;
  align-items: center;
  min-width: 0;
  padding-left: 0;
  color: var(--kt-chrome-fg);
  background: var(--kt-chrome-bg);
  user-select: none;
}

.tb-brand {
  width: var(--kt-sidebar-current);
  flex: 0 0 var(--kt-sidebar-current);
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 10px;
  padding-left: 10px;
  overflow: hidden;
  transition:
    width var(--kt-sidebar-motion) linear,
    flex-basis var(--kt-sidebar-motion) linear,
    padding-left var(--kt-sidebar-motion) linear;
}
.tb-logo {
  width: 28px;
  height: 28px;
  flex: 0 0 28px;
  display: block;
}
.tb-logo img {
  width: 28px;
  height: 28px;
  display: block;
}
.tb-name {
  max-width: 120px;
  color: var(--kt-chrome-fg-strong);
  font-size: var(--kt-fs-md);
  font-weight: 700;
  letter-spacing: -0.01em;
  overflow: hidden;
  white-space: nowrap;
  transition:
    max-width var(--kt-sidebar-motion) linear,
    opacity 120ms linear;
}
.global-find {
  position: absolute;
  top: 50%;
  left: 50%;
  width: min(480px, calc(100% - 420px));
  height: 32px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 10px;
  color: var(--kt-text-muted);
  text-align: left;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  transform: translate(-50%, -50%);
}
.global-find:hover {
  border-color: var(--kt-border-strong);
  color: var(--kt-text);
}
.global-find svg {
  width: 15px;
  height: 15px;
  flex: 0 0 15px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
}
.global-find > span:nth-child(2) {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.global-find .kbd {
  flex: 0 0 auto;
  background: var(--kt-surface-2);
}

.titlebar-tools {
  height: 100%;
  display: flex;
  align-items: stretch;
  margin-left: auto;
}
.tb-divider {
  width: 1px;
  height: 18px;
  margin: auto var(--kt-space-2);
  background: var(--kt-chrome-border);
}
.tb-btn {
  width: 44px;
  height: 48px;
  display: grid;
  place-items: center;
  color: var(--kt-chrome-fg);
  background: transparent;
  border: 0;
  cursor: pointer;
}
.tb-btn:hover {
  color: var(--kt-chrome-fg-strong);
  background: var(--kt-chrome-hover-bg);
}
.tb-btn svg {
  width: var(--kt-icon-ctl);
  height: var(--kt-icon-ctl);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.tb-btn.close:hover {
  color: #fff;
  background: var(--kt-chrome-close-hover);
}

.sidebar {
  width: var(--kt-sidebar-current);
  flex: 0 0 var(--kt-sidebar-current);
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 10px 10px 12px;
  overflow: auto;
  color: var(--kt-text-muted);
  background: var(--kt-chrome-bg);
  user-select: none;
  transition:
    width var(--kt-sidebar-motion) linear,
    flex-basis var(--kt-sidebar-motion) linear,
    padding var(--kt-sidebar-motion) linear;
}
.sidebar-collapse-action {
  width: 100%;
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 8px;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  transition:
    width var(--kt-sidebar-motion) linear,
    padding var(--kt-sidebar-motion) linear,
    color var(--kt-dur-fast) linear,
    background var(--kt-dur-fast) linear,
    border-color var(--kt-dur-fast) linear;
}

.sidebar-collapse-action:hover {
  color: var(--kt-text);
  background: var(--kt-chrome-hover-bg);
  border-color: var(--kt-border);
}

.sidebar-collapse-action svg {
  width: 14px;
  height: 14px;
  flex: 0 0 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.nav {
  display: grid;
  gap: 2px;
}
.nav-item {
  position: relative;
  min-height: 36px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 9px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  font-size: var(--kt-fs-md);
  transition:
    width var(--kt-sidebar-motion) linear,
    min-height var(--kt-sidebar-motion) linear,
    gap var(--kt-sidebar-motion) linear,
    padding var(--kt-sidebar-motion) linear,
    background var(--kt-dur-fast) linear,
    color var(--kt-dur-fast) linear;
}
.nav-item:hover {
  color: var(--kt-text);
  background: var(--kt-chrome-hover-bg);
}
.nav-item.active {
  color: var(--kt-text);
  background: var(--kt-chrome-active-bg);
  font-weight: 600;
}
.nav-item.active::after {
  content: "";
  position: absolute;
  right: 9px;
  bottom: 6px;
  left: 35px;
  height: 2px;
  background: var(--kt-accent);
}
.nav-ico {
  width: 16px;
  flex: 0 0 16px;
  color: currentColor;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
  text-align: center;
}
.nav-ico svg {
  display: block;
  width: 16px;
  height: 16px;
  margin: 0 auto;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.nav-text {
  max-width: 100%;
  opacity: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition:
    max-width var(--kt-sidebar-motion) linear,
    opacity 120ms linear;
}
.sidebar-spacer {
  flex: 1;
  min-height: 20px;
}

.sidebar-collapsed .tb-brand {
  padding-left: 18px;
}

.sidebar-collapsed .tb-name {
  max-width: 0;
  opacity: 0;
}

.sidebar-collapsed .nav-text {
  max-width: 0;
  opacity: 0;
}

.sidebar-collapsed .sidebar {
  padding-right: 7px;
  padding-left: 7px;
}

.sidebar-collapsed .sidebar-collapse-action {
  width: 40px;
  justify-content: center;
  margin-right: auto;
  margin-left: auto;
  padding: 0;
}

.sidebar-collapsed .sidebar-collapse-label {
  display: none;
}

.sidebar-collapsed .nav-item {
  width: 40px;
  min-height: 40px;
  margin: 0 auto;
  justify-content: center;
  padding: 0;
  gap: 0;
}

.sidebar-collapsed .nav-item.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.sidebar-collapsed .nav-item.active::after {
  display: none;
}

.stage {
  flex: 1;
  min-width: 0;
  min-height: 0;
  height: 100%;
  display: flex;
  overflow: hidden;
  background: var(--kt-chrome-bg);
}
.workspace-sheet {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  margin: 0 8px 8px 0;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
}
.workspace-sheet > .view {
  height: 100%;
}

.view-switch-enter-active,
.view-switch-leave-active {
  position: absolute;
  inset: 0;
  transition:
    opacity 150ms linear,
    transform 150ms linear;
  will-change: opacity, transform;
}
.view-switch-enter-active {
  z-index: 1;
}
.view-switch-leave-active {
  z-index: 0;
  pointer-events: none;
}
.view-switch-enter-from {
  opacity: 0;
  transform: translateY(4px);
}
.view-switch-leave-to {
  opacity: 0;
  transform: translateY(-2px);
}

@media (max-width: 680px) {
  .global-find > span:nth-child(2),
  .global-find .kbd {
    display: none;
  }

  .workspace-sheet {
    margin: 0 6px 6px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .tb-brand,
  .tb-name,
  .sidebar,
  .nav-item,
  .nav-text,
  .sidebar-collapse-action {
    transition: none;
  }

  .view-switch-enter-active,
  .view-switch-leave-active {
    transition: none;
  }
}
</style>
