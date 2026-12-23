<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";

defineOptions({ name: "SettingsView" });
import { useDensity, type Density } from "./composables/useDensity";
import { useFontScale, type FontScale } from "./composables/useFontScale";
import { useHostEvents } from "./composables/useHostEvents";
import {
  STANDALONE_OPACITY_MAX,
  STANDALONE_OPACITY_MIN,
  useTheme,
  type ThemeMode,
} from "./composables/useTheme";
import { useToast } from "./composables/useToast";
import { formatBytes } from "./lib/systemInfo";
import type { HotkeyStatus, WebViewCacheProfile, WebViewCacheStats } from "./types";
import { EVENTS, type AutostartChangedPayload } from "./types/events";
import type { CatalogEntry } from "./types/toolbox";
import HotkeyInput from "./HotkeyInput.vue";
import LauncherAppsSettings from "./components/launcher/LauncherAppsSettings.vue";
import UpdateSettings from "./components/settings/UpdateSettings.vue";

const { message: toast, type: toastType, show: showToast } = useToast();
const trackHostEvent = useHostEvents();
const {
  mode,
  skin,
  customThemes,
  standaloneBackdrop,
  standaloneOpacity,
  setMode,
  setSkin,
  setStandaloneBackdrop,
  setStandaloneOpacity,
  importCustomTheme,
  removeCustomTheme,
} = useTheme();
const { scale, setScale } = useFontScale();
const { density, setDensity } = useDensity();

const DEFAULTS = { mainToggleHotkey: "ctrl+alt+shift+space", quickToggleHotkey: "alt+space" };
const APP_VERSION = __APP_VERSION__;

const mainToggle = ref("");
const quickToggle = ref("");
const statuses = ref<HotkeyStatus[]>([]);

/** 可配快捷键的功能（只有动作类有意义：模块是开窗口，组件还没承载物） */
const features = ref<CatalogEntry[]>([]);
/** 已设置的功能快捷键，键是 `FeatureRef` 的稳定标识 `plugin:<插件>:<功能>` */
const featureHotkeys = ref<Record<string, string>>({});
const saving = ref(false);
/**
 * 剪贴板来源进程黑名单（文本框里的原文，一行一个进程名）。
 *
 * 存文本而不是数组：用户正在输入的那一行（还没敲完、还是空行）不该被中途改写。
 */
const blacklistText = ref("");
const savingClipboard = ref(false);
const autostartEnabled = ref(false);
const autostartLoading = ref(true);
const autostartSaving = ref(false);
const autostartError = ref("");
const cacheStats = ref<WebViewCacheStats | null>(null);
const cacheLoading = ref(false);
const cacheClearing = ref("");
const cacheError = ref("");
const section = ref("hotkeys");

const SECTIONS = [
  {
    key: "hotkeys",
    label: "全局热键",
    title: "全局热键",
    description: "配置主窗口、输入面板与常用动作的唤醒方式。",
    icon: "\ue765",
  },
  {
    key: "startup",
    label: "启动与驻留",
    title: "启动与驻留",
    description: "决定 Kitova 如何随 Windows 启动，以及关闭主面板后的运行方式。",
    icon: "\ue7e8",
  },
  {
    key: "launcher",
    label: "启动器应用",
    title: "启动器应用",
    description: "管理快捷面板的应用索引，并手动添加 Windows 未注册或缺少开始菜单入口的程序。",
    icon: "\ue7c4",
  },
  {
    key: "storage",
    label: "存储与缓存",
    title: "存储与缓存",
    description: "查看主界面与各插件的 WebView2 数据占用，并清理可再生缓存。",
    icon: "\ue7f4",
  },
  {
    key: "clipboard",
    label: "剪贴板",
    title: "剪贴板",
    description: "控制哪些来源进程不会进入剪贴板历史。",
    icon: "\ue14f",
  },
  {
    key: "plugins",
    label: "插件目录",
    title: "插件目录",
    description: "查看插件的安装位置，并进入对应的管理页面。",
    icon: "\ue8b7",
  },
  {
    key: "appearance",
    label: "外观主题",
    title: "外观主题",
    description: "选择 Kitova 的显示方式，修改会立即生效并保存在本机。",
    icon: "\ue790",
  },
  {
    key: "updates",
    label: "更新",
    title: "更新与版本",
    description: "检查 Beta 更新，下载并安装新的 Kitova 版本。",
    icon: "\ue895",
  },
  {
    key: "about",
    label: "关于",
    title: "关于 Kitova",
    description: "查看版本、技术栈和项目文档入口。",
    icon: "\ue946",
  },
];

const activeSection = computed(
  () => SECTIONS.find((item) => item.key === section.value) ?? SECTIONS[0],
);

const THEMES: { key: ThemeMode; label: string; icon: string; hint: string }[] = [
  { key: "system", label: "跟随系统", icon: "\uf13b", hint: "随 Windows 深浅色设置自动切换" },
  { key: "light", label: "浅色", icon: "\ue706", hint: "始终使用浅色主题" },
  { key: "dark", label: "深色", icon: "\ue708", hint: "始终使用深色主题" },
];

const SKINS: { key: string; label: string; icon: string; hint: string }[] = [
  { key: "default", label: "默认", icon: "\ue790", hint: "当前中性简洁风格" },
  { key: "acrylic", label: "亚克力", icon: "\ue7f4", hint: "半透明层叠 · 背景模糊" },
  { key: "liquid-glass", label: "液态玻璃", icon: "\ue945", hint: "光学折射 · 镜面高光" },
];
const OPACITY_PRESETS = [65, 85, 100];

/** 界面字号三档；`size` 只用于选项里那个 A 的预览大小 */
const FONT_SCALES: { key: FontScale; label: string; preview: string; hint: string }[] = [
  { key: "small", label: "小", preview: "var(--kt-fs-sm)", hint: "90% · 一屏看更多" },
  { key: "normal", label: "中", preview: "var(--kt-fs-lg)", hint: "100% · 默认" },
  { key: "large", label: "大", preview: "var(--kt-icon-md)", hint: "115% · 更好读" },
];

/** 界面密度两档；`lines` 是选项里那叠横线的条数（视觉上直接表达疏密） */
const DENSITIES: { key: Density; label: string; lines: number; hint: string }[] = [
  { key: "comfortable", label: "舒适", lines: 3, hint: "行距宽松 · 默认" },
  { key: "compact", label: "紧凑", lines: 5, hint: "一屏多看几行" },
];

const themeLabel = computed(
  () => THEMES.find((item) => item.key === mode.value)?.label ?? "跟随系统",
);
const skinLabel = computed(() => {
  const custom = customThemes.value.find((item) => item.id === skin.value);
  if (custom) return custom.name;
  return SKINS.find((item) => item.key === skin.value)?.label ?? "默认";
});
const fontLabel = computed(
  () => FONT_SCALES.find((item) => item.key === scale.value)?.label ?? "中",
);
const densityLabel = computed(
  () => DENSITIES.find((item) => item.key === density.value)?.label ?? "舒适",
);

function resetAppearance() {
  setMode("system");
  setSkin("default");
  setStandaloneBackdrop(true);
  setStandaloneOpacity(100);
  setScale("normal");
  setDensity("comfortable");
  showToast("外观已恢复为跟随系统、默认皮肤、中号字和舒适密度");
}

function onStandaloneOpacityInput(event: Event) {
  const input = event.target as HTMLInputElement;
  setStandaloneOpacity(input.valueAsNumber);
}

