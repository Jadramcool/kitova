<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import ToolIcon from "./components/ToolIcon.vue";
import { useHostChromeClose } from "./composables/useHostChromeClose";
import {
  applyHostAppearanceSnapshot,
  applyResolvedTheme,
  getHostAppearanceSnapshot,
  normalizeIncomingAppearanceSnapshot,
  readInitialHostThemeSnapshot,
  type IncomingHostAppearanceSnapshot,
} from "./composables/useTheme";

interface ChromeTab {
  id: string;
  label: string;
}

interface FooterItem {
  keys?: string[];
  label: string;
}

interface ChromeState {
  title?: string;
  badge?: string;
  tabs?: ChromeTab[];
  activeTab?: string;
  footerItems?: FooterItem[];
  footerStatus?: string;
  footerTone?: "ok" | "err" | "muted";
}

/** iframe 消息的联合载荷；具体字段由各消息分支自行校验。 */
interface PluginMessagePayload {
  requestId?: unknown;
  name?: unknown;
  pageToken?: unknown;
  pageUrl?: unknown;
  registrationId?: unknown;
  queryId?: unknown;
  items?: unknown;
  message?: unknown;
  method?: unknown;
  action?: unknown;
  enabled?: unknown;
}

const win = getCurrentWindow();
const frame = ref<HTMLIFrameElement | null>(null);
const iframeSrc = shallowRef("");
const maximized = shallowRef(false);
const alwaysOnTop = shallowRef(false);
const frameReady = shallowRef(false);
const initialFlushed = shallowRef(false);
const activeFeature = shallowRef("");
const chrome = reactive<ChromeState>({
  title: "",
  badge: "",
  tabs: [],
  activeTab: "",
  footerItems: [],
  footerStatus: "",
  footerTone: "muted",
});

function parseHashParams(): URLSearchParams {
  const hash = window.location.hash;
  const queryStart = hash.indexOf("?");
  return new URLSearchParams(queryStart >= 0 ? hash.slice(queryStart + 1) : "");
}

type PluginThemeSyncPolicy = "mode-only" | "follow-host" | "custom";

interface IncomingThemePayload {
  theme?: unknown;
  skin?: unknown;
  skinId?: unknown;
  tokens?: unknown;
  backdrop?: unknown;
  opacity?: unknown;
  policy?: unknown;
}

const currentTheme = ref<"light" | "dark">("light");
const pluginThemeSync = ref<PluginThemeSyncPolicy>("mode-only");
let latestHostSnapshot: IncomingHostAppearanceSnapshot | null = readInitialHostThemeSnapshot();
let hasExplicitTheme = false;
let pluginId = "";
let pluginName = "插件";
let pluginVersion = "";
let pluginEntry = "index.html";
let initialAction = "";
let initialFeature = "";
let initialInput = "";
let initialQuery = "";
let validPluginId = false;
let pluginOrigin = "";

function normalizeThemeSyncPolicy(raw: string | null): PluginThemeSyncPolicy {
  if (raw === "follow-host" || raw === "custom") return raw;
  return "mode-only";
}

function buildPluginThemePayload(): Record<string, unknown> {
  if (pluginThemeSync.value === "mode-only") {
    return {
      theme: currentTheme.value,
      policy: "mode-only",
    };
  }
  const snapshot = latestHostSnapshot ?? getHostAppearanceSnapshot();
  return {
    ...snapshot,
    theme: currentTheme.value,
    policy: pluginThemeSync.value,
  };
}

function buildContentSrc(
  id: string,
  entryPath: string,
  theme: "light" | "dark",
  query = "",
  skin = "",
): string {
  const encodedEntry = entryPath
    .split("/")
    .map((part) => encodeURIComponent(part))
    .join("/");
  // WebView2 不会为 iframe 的 `plugin:` scheme 自动安装处理器；
  // 使用 Tauri 在 Windows 上注册的 HTTP 映射地址，避免 iframe 导航被浏览器拒绝。
  const queryParam = query ? `&kt_query=${encodeURIComponent(query)}` : "";
  const skinParam =
    pluginThemeSync.value === "follow-host" && skin ? `&kt_skin=${encodeURIComponent(skin)}` : "";
  return `http://plugin.localhost/${id}/${encodedEntry}?kt_theme=${theme}${skinParam}${queryParam}`;
}