async function onImportTheme(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  try {
    const text = await file.text();
    const theme = importCustomTheme(text);
    showToast(`已导入并应用主题「${theme.name}」`);
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error), "err");
  }
}

function deleteCustomSkin(id: string) {
  removeCustomTheme(id);
  showToast("已删除自定义主题");
}

function moveSection(event: KeyboardEvent, index: number) {
  let nextIndex = index;
  if (event.key === "ArrowRight") nextIndex = (index + 1) % SECTIONS.length;
  else if (event.key === "ArrowLeft") nextIndex = (index - 1 + SECTIONS.length) % SECTIONS.length;
  else if (event.key === "Home") nextIndex = 0;
  else if (event.key === "End") nextIndex = SECTIONS.length - 1;
  else return;

  event.preventDefault();
  const next = SECTIONS[nextIndex];
  section.value = next.key;
  void nextTick(() => {
    document.querySelector<HTMLElement>(`[data-settings-tab="${next.key}"]`)?.focus();
  });
}

function onLauncherNotify(payload: { message: string; type: "ok" | "err" }) {
  showToast(payload.message, payload.type);
}

const failed = computed(() => statuses.value.filter((s) => !s.ok));

const actionFeatures = computed(() =>
  features.value.filter((f) => f.kind === "action" && f.enabled),
);

async function load() {
  const [configResult, catalogResult] = await Promise.allSettled([
    api.getConfig(),
    api.toolboxCatalog(),
  ]);

  if (configResult.status === "fulfilled") {
    const cfg = configResult.value;
    mainToggle.value = cfg.mainToggleHotkey || DEFAULTS.mainToggleHotkey;
    quickToggle.value = cfg.quickToggleHotkey || DEFAULTS.quickToggleHotkey;
    blacklistText.value = (cfg.clipboardBlacklist ?? []).join("\n");
    featureHotkeys.value = cfg.featureHotkeys ?? {};
  } else {
    mainToggle.value = DEFAULTS.mainToggleHotkey;
    quickToggle.value = DEFAULTS.quickToggleHotkey;
    featureHotkeys.value = {};
  }

  features.value = catalogResult.status === "fulfilled" ? catalogResult.value : [];
}

async function loadAutostart() {
  autostartLoading.value = true;
  autostartError.value = "";
  try {
    autostartEnabled.value = (await api.getAutostart()).enabled;
  } catch (e) {
    autostartError.value = String(e);
  } finally {
    autostartLoading.value = false;
  }
}

async function toggleAutostart() {
  if (autostartLoading.value || autostartSaving.value) return;

  autostartSaving.value = true;
  autostartError.value = "";
  try {
    const status = await api.setAutostart(!autostartEnabled.value);
    autostartEnabled.value = status.enabled;
    showToast(status.enabled ? "已开启开机自启" : "已关闭开机自启");
  } catch (e) {
    autostartError.value = String(e);
    showToast(autostartError.value, "err");
  } finally {
    autostartSaving.value = false;
  }
}

async function watchAutostart() {
  trackHostEvent(
    await listen<AutostartChangedPayload>(EVENTS.AUTOSTART_CHANGED, (event) => {
      autostartEnabled.value = event.payload.enabled;
      autostartError.value = "";
    }),
  );
}
const cacheHasCleanable = computed(() => (cacheStats.value?.cacheBytes ?? 0) > 0);

function cacheBusinessBytes(profile: WebViewCacheProfile): number {
  return Math.max(0, profile.totalBytes - profile.cacheBytes);
}

async function loadWebViewCache() {
  if (cacheLoading.value || cacheClearing.value) return;
  cacheLoading.value = true;
  cacheError.value = "";
  try {
    cacheStats.value = await api.getWebViewCacheStats();
  } catch (e) {
    cacheError.value = String(e);
  } finally {
    cacheLoading.value = false;
  }
}

async function clearWebViewCache(target: string) {
  if (cacheClearing.value) return;
  cacheClearing.value = target;
  cacheError.value = "";
  try {
    const result = await api.clearWebViewCache(target);
    cacheStats.value = result.stats;
    const freed = formatBytes(result.freedBytes);
    if (result.warning) {
      showToast(`已释放 ${freed}。${result.warning}`, "err");
    } else if (result.pending) {
      showToast(`已释放 ${freed}；部分文件将在下次启动继续清理`);
    } else if (result.failedProfiles.length) {
      showToast(`已释放 ${freed}；部分缓存仍被占用，请稍后重试`, "err");
    } else if (result.freedBytes === 0) {
      showToast("没有可清理的缓存");
    } else {
      showToast(`已释放 ${freed} WebView2 缓存`);
    }
  } catch (e) {
    cacheError.value = String(e);
    showToast(cacheError.value, "err");
  } finally {
    cacheClearing.value = "";
  }
}

watch(section, (next) => {
  if (next === "storage") void loadWebViewCache();
});

/**
 * 改一个功能的快捷键：**立即生效**，没有单独的保存按钮。
 *
 * 后端拒绝时（格式无效 / 被别的功能或插件占用）本地映射保持不变，
 * 输入框跟着回到旧值 —— 用户看到的始终是真正注册着的那一个。
 */
async function onFeatureHotkey(f: CatalogEntry, value: string) {
  try {
    statuses.value = await api.setFeatureHotkey(f.source, value || null);
    const next = { ...featureHotkeys.value };
    if (value) next[f.key] = value.toLowerCase();
    else delete next[f.key];
    featureHotkeys.value = next;
    showToast(value ? `${f.name}：${value}` : `已清除「${f.name}」的快捷键`);
  } catch (e) {
    showToast(String(e), "err");
  }
}

async function save() {
  if (!mainToggle.value || !quickToggle.value) {
    showToast("热键不能为空", "err");
    return;
  }
  saving.value = true;
  try {
    await api.setConfig({
      mainToggleHotkey: mainToggle.value,
      quickToggleHotkey: quickToggle.value,
    });
    statuses.value = await api.reloadHotkeys();
    const bad = statuses.value.filter((s) => !s.ok);
    if (bad.length === 0) {
      showToast("已保存，全部热键注册成功");
    } else {
      showToast(`已保存，但 ${bad.length} 个热键注册失败，见下方列表`, "err");
    }
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    saving.value = false;
  }
}