function resetChromeState() {
  chrome.title = "";
  chrome.badge = "";
  chrome.tabs = [];
  chrome.activeTab = "";
  chrome.footerItems = [];
  chrome.footerStatus = "";
  chrome.footerTone = "muted";
}

function syncFromHash(isInitial = false) {
  const params = parseHashParams();
  const themeParam = params.get("kt_theme");
  const parsedTheme = themeParam === "dark" || themeParam === "light" ? themeParam : null;
  const skinParam = params.get("kt_skin");
  pluginThemeSync.value = normalizeThemeSyncPolicy(params.get("kt_theme_sync"));
  pluginId = params.get("id") ?? "";
  pluginName = params.get("name") ?? "插件";
  pluginVersion = params.get("version") ?? "";
  pluginEntry = params.get("entry") ?? "index.html";
  initialAction = params.get("kt_action") ?? "";
  initialFeature = params.get("kt_feature") ?? "";
  initialInput = params.get("kt_input") ?? "";
  initialQuery = params.get("kt_query") ?? "";
  activeFeature.value = initialFeature;
  validPluginId = /^[a-z0-9_-]{1,64}$/.test(pluginId);

  if (isInitial && latestHostSnapshot) {
    hasExplicitTheme = true;
    currentTheme.value = latestHostSnapshot.theme;
    applyHostAppearanceSnapshot(latestHostSnapshot);
  } else if (parsedTheme) {
    hasExplicitTheme = true;
    currentTheme.value = parsedTheme;
    if (!latestHostSnapshot) {
      applyHostAppearanceSnapshot({
        theme: parsedTheme,
        ...(skinParam ? { skin: skinParam } : {}),
      });
    }
  }

  const resolvedSkin = latestHostSnapshot?.skin ?? skinParam ?? "";
  const nextSrc = validPluginId
    ? buildContentSrc(pluginId, pluginEntry, currentTheme.value, initialQuery, resolvedSkin)
    : "";
  try {
    pluginOrigin = nextSrc ? new URL(nextSrc).origin : "";
  } catch {
    pluginOrigin = "";
  }

  if (!isInitial && nextSrc !== iframeSrc.value) {
    frameReady.value = false;
    initialFlushed.value = false;
    queuedPluginEvents.length = 0;
    resetChromeState();
  }
  iframeSrc.value = nextSrc;
}

const title = computed(() => chrome.title || pluginName);
const tabs = computed(() => chrome.tabs ?? []);
const footerItems = computed(() => chrome.footerItems ?? []);

interface QueuedPluginEvent {
  type: "action" | "feature" | "input" | "open-query" | "theme";
  payload?: unknown;
}

const queuedPluginEvents: QueuedPluginEvent[] = [];

// iframe 是插件首屏的关键路径：首次渲染就带 URL，窗口控制状态稍后并行同步。
syncFromHash(true);

function sendToPlugin(type: string, payload?: unknown) {
  if (!pluginOrigin) return;
  frame.value?.contentWindow?.postMessage(
    { source: "kitova-host", type, payload: payload ?? null },
    pluginOrigin,
  );
}

function sendOrQueue(type: QueuedPluginEvent["type"], payload?: unknown) {
  if (!frameReady.value || !initialFlushed.value) {
    queuedPluginEvents.push({ type, payload });
    return;
  }
  sendToPlugin(type, payload);
}

const hostClose = useHostChromeClose({
  canNotify: () => Boolean(frameReady.value && frame.value?.contentWindow && pluginOrigin),
  notifyBeforeClose: (id) => sendToPlugin("before-close", { id }),
  destroy: () => win.destroy(),
});

function applyHostTheme(theme: "light" | "dark", explicit = true) {
  hasExplicitTheme ||= explicit;
  currentTheme.value = theme;
  applyResolvedTheme(theme);
  sendOrQueue("theme", buildPluginThemePayload());
}

function flushInitialEvents() {
  if (initialFlushed.value) return;
  initialFlushed.value = true;
  sendToPlugin("theme", buildPluginThemePayload());
  if (initialFeature) sendToPlugin("feature", { id: initialFeature });
  if (initialAction) sendToPlugin("action", { id: initialAction });
  if (initialInput) sendToPlugin("input", { id: initialInput });
  for (const event of queuedPluginEvents.splice(0)) {
    sendToPlugin(event.type, event.payload);
  }
}

function onFrameLoad() {
  markFrameReady();
}

function markFrameReady() {
  if (frameReady.value) return;
  frameReady.value = true;
  void nextTick(() => {
    flushInitialEvents();
    sendToPlugin("launcher-page-ready-request");
  });
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const prototype = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

function applyChromeState(value: Record<string, unknown>) {
  const state = value as ChromeState;
  chrome.title = typeof state.title === "string" ? state.title : "";
  chrome.badge = typeof state.badge === "string" ? state.badge : "";
  chrome.tabs = Array.isArray(state.tabs) ? state.tabs : [];
  chrome.activeTab = typeof state.activeTab === "string" ? state.activeTab : "";
  chrome.footerItems = Array.isArray(state.footerItems) ? state.footerItems : [];
  chrome.footerStatus = typeof state.footerStatus === "string" ? state.footerStatus : "";
  chrome.footerTone =
    state.footerTone === "ok" || state.footerTone === "err" || state.footerTone === "muted"
      ? state.footerTone
      : "muted";
}

function onChromeMessage(event: MessageEvent) {
  if (!frame.value || event.source !== frame.value.contentWindow || event.origin !== pluginOrigin) {
    return;
  }
  const data = event.data as {
    source?: string;
    type?: string;
    payload?:
      | ChromeState
      | { action?: string; enabled?: unknown }
      | { id?: string; allowed?: boolean }
      | { id?: string; queryId?: string; pageToken?: string; pageUrl?: string }
      | {
          requestId?: string;
          name?: string;
          pageToken?: string;
          pageUrl?: string;
          registrationId?: number;
          queryId?: string;
          items?: unknown;
          message?: string;
          ok?: boolean;
          value?: unknown;
          error?: string;
        }
      | { requestId?: unknown; method?: unknown };
  } | null;
  if (!data || data.source !== "kitova-plugin") return;
  const payload = data.payload as PluginMessagePayload | null;

  if (data.type === "ready") {
    markFrameReady();
    return;
  }
  if (data.type === "close-response") {
    hostClose.handleCloseResponse(payload);
    return;
  }
  if (data.type === "state" && isPlainObject(data.payload)) {
    applyChromeState(data.payload);
    return;
  }
  if (data.type === "launcher-register-provider" && payload) {
    const requestId = payload.requestId;
    const name = payload.name;
    const pageToken = payload.pageToken;
    const pageUrl = payload.pageUrl;
    if (
      typeof requestId !== "string" ||
      typeof name !== "string" ||
      typeof pageToken !== "string" ||
      typeof pageUrl !== "string"
    ) {
      return;
    }
    void invoke<number>("launcher_register_provider", { name, pageToken, pageUrl })
      .then((value) =>
        sendToPlugin("launcher-register-provider-response", { requestId, ok: true, value }),
      )
      .catch((error) =>
        sendToPlugin("launcher-register-provider-response", {
          requestId,
          ok: false,
          error: String(error),
        }),
      );
    return;
  }

  if (data.type === "launcher-unregister-provider" && payload) {
    const requestId = payload.requestId;
    const registrationId = payload.registrationId;
    const pageToken = payload.pageToken;
    if (
      typeof requestId !== "string" ||
      typeof registrationId !== "number" ||
      typeof pageToken !== "string"
    ) {
      return;
    }
    void invoke<void>("launcher_unregister_provider", { registrationId, pageToken })
      .then(() => sendToPlugin("launcher-unregister-provider-response", { requestId, ok: true }))
      .catch((error) =>
        sendToPlugin("launcher-unregister-provider-response", {
          requestId,
          ok: false,
          error: String(error),
        }),
      );
    return;
  }

  if (data.type === "launcher-page-ready" && payload) {
    const pageToken = payload.pageToken;
    const pageUrl = payload.pageUrl;
    if (typeof pageToken === "string" && typeof pageUrl === "string") {
      void invoke<void>("launcher_page_ready", { pageToken, pageUrl }).catch((error) => {
        console.error("[Kitova] provider 页面清理失败", error);
      });
    }
    return;
  }

  if (data.type === "launcher-query-response" && payload) {
    const queryId = payload.queryId;
    const registrationId = payload.registrationId;
    const pageToken = payload.pageToken;
    const pageUrl = payload.pageUrl;
    const items = payload.items;
    if (
      typeof queryId === "string" &&
      typeof registrationId === "number" &&
      typeof pageToken === "string" &&
      typeof pageUrl === "string" &&
      Array.isArray(items)
    ) {
      void invoke<void>("launcher_query_response", {
        queryId,
        registrationId,
        pageToken,
        pageUrl,
        items,
      }).catch((error) => console.error("[Kitova] provider 结果提交失败", error));
    }
    return;
  }

  if (data.type === "launcher-query-error" && payload) {
    const queryId = payload.queryId;
    const registrationId = payload.registrationId;
    const pageToken = payload.pageToken;
    const pageUrl = payload.pageUrl;
    const message = payload.message;
    if (
      typeof queryId === "string" &&
      typeof registrationId === "number" &&
      typeof pageToken === "string" &&
      typeof pageUrl === "string" &&
      typeof message === "string"
    ) {
      void invoke<void>("launcher_query_error", {
        queryId,
        registrationId,
        pageToken,
        pageUrl,
        message,
      }).catch((error) => console.error("[Kitova] provider 错误提交失败", error));
    }
    return;
  }

  if (data.type === "window-query" && payload && "requestId" in payload) {
    const requestId = payload.requestId;
    if (typeof requestId !== "string") return;
    const method = "method" in payload ? payload.method : "";
    const reply = (ok: boolean, value: unknown, error = "") =>
      sendToPlugin("window-query-response", { requestId, ok, value, error });
    if (method === "is-maximized") {
      void win
        .isMaximized()
        .then((value) => reply(true, value))
        .catch((error) => reply(false, null, String(error)));
    } else if (method === "is-always-on-top") {
      void win
        .isAlwaysOnTop()
        .then((value) => reply(true, value))
        .catch((error) => reply(false, null, String(error)));
    } else {
      reply(false, null, `unknown window query: ${String(method)}`);
    }
    return;
  }

  if (data.type === "request" && payload && "action" in payload) {
    const action = payload.action;
    if (action === "close") {
      void hostClose.requestClose();
    } else if (action === "minimize") {
      win.minimize().catch(() => {});
    } else if (action === "toggle-maximize") {
      void win
        .toggleMaximize()
        .then(syncWindowState)
        .catch(() => {});
    } else if (
      action === "set-always-on-top" &&
      "enabled" in payload &&
      typeof payload.enabled === "boolean"
    ) {
      const enabled = payload.enabled;
      void win
        .setAlwaysOnTop(enabled)
        .then(() => {
          alwaysOnTop.value = enabled;
        })
        .catch(() => {});
    }
  }
}

function onHostAction(event: Event) {
  const detail = (event as CustomEvent<{ id?: string }>).detail;
  if (detail?.id) sendOrQueue("action", { id: detail.id });
}

function onHostFeature(event: Event) {
  const detail = (event as CustomEvent<{ id?: string }>).detail;
  if (detail?.id) {
    activeFeature.value = detail.id;
    sendOrQueue("feature", { id: detail.id });
  }
}

function onHostInput(event: Event) {
  const detail = (event as CustomEvent<{ id?: string }>).detail;
  if (detail?.id) sendOrQueue("input", { id: detail.id });
}

function onHostOpenQuery(event: Event) {
  const detail = (event as CustomEvent<{ query?: string }>).detail;
  if (typeof detail?.query === "string" && detail.query) {
    sendOrQueue("open-query", { query: detail.query });
  }
}

function onHostTheme(event: Event) {
  const detail = (event as CustomEvent<IncomingThemePayload>).detail;
  const incoming = normalizeIncomingAppearanceSnapshot(detail);
  if (!incoming) return;
  hasExplicitTheme = true;
  currentTheme.value = incoming.theme;
  const hasFullAppearance =
    incoming.skin !== undefined ||
    incoming.tokens !== undefined ||
    incoming.backdrop !== undefined ||
    incoming.opacity !== undefined;
  latestHostSnapshot = hasFullAppearance
    ? incoming
    : { ...(latestHostSnapshot ?? incoming), theme: incoming.theme };
  applyHostAppearanceSnapshot(latestHostSnapshot);
  sendOrQueue("theme", buildPluginThemePayload());
}

function onHostLauncherQuery(event: Event) {
  const detail = (
    event as CustomEvent<{
      queryId?: string;
      query?: string;
      registrationId?: number;
      pageToken?: string;
      pageUrl?: string;
    }>
  ).detail;
  if (
    typeof detail?.queryId !== "string" ||
    !detail.queryId ||
    typeof detail.query !== "string" ||
    typeof detail.registrationId !== "number" ||
    typeof detail.pageToken !== "string" ||
    !detail.pageToken ||
    typeof detail.pageUrl !== "string" ||
    !detail.pageUrl
  ) {
    return;
  }
  sendToPlugin("launcher-query", detail);
}

function onHostLauncherCancel(event: Event) {
  const detail = (
    event as CustomEvent<{
      queryId?: string;
      registrationId?: number;
      pageToken?: string;
      pageUrl?: string;
    }>
  ).detail;
  if (
    typeof detail?.queryId !== "string" ||
    !detail.queryId ||
    typeof detail.registrationId !== "number" ||
    typeof detail.pageToken !== "string" ||
    !detail.pageToken ||
    typeof detail.pageUrl !== "string" ||
    !detail.pageUrl
  ) {
    return;
  }
  sendToPlugin("launcher-cancel", detail);
}

function onHostLauncherActivate(event: Event) {
  const detail = (
    event as CustomEvent<{
      id?: string;
      queryId?: string;
      registrationId?: number;
      pageToken?: string;
      pageUrl?: string;
    }>
  ).detail;
  if (
    typeof detail?.id !== "string" ||
    !detail.id ||
    typeof detail.queryId !== "string" ||
    !detail.queryId ||
    typeof detail.registrationId !== "number" ||
    typeof detail.pageToken !== "string" ||
    !detail.pageToken ||
    typeof detail.pageUrl !== "string" ||
    !detail.pageUrl
  ) {
    return;
  }
  // Rust 只把激活事件定向 eval 到原插件窗口。Host Chrome 再定向投递给
  // 当前 iframe；页内桥会用 pageToken + queryId 拒绝旧页面/旧查询。
  sendToPlugin("launcher-activate", {
    id: detail.id,
    queryId: detail.queryId,
    registrationId: detail.registrationId,
    pageToken: detail.pageToken,
    pageUrl: detail.pageUrl,
  });
}

async function syncWindowState() {
  if (disposed) return;
  const [maxResult, topResult] = await Promise.allSettled([win.isMaximized(), win.isAlwaysOnTop()]);
  if (disposed) return;
  if (maxResult.status === "fulfilled") maximized.value = maxResult.value;
  if (topResult.status === "fulfilled") alwaysOnTop.value = topResult.value;
}

function minimize() {
  win.minimize().catch(() => {});
}

function toggleMaximize() {
  win.toggleMaximize().catch(() => {});
}

let alwaysOnTopInFlight = false;

async function toggleAlwaysOnTop() {
  if (alwaysOnTopInFlight) return;
  alwaysOnTopInFlight = true;
  const next = !alwaysOnTop.value;
  try {
    await win.setAlwaysOnTop(next);
    if (disposed) return;
    alwaysOnTop.value = next;
  } catch {
    /* 窗口能力不可用时保持当前状态 */
  } finally {
    alwaysOnTopInFlight = false;
  }
}

function closeWindow() {
  void hostClose.requestClose();
}

function selectTab(tab: ChromeTab) {
  chrome.activeTab = tab.id;
  sendToPlugin("tab", { id: tab.id });
  frame.value?.contentWindow?.focus();
}

let unlistenResized: (() => void) | undefined;
let unlistenTheme: (() => void) | undefined;
let unlistenClose: (() => void) | undefined;
let disposed = false;
let resizeTimer: number | undefined;

function scheduleWindowStateSync() {
  if (disposed) return;
  window.clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(() => {
    resizeTimer = undefined;
    void syncWindowState();
  }, 80);
}

function onHashChange() {
  syncFromHash(false);
}

onMounted(() => {
  window.addEventListener("hashchange", onHashChange);
  window.addEventListener("message", onChromeMessage);
  window.addEventListener("kitova:action", onHostAction as EventListener);
  window.addEventListener("kitova:feature", onHostFeature as EventListener);
  window.addEventListener("kitova:input", onHostInput as EventListener);
  window.addEventListener("kitova:open-query", onHostOpenQuery as EventListener);
  window.addEventListener("kitova:theme", onHostTheme as EventListener);
  window.addEventListener("kitova:launcher-query", onHostLauncherQuery as EventListener);
  window.addEventListener("kitova:launcher-cancel", onHostLauncherCancel as EventListener);
  window.addEventListener("kitova:launcher-activate", onHostLauncherActivate as EventListener);
  void syncWindowState();
  void win
    .theme()
    .then((theme) => {
      if (!hasExplicitTheme && (theme === "dark" || theme === "light")) {
        applyHostTheme(theme, false);
      }
    })
    .catch(() => {
      /* 原生主题不可用时，已有主题或浅色回退仍可工作 */
    });
  void win
    .onThemeChanged(({ payload }) => {
      if (!hasExplicitTheme && (payload === "dark" || payload === "light")) {
        applyHostTheme(payload, false);
      }
    })
    .then((unlisten) => {
      if (disposed) unlisten();
      else unlistenTheme = unlisten;
    })
    .catch(() => {
      /* 原生主题事件不可用不影响内容加载 */
    });
  void win
    .onResized(scheduleWindowStateSync)
    .then((unlisten) => {
      if (disposed) unlisten();
      else unlistenResized = unlisten;
    })
    .catch(() => {
      /* 窗口事件不可用不影响内容加载 */
    });
  void win
    .onCloseRequested((event) => {
      event.preventDefault();
      void hostClose.requestClose();
    })
    .then((unlisten) => {
      if (disposed) unlisten();
      else unlistenClose = unlisten;
    })
    .catch(() => {
      /* 关闭握手不可用时仍可通过系统操作关闭窗口 */
    });
});

onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener("hashchange", onHashChange);
  window.removeEventListener("message", onChromeMessage);
  window.removeEventListener("kitova:action", onHostAction as EventListener);
  window.removeEventListener("kitova:feature", onHostFeature as EventListener);
  window.removeEventListener("kitova:input", onHostInput as EventListener);
  window.removeEventListener("kitova:open-query", onHostOpenQuery as EventListener);
  window.removeEventListener("kitova:theme", onHostTheme as EventListener);
  window.removeEventListener("kitova:launcher-query", onHostLauncherQuery as EventListener);
  window.removeEventListener("kitova:launcher-cancel", onHostLauncherCancel as EventListener);
  window.removeEventListener("kitova:launcher-activate", onHostLauncherActivate as EventListener);
  unlistenResized?.();
  unlistenTheme?.();
  unlistenClose?.();
  window.clearTimeout(resizeTimer);
  hostClose.dispose();
});
</script>