/** 文本框 → 进程名数组：一行一个，去掉空行（后端还会 trim + 去重兜一遍） */
function parseBlacklist(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

/**
 * 保存剪贴板黑名单。
 *
 * 保存后调 `reloadHotkeys()` —— 这就是设置页既有的「应用」动作：宿主在那条命令里
 * 顺带同步一次剪贴板监听（黑名单变了才重启监听线程），所以**不需要重启宿主**。
 * `setConfig` 是部分更新，只传黑名单本身，热键与市场源不受影响。
 */
async function saveClipboard() {
  savingClipboard.value = true;
  try {
    const cfg = await api.setConfig({ clipboardBlacklist: parseBlacklist(blacklistText.value) });
    // 回填清洗后的结果（trim / 去重都在后端做），让用户看到真正生效的那份
    blacklistText.value = (cfg.clipboardBlacklist ?? []).join("\n");
    await api.reloadHotkeys();
    showToast(
      cfg.clipboardBlacklist.length
        ? `已保存 ${cfg.clipboardBlacklist.length} 个来源进程，立即生效`
        : "已保存：黑名单为空，不按来源进程过滤",
    );
  } catch (e) {
    showToast(String(e), "err");
  } finally {
    savingClipboard.value = false;
  }
}

function resetDefaults() {
  mainToggle.value = DEFAULTS.mainToggleHotkey;
  quickToggle.value = DEFAULTS.quickToggleHotkey;
  showToast("已恢复默认值，点「保存并应用」生效");
}

onMounted(() => {
  void load();
  void loadAutostart();
  void watchAutostart();
});
</script>

<template>
  <div class="view">
    <header class="view-head">
      <div class="view-heading">
        <h1 class="view-title">{{ activeSection.title }}</h1>
        <p class="view-sub">{{ activeSection.description }}</p>
      </div>
    </header>

    <nav class="settings-tabs" role="tablist" aria-label="设置分区">
      <button
        v-for="(s, index) in SECTIONS"
        :key="s.key"
        class="settings-tab"
        :class="{ active: section === s.key }"
        type="button"
        role="tab"
        :id="`settings-tab-${s.key}`"
        :data-settings-tab="s.key"
        :aria-selected="section === s.key"
        :aria-controls="`settings-panel-${s.key}`"
        :tabindex="section === s.key ? 0 : -1"
        @click="section = s.key"
        @keydown="moveSection($event, index)"
      >
        <span class="settings-tab-ico" aria-hidden="true">{{ s.icon }}</span>
        <span>{{ s.label }}</span>
      </button>
    </nav>

    <div class="settings-content">
      <section
        class="pane"
        role="tabpanel"
        :id="`settings-panel-${section}`"
        :aria-labelledby="`settings-tab-${section}`"
      >
        <div class="pane-body">
          <Transition name="settings-tab" mode="out-in">
            <div :key="section" class="pane-inner settings-inner">
              <!-- ---------- 全局热键 ---------- -->
              <template v-if="section === 'hotkeys'">
                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe765;</span>全局热键</h2>
                  <HotkeyInput
                    v-model="mainToggle"
                    label="主窗口显隐"
                    hint="显示 / 隐藏 Kitova 主面板"
                  />
                  <HotkeyInput
                    v-model="quickToggle"
                    label="输入面板"
                    hint="从任意应用快速唤起输入面板"
                  />
                  <p class="tips">
                    点击输入框后直接按组合键，Backspace 清除。热键冲突会在保存时提示。
                  </p>
                  <div class="row-actions">
                    <button class="btn" :disabled="saving" @click="save">
                      {{ saving ? "保存中…" : "保存并应用" }}
                    </button>
                    <button class="btn ghost" @click="resetDefaults">恢复默认</button>
                  </div>
                </div>

                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe765;</span>功能快捷键</h2>
                  <p class="tips">为动作类功能设置全局键，按键即执行；冲突组合无法保存。</p>
                  <HotkeyInput
                    v-for="f in actionFeatures"
                    :key="f.key"
                    :model-value="featureHotkeys[f.key] || ''"
                    :label="f.name"
                    @update:model-value="(v: string) => onFeatureHotkey(f, v)"
                  />
                  <p v-if="!actionFeatures.length" class="tips muted">
                    没有可配快捷键的动作：插件还没加载，或动作都被停用了。
                  </p>
                </div>

                <div v-if="statuses.length" class="card block">
                  <h2 class="block-title">
                    热键注册状态
                    <span v-if="failed.length" class="tag warn">{{ failed.length }} 项失败</span>
                    <span v-else class="tag ok">全部正常</span>
                  </h2>
                  <div class="status-list">
                    <div v-for="s in statuses" :key="s.name + s.hotkey" class="status-row">
                      <span class="dot" :class="s.ok ? 'ok' : 'err'" />
                      <span class="st-name">{{ s.name }}</span>
                      <span class="st-key">{{ s.hotkey }}</span>
                      <span v-if="!s.ok" class="st-reason">{{ s.reason }}</span>
                    </div>
                  </div>
                </div>
              </template>

              <!-- ---------- 启动与驻留 ---------- -->
              <template v-else-if="section === 'startup'">
                <div class="card block">
                  <div class="autostart-row">
                    <div class="autostart-copy">
                      <h2 class="block-title">
                        <span class="block-ico">&#xe7e8;</span>开机自动启动
                      </h2>
                      <p>
                        登录 Windows
                        后在托盘中静默启动，不打断当前工作。需要时可从托盘或全局热键唤出。
                      </p>
                    </div>
                    <button
                      class="switch"
                      type="button"
                      role="switch"
                      :aria-checked="autostartEnabled"
                      :aria-label="autostartEnabled ? '关闭开机自启' : '开启开机自启'"
                      :disabled="autostartLoading || autostartSaving"
                      @click="toggleAutostart"
                    >
                      <span class="switch-track" aria-hidden="true">
                        <span class="switch-thumb" />
                      </span>
                      <span>
                        {{
                          autostartLoading
                            ? "读取中…"
                            : autostartSaving
                              ? "应用中…"
                              : autostartEnabled
                                ? "已开启"
                                : "已关闭"
                        }}
                      </span>
                    </button>
                  </div>
                  <div class="autostart-status" aria-live="polite">
                    <span
                      class="dot"
                      :class="autostartError ? 'err' : autostartEnabled ? 'ok' : ''"
                    />
                    <span v-if="autostartError">{{ autostartError }}</span>
                    <span v-else-if="autostartLoading">正在读取系统启动项…</span>
                    <span v-else-if="autostartEnabled">
                      已写入当前 Windows 用户的启动项，下次登录后自动运行。
                    </span>
                    <span v-else>不会随 Windows 登录自动运行。</span>
                  </div>
                </div>

                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe7f4;</span>托盘常驻</h2>
                  <p class="tips">
                    Kitova 关闭主窗口后会继续驻留托盘，剪贴板历史、全局热键与计时器保持工作。
                    要完全退出，请使用托盘菜单中的「退出 Kitova」。
                  </p>
                </div>
              </template>

              <!-- ---------- 启动器应用 ---------- -->
              <template v-else-if="section === 'launcher'">
                <LauncherAppsSettings @notify="onLauncherNotify" />
              </template>

              <!-- ---------- 存储与缓存 ---------- -->
              <template v-else-if="section === 'storage'">
                <div class="card block">
                  <div class="cache-head">
                    <div>
                      <h2 class="block-title">
                        <span class="block-ico">&#xe7f4;</span>WebView2 缓存
                      </h2>
                      <p>统计主界面与每个插件窗口独立的 WebView2 数据目录。</p>
                    </div>
                    <button
                      class="btn ghost sm"
                      type="button"
                      :disabled="cacheLoading || Boolean(cacheClearing)"
                      @click="loadWebViewCache"
                    >
                      {{ cacheLoading ? "扫描中…" : "重新扫描" }}
                    </button>
                  </div>

                  <div v-if="cacheError" class="cache-error" role="alert">{{ cacheError }}</div>

                  <div v-if="cacheLoading && !cacheStats" class="cache-loading" aria-live="polite">
                    <span class="cache-spinner" aria-hidden="true" />
                    <span>正在统计 WebView2 配置与缓存体积…</span>
                  </div>

                  <template v-else-if="cacheStats">
                    <div class="cache-summary" aria-live="polite">
                      <div class="cache-metric">
                        <span>总占用</span>
                        <strong>{{ formatBytes(cacheStats.totalBytes) }}</strong>
                      </div>
                      <div class="cache-metric accent">
                        <span>可清理缓存</span>
                        <strong>{{ formatBytes(cacheStats.cacheBytes) }}</strong>
                      </div>
                      <div class="cache-metric">
                        <span>WebView2 配置</span>
                        <strong>{{ cacheStats.profiles.length }} 个</strong>
                      </div>
                    </div>

                    <div v-if="cacheStats.pendingCleanup" class="cache-pending" role="status">
                      有部分缓存文件被运行中的 WebView2 占用，将在下次启动时继续清理。
                    </div>

                    <div v-if="cacheStats.profiles.length" class="cache-profile-list">
                      <div
                        v-for="profile in cacheStats.profiles"
                        :key="profile.key"
                        class="cache-profile-row"
                      >
                        <div class="cache-profile-copy">
                          <div class="cache-profile-title">
                            <strong>{{ profile.name }}</strong>
                            <span class="tag">{{
                              profile.kind === "main" ? "主界面" : "插件"
                            }}</span>
                            <span v-if="profile.inUse" class="tag">使用中</span>
                            <span v-if="!profile.installed" class="tag warn">残留</span>
                          </div>
                          <div class="cache-profile-meta">
                            <span>总占用 {{ formatBytes(profile.totalBytes) }}</span>
                            <span>可清理 {{ formatBytes(profile.cacheBytes) }}</span>
                            <span>业务数据 {{ formatBytes(cacheBusinessBytes(profile)) }}</span>
                          </div>
                        </div>
                        <button
                          class="btn ghost sm"
                          type="button"
                          :aria-label="`清理 ${profile.name} 的 WebView2 缓存`"
                          :disabled="
                            Boolean(cacheClearing) || cacheLoading || profile.cacheBytes === 0
                          "
                          @click="clearWebViewCache(profile.key)"
                        >
                          {{
                            cacheClearing === profile.key
                              ? "清理中…"
                              : profile.cacheBytes === 0
                                ? "已清理"
                                : "清理缓存"
                          }}
                        </button>
                      </div>
                    </div>
                    <div v-else class="cache-empty">尚未发现 WebView2 配置。</div>

                    <div class="row-actions">
                      <button
                        class="btn"
                        type="button"
                        :disabled="Boolean(cacheClearing) || cacheLoading || !cacheHasCleanable"
                        @click="clearWebViewCache('all')"
                      >
                        {{ cacheClearing === "all" ? "清理中…" : "清理全部缓存" }}
                      </button>
                    </div>
                  </template>
                </div>

                <div class="card block">
                  <h2 class="block-title">清理范围</h2>
                  <p class="tips">
                    清理 HTTP 磁盘缓存、Code Cache、GPU 缓存、CacheStorage、Service Worker 与
                    Chromium 组件缓存。localStorage、IndexedDB、Cookie、插件业务数据和 Kitova
                    设置不会被删除。
                  </p>
                  <p class="tips muted">
                    清理后首次打开页面或插件可能稍慢，这是 WebView2 重新生成缓存的正常过程。
                    被文件锁阻止的残留会自动排入下次启动继续处理。
                  </p>
                </div>
              </template>

              <!-- ---------- 剪贴板 ---------- -->
              <template v-else-if="section === 'clipboard'">
                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe14f;</span>来源进程黑名单</h2>
                  <textarea
                    v-model="blacklistText"
                    class="input blacklist-input"
                    spellcheck="false"
                    placeholder="keepass.exe&#10;1password.exe"
                  ></textarea>
                  <p class="tips">
                    一行一个进程名（例如
                    <code>keepass.exe</code>）。命中黑名单的进程复制的内容不会记入历史。
                    进程名不区分大小写，<code>.exe</code> 可省略；留空表示不过滤。
                  </p>
                  <p class="tips muted">
                    在这里查询不到进程名？任务管理器的「详细信息」页里可以看到。
                  </p>
                  <div class="row-actions">
                    <button class="btn" :disabled="savingClipboard" @click="saveClipboard">
                      {{ savingClipboard ? "保存中…" : "保存并应用" }}
                    </button>
                  </div>
                </div>
              </template>

              <!-- ---------- 插件目录 ---------- -->
              <template v-else-if="section === 'plugins'">
                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe8b7;</span>插件目录</h2>
                  <p class="tips">插件目录中的改动会自动刷新，无需重启。</p>
                  <div class="row-actions">
                    <button class="btn" @click="api.openPluginsDir()">打开插件目录</button>
                  </div>
                </div>

                <div class="card block">
                  <h2 class="block-title">安装与管理</h2>
                  <p class="tips">
                    已安装插件的启用 / 授权 / 撤销在「插件」页操作；
                    从清单源安装新插件在「插件市场」页操作。
                  </p>
                </div>
              </template>

              <!-- ---------- 外观主题 ---------- -->
              <template v-else-if="section === 'appearance'">
                <p class="sr-only" aria-live="polite">
                  当前外观：{{ themeLabel }}，{{ skinLabel }}，独立窗口底面{{
                    standaloneBackdrop ? "已开启" : "已关闭"
                  }}，不透明度 {{ standaloneOpacity }}%，{{ fontLabel }}号字，{{ densityLabel }}密度
                </p>

                <div class="appearance-layout">
                  <section
                    class="appearance-options card"
                    aria-labelledby="appearance-settings-title"
                  >
                    <header class="appearance-heading">
                      <div>
                        <h2 class="block-title" id="appearance-settings-title">显示设置</h2>
                        <p class="appearance-sub">主题、字号和密度可以独立组合。</p>
                      </div>
                      <span class="save-state"><span class="dot ok" />自动保存</span>
                    </header>

                    <div class="setting-section">
                      <div class="setting-copy">
                        <h3>主题</h3>
                        <p>跟随系统会使用 Windows 当前的深浅色外观。</p>
                      </div>
                      <div class="theme-options" role="group" aria-label="界面主题">
                        <button
                          v-for="t in THEMES"
                          :key="t.key"
                          class="theme-option"
                          :class="{ active: mode === t.key }"
                          type="button"
                          :aria-pressed="mode === t.key"
                          @click="setMode(t.key)"
                        >
                          <span
                            class="theme-preview"
                            :class="`theme-preview-${t.key}`"
                            aria-hidden="true"
                          >
                            <span class="theme-preview-chrome" />
                            <span class="theme-preview-body">
                              <i />
                              <i />
                              <i />
                            </span>
                          </span>
                          <span class="theme-option-line">
                            <span class="theme-label">{{ t.label }}</span>
                            <span v-if="mode === t.key" class="selected-mark">已选</span>
                          </span>
                          <span class="theme-hint">{{ t.hint }}</span>
                        </button>
                      </div>
                    </div>

                    <div class="setting-section">
                      <div class="setting-copy">
                        <h3>皮肤</h3>
                        <p>在当前深浅主题上叠加材质；自定义 JSON 主题导入后立即生效。</p>
                      </div>
                      <div class="skin-options" role="group" aria-label="界面皮肤">
                        <button
                          v-for="s in SKINS"
                          :key="s.key"
                          class="skin-option"
                          :class="{ active: skin === s.key }"
                          type="button"
                          :aria-pressed="skin === s.key"
                          @click="setSkin(s.key)"
                        >
                          <span
                            class="skin-swatch"
                            :class="`skin-swatch-${s.key}`"
                            aria-hidden="true"
                          >
                            <span class="skin-swatch-ico">{{ s.icon }}</span>
                          </span>
                          <span class="skin-option-line">
                            <strong>{{ s.label }}</strong>
                            <span v-if="skin === s.key" class="selected-mark">已选</span>
                          </span>
                          <small>{{ s.hint }}</small>
                        </button>
                        <div
                          v-for="t in customThemes"
                          :key="t.id"
                          class="skin-option"
                          :class="{ active: skin === t.id }"
                          role="button"
                          tabindex="0"
                          :aria-pressed="skin === t.id"
                          @click="setSkin(t.id)"
                          @keydown.enter.prevent="setSkin(t.id)"
                          @keydown.space.prevent="setSkin(t.id)"
                        >
                          <span class="skin-swatch skin-swatch-custom" aria-hidden="true">
                            <span class="skin-swatch-ico">&#xe790;</span>
                          </span>
                          <span class="skin-option-line">
                            <strong>{{ t.name }}</strong>
                            <span v-if="skin === t.id" class="selected-mark">已选</span>
                          </span>
                          <small>自定义 · {{ t.id }}</small>
                          <button
                            class="skin-delete"
                            type="button"
                            title="删除这个自定义主题"
                            @click.stop="deleteCustomSkin(t.id)"
                          >
                            ×
                          </button>
                        </div>
                      </div>
                      <div class="skin-import">
                        <label class="btn ghost sm">
                          导入主题 JSON
                          <input
                            type="file"
                            accept=".json,application/json"
                            hidden
                            @change="onImportTheme"
                          />
                        </label>
                        <span class="skin-import-tip">
                          格式：schemaVersion=1、id、name、tokens / light / dark（--kt-* 变量）
                        </span>
                      </div>
                    </div>

                    <div class="setting-section">
                      <div class="setting-copy">
                        <h3>独立透明窗口</h3>
                        <p>
                          控制快捷面板、剪贴板历史、系统信息等独立透明窗口的皮肤底面与不透明度。
                        </p>
                      </div>
                      <div class="standalone-controls">
                        <div class="standalone-row">
                          <div class="standalone-copy">
                            <strong>皮肤底面</strong>
                            <small
                              >为亚克力、液态玻璃等皮肤铺设底面与光感层；关闭后直接透出桌面。</small
                            >
                          </div>
                          <button
                            class="switch"
                            type="button"
                            role="switch"
                            :aria-checked="standaloneBackdrop"
                            :aria-label="
                              standaloneBackdrop ? '关闭独立窗口皮肤底面' : '开启独立窗口皮肤底面'
                            "
                            @click="setStandaloneBackdrop(!standaloneBackdrop)"
                          >
                            <span class="switch-track" aria-hidden="true">
                              <span class="switch-thumb" />
                            </span>
                            <span>{{ standaloneBackdrop ? "已开启" : "已关闭" }}</span>
                          </button>
                        </div>

                        <div class="standalone-opacity-row">
                          <div class="opacity-head">
                            <strong>底面不透明度</strong>
                            <div class="opacity-actions">
                              <button
                                v-for="preset in OPACITY_PRESETS"
                                :key="preset"
                                class="opacity-preset"
                                :class="{ active: standaloneOpacity === preset }"
                                type="button"
                                @click="setStandaloneOpacity(preset)"
                              >
                                {{ preset }}%
                              </button>
                              <span class="opacity-value">{{ standaloneOpacity }}%</span>
                            </div>
                          </div>
                          <input
                            class="opacity-slider"
                            type="range"
                            :min="STANDALONE_OPACITY_MIN"
                            :max="STANDALONE_OPACITY_MAX"
                            step="1"
                            :value="standaloneOpacity"
                            aria-label="独立透明窗口不透明度"
                            @input="onStandaloneOpacityInput"
                          />
                        </div>
                      </div>
                    </div>

                    <div class="setting-section">
                      <div class="setting-copy">
                        <h3>界面字号</h3>
                        <p>只放大文字与图标，不改变窗口的间距结构。</p>
                      </div>
                      <div class="segmented-control" role="group" aria-label="界面字号">
                        <button
                          v-for="f in FONT_SCALES"
                          :key="f.key"
                          class="segment-option"
                          :class="{ active: scale === f.key }"
                          type="button"
                          :aria-pressed="scale === f.key"
                          @click="setScale(f.key)"
                        >
                          <span class="scale-ico" :style="{ fontSize: f.preview }">A</span>
                          <span>
                            <strong>{{ f.label }}</strong>
                            <small>{{ f.hint }}</small>
                          </span>
                        </button>
                      </div>
                    </div>

                    <div class="setting-section">
                      <div class="setting-copy">
                        <h3>界面密度</h3>
                        <p>调整行高与内边距，决定同样窗口里能看到多少内容。</p>
                      </div>
                      <div
                        class="segmented-control density-segments"
                        role="group"
                        aria-label="界面密度"
                      >
                        <button
                          v-for="d in DENSITIES"
                          :key="d.key"
                          class="segment-option"
                          :class="{ active: density === d.key }"
                          type="button"
                          :aria-pressed="density === d.key"
                          @click="setDensity(d.key)"
                        >
                          <span class="density-ico" :class="d.key" aria-hidden="true">
                            <i v-for="n in d.lines" :key="n" />
                          </span>
                          <span>
                            <strong>{{ d.label }}</strong>
                            <small>{{ d.hint }}</small>
                          </span>
                        </button>
                      </div>
                    </div>

                    <footer class="appearance-actions">
                      <button class="btn ghost" type="button" @click="resetAppearance">
                        恢复默认外观
                      </button>
                      <span>这些偏好只保存在本机。</span>
                    </footer>
                  </section>

                  <aside class="appearance-preview" aria-labelledby="appearance-preview-title">
                    <header class="preview-heading">
                      <div>
                        <h2 class="preview-title" id="appearance-preview-title">实时预览</h2>
                        <p>
                          {{ themeLabel }} · {{ skinLabel }} · {{ fontLabel }}号字 ·
                          {{ densityLabel }}
                        </p>
                      </div>
                      <span class="preview-live">即时</span>
                    </header>

                    <div class="preview-window" data-ui>
                      <div class="preview-titlebar">
                        <span class="preview-brand-mark">W</span>
                        <strong>Kitova</strong>
                        <span class="preview-title-scope">工具箱</span>
                        <span class="preview-controls" aria-hidden="true">− □ ×</span>
                      </div>
                      <div class="preview-shell">
                        <nav class="preview-nav" aria-label="预览导航">
                          <span class="active">工作台</span>
                          <span>工具库</span>
                          <span>插件</span>
                          <span>设置</span>
                        </nav>
                        <div class="preview-content">
                          <div class="preview-page-title">工作台</div>
                          <div class="preview-command">
                            <span>搜索工具</span>
                            <span class="preview-key">Ctrl K</span>
                          </div>
                          <div class="preview-tool-row">
                            <span class="preview-tool-dot" />
                            <span>
                              <strong>置顶窗口</strong>
                              <small>系统工具 · 已就绪</small>
                            </span>
                            <span class="preview-action">运行</span>
                          </div>
                          <div class="preview-tool-row">
                            <span class="preview-tool-dot" />
                            <span>
                              <strong>剪贴板历史</strong>
                              <small>最近复制的内容</small>
                            </span>
                            <span class="preview-action">打开</span>
                          </div>
                        </div>
                      </div>
                    </div>

                    <div class="preview-floating-card" aria-label="独立透明窗口预览">
                      <div class="preview-floating-head">
                        <strong>独立透明窗口</strong>
                        <span
                          >{{ standaloneBackdrop ? "有底面" : "纯透出" }} ·
                          {{ standaloneOpacity }}%</span
                        >
                      </div>
                      <div class="preview-wallpaper">
                        <div
                          class="preview-floating-panel"
                          :data-backdrop="standaloneBackdrop ? 'on' : 'off'"
                          :style="{ '--preview-opacity': standaloneOpacity / 100 }"
                        >
                          <div class="preview-floating-search">
                            <span class="preview-floating-dot" />
                            <span>搜索应用或工具…</span>
                          </div>
                          <div class="preview-floating-tiles">
                            <span />
                            <span />
                            <span />
                            <span />
                          </div>
                        </div>
                      </div>
                    </div>

                    <p class="preview-note">
                      外观设置只作用于 Kitova 宿主窗口。插件窗口使用插件自身的样式。
                    </p>
                  </aside>
                </div>
              </template>

              <!-- ---------- 更新 ---------- -->
              <template v-else-if="section === 'updates'">
                <UpdateSettings :current-version="APP_VERSION" />
              </template>

              <!-- ---------- 关于 ---------- -->
              <template v-else>
                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe946;</span>关于 Kitova</h2>
                  <div class="about-row">
                    <span class="about-k">版本</span>
                    <span class="about-v">v{{ APP_VERSION }}</span>
                  </div>
                  <div class="about-row">
                    <span class="about-k">技术栈</span>
                    <span class="about-v">Rust 宿主 + Vue 3 壳 + Web 插件</span>
                  </div>
                  <div class="about-row">
                    <span class="about-k">定位</span>
                    <span class="about-v">可自定义的工具箱，而非「用完即走」的命令面板</span>
                  </div>
                </div>

                <div class="card block">
                  <h2 class="block-title"><span class="block-ico">&#xe8a5;</span>文档</h2>
                  <p class="tips muted">
                    仓库
                    <code>docs/</code>
                    目录：<code>modules/</code>（功能模块）、<code>DEVELOPMENT.md</code>（状态与待办）、<code>ARCHITECTURE.md</code>（架构）、<code>UI.md</code>（界面约定与设计令牌）、<code>GETTING_STARTED.md</code>（快速上手）。
                  </p>
                </div>
              </template>
            </div>
          </Transition>
        </div>
      </section>
    </div>

    <transition name="fade">
      <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
.settings-inner {
  max-width: none;
}
.settings-inner > .card {
  max-width: 680px;
}

.settings-tabs {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 8px var(--kt-space-5);
  overflow-x: auto;
  border-bottom: 1px solid var(--kt-border);
}
.settings-tab {
  position: relative;
  min-height: 32px;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  white-space: nowrap;
  transition:
    background var(--kt-dur-fast) linear,
    color var(--kt-dur-fast) linear;
}
.settings-tab:hover {
  color: var(--kt-text);
  background: var(--kt-surface-2);
}
.settings-tab.active {
  color: var(--kt-text);
  background: var(--kt-surface-2);
  font-weight: 600;
}
.settings-tab::after {
  content: "";
  position: absolute;
  right: 9px;
  bottom: -8px;
  left: 9px;
  height: 2px;
  background: var(--kt-accent);
  opacity: 0;
  transform: scaleX(0);
  transform-origin: center;
  transition:
    opacity var(--kt-dur-fast) linear,
    transform var(--kt-dur-fast) linear;
}
.settings-tab.active::after {
  opacity: 1;
  transform: scaleX(1);
}
.settings-tab-ico {
  color: currentColor;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
}
.settings-content {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.settings-tab-enter-active {
  transition:
    opacity 140ms linear,
    transform 140ms linear;
}
.settings-tab-leave-active {
  transition: opacity 80ms linear;
}
.settings-tab-enter-from {
  opacity: 0;
  transform: translateY(4px);
}
.settings-tab-leave-to {
  opacity: 0;
}

/* 卡片之间 24px：比卡片内部的 16/20px 大一级，形成层级而不是割裂 */
.block {
  margin-bottom: var(--kt-space-6);
}
.block:last-child {
  margin-bottom: 0;
}
.block-title {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  /* 与下方内容 16px、与卡片上沿 20px（.card 的内边距）—— 上下留白对称 */
  margin-bottom: var(--kt-space-4);
  font-size: var(--kt-fs-lg);
  font-weight: 700;
}
/* 标题前的小图标：走图标字体，与文字同色（标题已定字重，图标不必再加重） */
.block-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
  color: var(--kt-text-dim);
}

.tips {
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
  line-height: 1.7;
  margin: var(--kt-space-3) 0;
}
.tips.muted {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

/* 操作行：与上方内容拉开一级（20px），不要和输入组糊在一起 */
.row-actions {
  display: flex;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-5);
}
.card > .row-actions:first-child {
  margin-top: 0;
}

/* ---------- 存储与缓存 ---------- */
.cache-head {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-4);
  justify-content: space-between;
}
.cache-head .block-title {
  margin-bottom: var(--kt-space-1);
}
.cache-head p {
  margin: 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
}
.cache-head > div {
  min-width: 0;
}
.cache-error {
  margin-top: var(--kt-space-4);
  padding: var(--kt-space-3);
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}
.cache-loading {
  min-height: 96px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-4);
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}
.cache-spinner {
  width: 16px;
  height: 16px;
  flex: 0 0 16px;
  border: 2px solid var(--kt-border-strong);
  border-top-color: var(--kt-accent);
  border-radius: var(--kt-radius-full);
  animation: cache-spin 700ms linear infinite;
}
@keyframes cache-spin {
  to {
    transform: rotate(360deg);
  }
}
.cache-summary {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 1px;
  overflow: hidden;
  margin-top: var(--kt-space-4);
  background: var(--kt-border);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.cache-metric {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: var(--kt-space-3) var(--kt-space-4);
  background: var(--kt-surface-2);
}
.cache-metric span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.cache-metric strong {
  font-size: var(--kt-fs-lg);
  font-weight: 700;
  line-height: 1.2;
}
.cache-metric.accent strong {
  color: var(--kt-accent);
}
.cache-pending {
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-3);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}
.cache-profile-list {
  margin-top: var(--kt-space-4);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.cache-profile-row {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-4);
  padding: var(--kt-space-3) var(--kt-space-4);
}
.cache-profile-row + .cache-profile-row {
  border-top: 1px solid var(--kt-border);
}
.cache-profile-copy {
  flex: 1;
  min-width: 0;
}
.cache-profile-title {
  min-width: 0;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.cache-profile-title strong {
  min-width: 0;
  overflow: hidden;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cache-profile-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
  margin-top: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}
.cache-empty {
  margin-top: var(--kt-space-4);
  padding: var(--kt-space-5);
  color: var(--kt-text-muted);
  text-align: center;
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

/* ---------- 启动与驻留 ---------- */
.autostart-row {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-5);
}
.autostart-copy {
  flex: 1;
  min-width: 0;
}
.autostart-copy .block-title {
  margin-bottom: var(--kt-space-2);
}
.autostart-copy p {
  margin: 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  line-height: 1.65;
}

.switch {
  flex: 0 0 auto;
  min-width: 104px;
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  gap: var(--kt-space-2);
  padding: 4px 0;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}
.switch:hover {
  color: var(--kt-text);
}
.switch:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 3px;
  border-radius: var(--kt-radius-xs);
}
.switch:disabled {
  cursor: wait;
  opacity: 0.68;
}
.switch-track {
  position: relative;
  width: 36px;
  height: 20px;
  flex: 0 0 36px;
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-full);
  background: var(--kt-surface-2);
  transition:
    background var(--kt-dur-fast) linear,
    border-color var(--kt-dur-fast) linear;
}
.switch-thumb {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 12px;
  height: 12px;
  border-radius: var(--kt-radius-full);
  background: var(--kt-text-muted);
  transition:
    background var(--kt-dur-fast) linear,
    transform var(--kt-dur-fast) var(--kt-ease);
}
.switch[aria-checked="true"] {
  color: var(--kt-text);
}
.switch[aria-checked="true"] .switch-track {
  border-color: var(--kt-accent);
  background: var(--kt-accent);
}
.switch[aria-checked="true"] .switch-thumb {
  background: var(--kt-surface);
  transform: translateX(16px);
}
.autostart-status {
  min-height: 32px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-4);
  padding: 0 var(--kt-space-3);
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-sm);
}