<template>
  <div class="plugin-host" :data-theme-sync="pluginThemeSync">
    <header class="host-titlebar" data-tauri-drag-region>
      <span class="host-ico" data-tauri-drag-region aria-hidden="true">
        <ToolIcon :plugin-id="pluginId" :feature-id="activeFeature" :name="pluginName" />
      </span>
      <div class="host-identity" data-tauri-drag-region>
        <strong>{{ title }}</strong>
        <span v-if="pluginVersion">v{{ pluginVersion }}</span>
      </div>

      <nav v-if="tabs.length" class="host-tabs" role="tablist" aria-label="插件功能">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          class="host-tab"
          :class="{ active: chrome.activeTab === tab.id }"
          type="button"
          role="tab"
          :aria-selected="chrome.activeTab === tab.id"
          @click="selectTab(tab)"
        >
          {{ tab.label }}
        </button>
      </nav>

      <span class="host-spacer" data-tauri-drag-region />
      <span v-if="chrome.badge" class="host-badge" data-tauri-drag-region>
        <span class="host-badge-dot" aria-hidden="true" />
        {{ chrome.badge }}
      </span>

      <button
        class="host-win-btn"
        :class="{ active: alwaysOnTop }"
        type="button"
        :title="alwaysOnTop ? '取消置顶' : '置顶'"
        :aria-label="alwaysOnTop ? '取消置顶' : '置顶'"
        :aria-pressed="alwaysOnTop"
        @click="toggleAlwaysOnTop"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M6 2.8h4M7 2.8v3.1L4.8 8.4v1.2h6.4V8.4L9 5.9V2.8M8 9.6v3.2" />
        </svg>
      </button>
      <button
        class="host-win-btn"
        type="button"
        title="最小化"
        aria-label="最小化"
        @click="minimize"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8h9" /></svg>
      </button>
      <button
        class="host-win-btn"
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
        class="host-win-btn close"
        type="button"
        title="关闭"
        aria-label="关闭"
        @click="closeWindow"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2" />
        </svg>
      </button>
    </header>

    <main class="host-content">
      <iframe
        v-if="iframeSrc"
        ref="frame"
        class="host-frame"
        :src="iframeSrc"
        title="插件内容"
        @load="onFrameLoad"
      />
      <div v-else class="host-error">插件 ID 无效，无法加载内容。</div>
    </main>

    <footer class="host-footer" :class="chrome.footerTone || 'muted'">
      <span class="host-footer-status">{{ chrome.footerStatus || "就绪" }}</span>
      <span class="host-footer-spacer" />
      <span
        v-for="(item, idx) in footerItems"
        :key="`${idx}-${item.label}`"
        class="host-footer-item"
      >
        <template v-for="key in item.keys || []" :key="`${idx}-${key}`">
          <kbd>{{ key }}</kbd>
        </template>
        <span>{{ item.label }}</span>
      </span>
    </footer>
  </div>
</template>

<style scoped>
.plugin-host {
  height: 100vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
}

.host-titlebar {
  flex: 0 0 36px;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-left: var(--kt-space-3);
  color: var(--kt-chrome-fg);
  background: var(--kt-chrome-bg);
  border-bottom: 1px solid var(--kt-chrome-border);
  user-select: none;
}

.host-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
  line-height: 1;
}
.host-ico:has(> .tool-pictogram[data-icon-key]) {
  font-size: 22px;
}

.host-identity {
  min-width: 0;
  display: flex;
  align-items: baseline;
  gap: 6px;
  white-space: nowrap;
}

.host-identity strong {
  max-width: 180px;
  overflow: hidden;
  color: var(--kt-chrome-fg-strong);
  font-size: var(--kt-fs-md);
  font-weight: 600;
  text-overflow: ellipsis;
}

.host-identity span {
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
}

.host-tabs {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 2px;
  margin-left: var(--kt-space-3);
  overflow: auto hidden;
}

.host-tab {
  flex: 0 0 auto;
  padding: 3px 12px;
  color: var(--kt-chrome-fg);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-sm);
}

.host-tab:hover {
  color: var(--kt-chrome-fg-strong);
  background: var(--kt-chrome-hover-bg);
}

.host-tab.active {
  color: var(--kt-chrome-active-fg);
  background: var(--kt-chrome-active-bg);
  font-weight: 600;
}