/* 黑名单是多行文本：沿用 .input 的外观，只放开高度与等宽字体
   （进程名要能一眼比对，等宽字体比比例字体好认） */
.blacklist-input {
  width: 100%;
  height: auto;
  min-height: 112px;
  padding: var(--kt-space-2) var(--kt-space-3);
  font-family: var(--kt-font-mono);
  line-height: 1.7;
  resize: vertical;
}

/* ---------- 热键状态 ---------- */
.status-list {
  display: flex;
  flex-direction: column;
}
.status-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 9px 0;
  font-size: var(--kt-fs-sm);
  border-bottom: 1px solid var(--kt-border);
}
.status-row:last-child {
  border-bottom: 0;
  padding-bottom: 0;
}
.st-name {
  flex: 1;
  min-width: 0;
  color: var(--kt-text);
}
.st-key {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  color: var(--kt-accent);
}
.st-reason {
  color: var(--kt-danger);
  font-size: var(--kt-fs-xs);
}

/* ---------- 外观主题 ---------- */
.appearance-layout {
  width: 100%;
  max-width: none;
  display: grid;
  grid-template-columns: minmax(390px, 1fr) 264px;
  align-items: start;
  gap: var(--kt-space-4);
}

.appearance-options {
  overflow: hidden;
  padding: 0;
}

.appearance-heading {
  min-height: 76px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-4);
  padding: var(--kt-space-4) var(--kt-space-5);
  border-bottom: 1px solid var(--kt-border);
}
.appearance-heading .block-title {
  margin: 0;
}
.appearance-sub {
  margin: 4px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}
.save-state {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.setting-section {
  padding: var(--kt-space-4) var(--kt-space-5);
}
.setting-section + .setting-section {
  border-top: 1px solid var(--kt-border);
}
.setting-copy {
  margin-bottom: var(--kt-space-3);
}
.setting-copy h3 {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 600;
  line-height: 1.35;
}
.setting-copy p {
  margin: 4px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.skin-options {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 10px;
}
.skin-option {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px;
  text-align: left;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  transition:
    border-color var(--kt-dur-fast) linear,
    box-shadow var(--kt-dur-fast) linear;
}
.skin-option:hover {
  border-color: var(--kt-border-strong);
}
.skin-option.active {
  border-color: var(--kt-accent);
  box-shadow: 0 0 0 1px var(--kt-accent);
}
.skin-option:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.skin-swatch {
  height: 52px;
  display: grid;
  place-items: center;
  border-radius: var(--kt-radius-sm);
  border: 1px solid var(--kt-border);
  overflow: hidden;
}
.skin-swatch-ico {
  font-family: var(--kt-font-icon);
  font-size: 1.5rem;
  line-height: 1;
}
.skin-swatch-default {
  color: #1b6c80;
  background: linear-gradient(135deg, #f4f7f9, #dce5e9);
}
.skin-swatch-acrylic {
  color: #2673c9;
  background:
    radial-gradient(circle at 20% 20%, rgba(255, 255, 255, 0.9), transparent 55%),
    linear-gradient(135deg, rgba(136, 190, 255, 0.65), rgba(160, 230, 228, 0.55));
}
.skin-swatch-liquid-glass {
  color: #ffffff;
  background:
    radial-gradient(circle at 22% 18%, rgba(255, 255, 255, 0.85), transparent 48%),
    linear-gradient(135deg, #6bb5ff 0%, #9fd8ff 46%, #b6b8ff 100%);
  box-shadow:
    inset 0 1px 0 rgba(255, 255, 255, 0.85),
    inset 0 -1px 0 rgba(15, 23, 42, 0.08);
}
.skin-swatch-custom {
  color: var(--kt-accent);
  background: linear-gradient(135deg, var(--kt-accent-soft), var(--kt-surface-2));
}
.skin-option-line {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: var(--kt-fs-sm);
}
.skin-option small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}
.skin-delete {
  position: absolute;
  top: 4px;
  right: 4px;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  cursor: pointer;
  line-height: 1;
}
.skin-delete:hover {
  color: var(--kt-danger);
}
.skin-import {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 10px;
}
.skin-import-tip {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
}

.standalone-controls {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.standalone-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-4);
  padding: 10px 12px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.standalone-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.standalone-copy strong {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}
.standalone-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}
.standalone-opacity-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.opacity-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
}
.opacity-head strong {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}
.opacity-actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.opacity-preset {
  padding: 2px 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}
.opacity-preset:hover {
  color: var(--kt-text);
  border-color: var(--kt-border-strong);
}
.opacity-preset.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}
.opacity-value {
  min-width: 40px;
  text-align: right;
  color: var(--kt-text);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
.opacity-slider {
  width: 100%;
  accent-color: var(--kt-accent);
  cursor: pointer;
}

.theme-options {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-2);
}
.theme-option {
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 7px;
  padding: 9px;
  color: var(--kt-text);
  text-align: left;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  transition:
    border-color var(--kt-dur-fast) var(--kt-ease),
    background var(--kt-dur-fast) var(--kt-ease);
}
.theme-option:hover {
  border-color: var(--kt-border-strong);
  background: var(--kt-surface-hover);
}
.theme-option.active {
  border-color: var(--kt-accent);
  background: var(--kt-accent-soft);
}
.theme-option:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.theme-preview {
  --preview-bg: #f3f6f6;
  --preview-surface: #ffffff;
  --preview-border: #dce2e4;
  --preview-ink: #677176;
  position: relative;
  height: 48px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px;
  background: var(--preview-bg);
  border: 1px solid var(--preview-border);
  border-radius: 5px;
}
.theme-preview-dark {
  --preview-bg: #111415;
  --preview-surface: #1b1f21;
  --preview-border: #343b3e;
  --preview-ink: #bac1c3;
}
.theme-preview-system::after {
  content: "";
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  width: 50%;
  background: #111415;
}
.theme-preview-chrome,
.theme-preview-body {
  position: relative;
  z-index: 1;
}
.theme-preview-chrome {
  height: 5px;
  border-radius: 2px;
  background: var(--preview-ink);
  opacity: 0.58;
}
.theme-preview-body {
  flex: 1;
  display: grid;
  grid-template-columns: 18px 1fr;
  gap: 4px;
}
.theme-preview-body i {
  min-width: 0;
  border-radius: 2px;
  background: var(--preview-surface);
}
.theme-preview-body i:first-child {
  border: 1px solid var(--preview-border);
}
.theme-preview-body i:nth-child(2) {
  border: 1px solid var(--preview-border);
}
.theme-preview-body i:nth-child(3) {
  display: none;
}
.theme-option-line {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 5px;
}
.theme-label {
  min-width: 0;
  overflow: hidden;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.selected-mark {
  margin-left: auto;
  color: var(--kt-accent);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.theme-hint {
  display: -webkit-box;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
}

.segmented-control {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 4px;
  padding: 4px;
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-md);
}
.density-segments {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.segment-option {
  min-width: 0;
  min-height: 50px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 9px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}
.segment-option:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}
.segment-option.active {
  color: var(--kt-text);
  background: var(--kt-surface);
  border-color: var(--kt-border);
}
.segment-option strong,
.segment-option small {
  display: block;
}
.segment-option strong {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  line-height: 1.35;
}
.segment-option small {
  margin-top: 1px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.scale-ico {
  width: 22px;
  flex: 0 0 22px;
  color: currentColor;
  font-weight: 700;
  line-height: 1;
  text-align: center;
}
.segment-option.active .scale-ico {
  color: var(--kt-accent);
}

.density-ico {
  width: 22px;
  height: 18px;
  flex: 0 0 22px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 3px;
}
.density-ico i {
  display: block;
  height: 2px;
  border-radius: var(--kt-radius-full);
  background: currentColor;
}
.density-ico.compact {
  gap: 1px;
}
.segment-option.active .density-ico {
  color: var(--kt-accent);
}

.appearance-actions {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-3) var(--kt-space-5) var(--kt-space-4);
  border-top: 1px solid var(--kt-border);
}
.appearance-actions > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.appearance-preview {
  position: sticky;
  top: 0;
  min-width: 0;
}
.preview-heading {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-3);
  margin-bottom: var(--kt-space-3);
}
.preview-title {
  margin: 0;
  font-size: var(--kt-fs-lg);
  font-weight: 600;
}
.preview-heading p {
  margin: 4px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
}
.preview-live {
  margin-left: auto;
  color: var(--kt-success);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.preview-window {
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}
.preview-titlebar {
  height: 30px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-chrome-bg);
  border-bottom: 1px solid var(--kt-chrome-border);
  font-size: var(--kt-fs-xs);
}
.preview-brand-mark {
  width: 16px;
  height: 16px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border-radius: 4px;
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}
.preview-titlebar strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}
.preview-title-scope {
  color: var(--kt-text-muted);
}
.preview-controls {
  margin-left: auto;
  letter-spacing: 4px;
  white-space: nowrap;
}
.preview-shell {
  min-height: 228px;
  display: grid;
  grid-template-columns: 68px minmax(0, 1fr);
}
.preview-nav {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 9px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-bg);
  border-right: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}