.host-spacer {
  flex: 1;
  align-self: stretch;
  min-width: 12px;
}

.host-badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.host-badge-dot {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}

.host-win-btn {
  width: 44px;
  align-self: stretch;
  display: grid;
  place-items: center;
  color: var(--kt-chrome-fg);
  background: transparent;
  border: 0;
}

.host-win-btn:hover {
  color: var(--kt-chrome-fg-strong);
  background: var(--kt-chrome-hover-bg);
}

.host-win-btn.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.host-win-btn.close:hover {
  color: var(--kt-accent-fg);
  background: var(--kt-chrome-close-hover);
}

.host-win-btn svg {
  width: var(--kt-icon-ctl);
  height: var(--kt-icon-ctl);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.25;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.host-win-btn:focus-visible,
.host-tab:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.host-content {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  background: var(--kt-surface);
}

.host-frame {
  width: 100%;
  height: 100%;
  display: block;
  background: var(--kt-surface);
  border: 0;
}

.plugin-host[data-theme-sync="follow-host"] .host-content,
.plugin-host[data-theme-sync="follow-host"] .host-frame {
  background: transparent;
}

.host-error {
  height: 100%;
  display: grid;
  place-items: center;
  color: var(--kt-danger);
  font-size: var(--kt-fs-sm);
}

.host-footer {
  flex: 0 0 30px;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 0 var(--kt-space-3);
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.host-footer.ok .host-footer-status {
  color: var(--kt-success);
}

.host-footer.err .host-footer-status {
  color: var(--kt-danger);
}

.host-footer-status {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.host-footer-spacer {
  flex: 1;
}

.host-footer-item {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.host-footer kbd {
  min-width: 20px;
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-bottom-color: var(--kt-border-strong);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  text-align: center;
}

@media (max-width: 900px) {
  .host-identity span,
  .host-badge,
  .host-footer-item:nth-of-type(n + 3) {
    display: none;
  }
}
</style>