.preview-nav span {
  overflow: hidden;
  padding: 5px 6px;
  border-radius: 4px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.preview-nav span.active {
  color: var(--kt-text);
  background: var(--kt-active, var(--kt-surface-hover));
  font-weight: 600;
}
.preview-content {
  min-width: 0;
  padding: 12px;
}
.preview-page-title {
  margin-bottom: 10px;
  font-size: 14px;
  font-weight: 650;
}
.preview-command {
  min-height: 32px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 5px;
  font-size: var(--kt-fs-xs);
}
.preview-key {
  margin-left: auto;
}
.preview-tool-row {
  min-height: 51px;
  display: grid;
  grid-template-columns: 18px minmax(0, 1fr) auto;
  align-items: center;
  gap: 7px;
  margin-top: 8px;
  padding: 6px 7px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 6px;
}
.preview-tool-dot {
  width: 18px;
  height: 18px;
  border: 1px solid var(--kt-border-strong);
  border-radius: 4px;
}
.preview-tool-row strong,
.preview-tool-row small {
  display: block;
}
.preview-tool-row > span:nth-child(2) {
  display: block;
  min-width: 0;
}
.preview-tool-row strong {
  overflow: hidden;
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.preview-tool-row small {
  margin-top: 2px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.preview-action {
  padding: 3px 5px;
  color: var(--kt-text);
  border: 1px solid var(--kt-border-strong);
  border-radius: 4px;
  font-size: var(--kt-fs-xs);
}
.preview-note {
  margin: var(--kt-space-3) 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.preview-floating-card {
  margin-top: var(--kt-space-3);
  padding: 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.preview-floating-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
  font-size: var(--kt-fs-xs);
}
.preview-floating-head strong {
  font-weight: 600;
}
.preview-floating-head span {
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}
.preview-wallpaper {
  position: relative;
  padding: 12px;
  overflow: hidden;
  border-radius: var(--kt-radius-sm);
  background:
    radial-gradient(circle at 18% 22%, rgba(92, 168, 255, 0.55), transparent 46%),
    radial-gradient(circle at 82% 76%, rgba(162, 128, 255, 0.45), transparent 48%),
    repeating-linear-gradient(
      45deg,
      rgba(128, 140, 160, 0.14) 0 8px,
      rgba(128, 140, 160, 0.05) 8px 16px
    );
}
.preview-floating-panel {
  position: relative;
  isolation: isolate;
  padding: 8px;
  border: 1px solid color-mix(in srgb, var(--kt-border) 60%, transparent);
  border-radius: var(--kt-radius-sm);
  box-shadow: var(--kt-shadow-card);
  overflow: hidden;
}
.preview-floating-panel::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: inherit;
  opacity: var(--preview-opacity, 1);
  background: var(--kt-surface);
}
.preview-floating-panel[data-backdrop="on"]::before {
  background: linear-gradient(var(--kt-surface), var(--kt-surface)), var(--kt-bg);
}
.preview-floating-panel[data-backdrop="off"]::before {
  background: color-mix(in srgb, var(--kt-surface) 84%, transparent);
}
.preview-floating-search {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-bottom: 6px;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 48%, transparent);
  font-size: 11px;
  color: var(--kt-text-muted);
}
.preview-floating-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--kt-accent);
}
.preview-floating-tiles {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 6px;
  margin-top: 7px;
}
.preview-floating-tiles span {
  height: 18px;
  border-radius: 4px;
  background: var(--kt-surface-2);
  border: 1px solid color-mix(in srgb, var(--kt-border) 48%, transparent);
}

.appearance-sub,
.save-state,
.setting-copy p,
.theme-hint,
.selected-mark,
.segment-option small,
.appearance-actions > span,
.preview-heading p,
.preview-live {
  font-size: var(--kt-fs-sm);
}

.preview-titlebar,
.preview-brand-mark,
.preview-titlebar strong,
.preview-nav,
.preview-command,
.preview-tool-row strong,
.preview-tool-row small,
.preview-action {
  font-size: var(--kt-fs-sm);
}

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

@media (max-width: 900px) {
  .appearance-layout {
    grid-template-columns: 1fr;
  }

  .appearance-preview {
    position: static;
  }

  .preview-window {
    max-width: 420px;
  }
}

@media (max-width: 520px) {
  .cache-head {
    flex-direction: column;
  }

  .cache-summary {
    grid-template-columns: 1fr;
  }

  .cache-profile-row {
    align-items: stretch;
    flex-direction: column;
    gap: var(--kt-space-3);
  }

  .cache-profile-row > .btn {
    align-self: flex-end;
  }

  .autostart-row {
    flex-direction: column;
    gap: var(--kt-space-3);
  }

  .switch {
    justify-content: flex-start;
  }

  .appearance-heading,
  .setting-section,
  .appearance-actions {
    padding-right: var(--kt-space-4);
    padding-left: var(--kt-space-4);
  }

  .standalone-row {
    flex-direction: column;
    align-items: stretch;
  }

  .theme-options {
    grid-template-columns: 1fr;
  }

  .segmented-control {
    grid-template-columns: 1fr;
  }
}

/* ---------- 关于 ---------- */
.about-row {
  display: flex;
  gap: var(--kt-space-3);
  padding: 6px 0;
  font-size: var(--kt-fs-sm);
  border-bottom: 1px solid var(--kt-border);
}
.about-row:last-child {
  border-bottom: 0;
}
.about-k {
  width: 72px;
  flex-shrink: 0;
  color: var(--kt-text-muted);
}
.about-v {
  flex: 1;
  min-width: 0;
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
  .settings-tab,
  .settings-tab::after,
  .settings-tab-enter-active,
  .settings-tab-leave-active {
    transition: none;
  }

  .cache-spinner {
    animation: none;
  }
}
</style>
