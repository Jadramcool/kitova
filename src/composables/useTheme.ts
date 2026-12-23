/**
 * 主题与皮肤：
 * - 深浅色：浅色 / 深色 / 跟随系统（`html[data-theme]`）；
 * - 皮肤：默认 / 亚克力 / 液态玻璃 / 用户导入的 JSON 主题（`html[data-skin]`
 *   + 自定义 CSS 变量）。
 */
import { ref } from "vue";

export type ThemeMode = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";
export type BuiltinSkin = "default" | "acrylic" | "liquid-glass";
export type HostSkinName = BuiltinSkin | "custom";

export interface HostAppearanceSnapshot {
  theme: ResolvedTheme;
  skin: HostSkinName;
  skinId?: string;
  tokens: Record<string, string>;
  backdrop: boolean;
  opacity: number;
}

export interface IncomingHostAppearanceSnapshot {
  theme: ResolvedTheme;
  skin?: string;
  skinId?: string;
  tokens?: Record<string, string>;
  backdrop?: boolean;
  opacity?: number;
}

declare global {
  interface Window {
    __KITOVA_INITIAL_THEME__?: unknown;
  }
}

export interface CustomTheme {
  schemaVersion: 1;
  id: string;
  name: string;
  tokens?: Record<string, string>;
  light?: Record<string, string>;
  dark?: Record<string, string>;
}

const STORAGE_KEY = "kitova.theme";
const SKIN_KEY = "kitova.skin";
const CUSTOM_THEMES_KEY = "kitova.customThemes.v1";
const STANDALONE_BACKDROP_KEY = "kitova.standaloneBackdrop";
const STANDALONE_OPACITY_KEY = "kitova.standaloneOpacity";
export const STANDALONE_OPACITY_MIN = 35;
export const STANDALONE_OPACITY_MAX = 100;
export const DEFAULT_STANDALONE_BACKDROP = true;
export const DEFAULT_STANDALONE_OPACITY = 100;
const BUILTIN_SKINS: BuiltinSkin[] = ["default", "acrylic", "liquid-glass"];
const TOKEN_KEY_RE = /^--kt-[a-z0-9-]+$/;
const SKIN_ID_RE = /^[a-z0-9][a-z0-9-_]{0,47}$/;

const mode = ref<ThemeMode>("system");
const isDark = ref(false);
const skin = ref<string>("default");
const customThemes = ref<CustomTheme[]>([]);
const standaloneBackdrop = ref<boolean>(DEFAULT_STANDALONE_BACKDROP);
const standaloneOpacity = ref<number>(DEFAULT_STANDALONE_OPACITY);
const themeListeners = new Set<(dark: boolean) => void>();
const appearanceListeners = new Set<(snapshot: HostAppearanceSnapshot) => void>();
let appliedCustomTokens: string[] = [];
let cachedTokenNames: string[] | null = null;
let appearanceNotifyQueued = false;

function parseStandaloneBackdrop(raw: string | null): boolean {
  return raw !== "0" && raw !== "false";
}

function clampStandaloneOpacity(value: unknown): number {
  if (value === null || (typeof value === "string" && value.trim() === "")) {
    return DEFAULT_STANDALONE_OPACITY;
  }
  const n = Number(value);
  if (!Number.isFinite(n)) return DEFAULT_STANDALONE_OPACITY;
  return Math.min(STANDALONE_OPACITY_MAX, Math.max(STANDALONE_OPACITY_MIN, Math.round(n)));
}

function applyStandaloneAppearance() {
  const root = document.documentElement;
  root.dataset.standaloneBackdrop = standaloneBackdrop.value ? "on" : "off";
  root.style.setProperty("--kt-standalone-opacity", String(standaloneOpacity.value / 100));
  scheduleAppearanceNotify();
}

function isThemeMode(v: unknown): v is ThemeMode {
  return v === "system" || v === "light" || v === "dark";
}

function resolve(m: ThemeMode): boolean {
  if (m === "dark") return true;
  if (m === "light") return false;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function safeTokenValue(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 512) return null;
  const lower = trimmed.toLowerCase();
  if (/[;{}<>]/.test(trimmed) || lower.includes("url(") || lower.includes("expression(")) {
    return null;
  }
  if (lower.includes("@import")) return null;
  return trimmed;
}

function collectDefinedKtTokenNames(): string[] {
  if (cachedTokenNames) return cachedTokenNames;
  const names = new Set<string>();
  const scanRules = (rules: CSSRuleList | undefined) => {
    if (!rules) return;
    for (const rule of Array.from(rules)) {
      if ("style" in rule && rule.style instanceof CSSStyleDeclaration) {
        for (let i = 0; i < rule.style.length; i += 1) {
          const prop = rule.style[i]?.trim().toLowerCase();
          if (prop && TOKEN_KEY_RE.test(prop)) names.add(prop);
        }
      }
      if ("cssRules" in rule) {
        try {
          scanRules((rule as CSSGroupingRule).cssRules);
        } catch {
          /* 忽略跨域样式表 */
        }
      }
    }
  };
  try {
    for (const sheet of Array.from(document.styleSheets)) {
      try {
        scanRules(sheet.cssRules);
      } catch {
        /* 忽略不可访问的样式表 */
      }
    }
  } catch {
    /* 测试环境可能没有完整 styleSheets */
  }
  const result = Array.from(names).sort();
  if (result.length > 0) cachedTokenNames = result;
  return result;
}

export function getHostAppearanceSnapshot(): HostAppearanceSnapshot {
  const root = document.documentElement;
  const theme: ResolvedTheme = isDark.value ? "dark" : "light";
  const activeSkin = validSkinValue(skin.value);
  const custom = customThemes.value.find((item) => item.id === activeSkin);
  const skinName: HostSkinName = custom
    ? "custom"
    : BUILTIN_SKINS.includes(activeSkin as BuiltinSkin)
      ? (activeSkin as BuiltinSkin)
      : "default";

  const tokens: Record<string, string> = {};
  const computed = getComputedStyle(root);
  const candidateKeys = new Set<string>([...collectDefinedKtTokenNames(), ...appliedCustomTokens]);
  let count = 0;
  for (const key of candidateKeys) {
    if (count >= 256) break;
    const normalized = key.trim().toLowerCase();
    if (!TOKEN_KEY_RE.test(normalized)) continue;
    const value = safeTokenValue(computed.getPropertyValue(normalized));
    if (!value) continue;
    tokens[normalized] = value;
    count += 1;
  }

  return {
    theme,
    skin: skinName,
    ...(custom ? { skinId: custom.id } : {}),
    tokens,
    backdrop: standaloneBackdrop.value,
    opacity: standaloneOpacity.value,
  };
}

function scheduleAppearanceNotify() {
  if (!appearanceListeners.size || appearanceNotifyQueued) return;
  appearanceNotifyQueued = true;
  queueMicrotask(() => {
    appearanceNotifyQueued = false;
    const snapshot = getHostAppearanceSnapshot();
    for (const listener of appearanceListeners) listener(snapshot);
  });
}

export function normalizeIncomingAppearanceSnapshot(
  raw: unknown,
): IncomingHostAppearanceSnapshot | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const input = raw as Record<string, unknown>;
  const theme = input.theme;
  if (theme !== "light" && theme !== "dark") return null;

  const snapshot: IncomingHostAppearanceSnapshot = { theme };
  if (typeof input.skin === "string" && input.skin.trim()) {
    snapshot.skin = input.skin.trim().toLowerCase();
  }
  if (typeof input.skinId === "string" && SKIN_ID_RE.test(input.skinId.trim().toLowerCase())) {
    snapshot.skinId = input.skinId.trim().toLowerCase();
  }
  if (input.tokens && typeof input.tokens === "object" && !Array.isArray(input.tokens)) {
    snapshot.tokens = parseTokens(input.tokens);
  }
  if (typeof input.backdrop === "boolean") {
    snapshot.backdrop = input.backdrop;
  }
  if (typeof input.opacity === "number" && Number.isFinite(input.opacity)) {
    snapshot.opacity = clampStandaloneOpacity(input.opacity);
  }
  return snapshot;
}

export function readInitialHostThemeSnapshot(): IncomingHostAppearanceSnapshot | null {
  return normalizeIncomingAppearanceSnapshot(window.__KITOVA_INITIAL_THEME__);
}

export function applyHostAppearanceSnapshot(snapshot: IncomingHostAppearanceSnapshot) {
  const root = document.documentElement;
  for (const key of appliedCustomTokens) root.style.removeProperty(key);
  appliedCustomTokens = [];

  const dark = snapshot.theme === "dark";
  isDark.value = dark;
  root.dataset.theme = snapshot.theme;
  root.style.colorScheme = snapshot.theme;

  if (snapshot.skin) {
    const valid =
      snapshot.skin === "custom"
        ? "custom"
        : BUILTIN_SKINS.includes(snapshot.skin as BuiltinSkin)
          ? snapshot.skin
          : "default";
    skin.value = valid;
    root.dataset.skin = valid;
    if (valid === "custom" && snapshot.skinId) root.dataset.skinId = snapshot.skinId;
    else delete root.dataset.skinId;
  }
  if (typeof snapshot.backdrop === "boolean") {
    standaloneBackdrop.value = snapshot.backdrop;
    root.dataset.standaloneBackdrop = snapshot.backdrop ? "on" : "off";
  }
  if (typeof snapshot.opacity === "number" && Number.isFinite(snapshot.opacity)) {
    const clamped = clampStandaloneOpacity(snapshot.opacity);
    standaloneOpacity.value = clamped;
    root.style.setProperty("--kt-standalone-opacity", String(clamped / 100));
    appliedCustomTokens.push("--kt-standalone-opacity");
  }
  if (snapshot.tokens) {
    for (const [key, value] of Object.entries(parseTokens(snapshot.tokens))) {
      root.style.setProperty(key, value);
      if (!appliedCustomTokens.includes(key)) appliedCustomTokens.push(key);
    }
  }
}

function parseTokens(raw: unknown): Record<string, string> {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    const normalized = key.trim().toLowerCase();
    if (!TOKEN_KEY_RE.test(normalized)) continue;
    const safe = safeTokenValue(value);
    if (!safe) continue;
    out[normalized] = safe;
  }
  return out;
}

function normalizeCustomTheme(raw: unknown): CustomTheme | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const input = raw as Record<string, unknown>;
  if (input.schemaVersion !== 1) return null;
  const id = typeof input.id === "string" ? input.id.trim().toLowerCase() : "";
  if (!SKIN_ID_RE.test(id) || BUILTIN_SKINS.includes(id as BuiltinSkin)) return null;
  const name = typeof input.name === "string" ? input.name.trim() : "";
  if (!name || name.length > 64) return null;
  return {
    schemaVersion: 1,
    id,
    name,
    tokens: parseTokens(input.tokens),
    light: parseTokens(input.light),
    dark: parseTokens(input.dark),
  };
}

function readCustomThemes(): CustomTheme[] {
  try {
    const raw = localStorage.getItem(CUSTOM_THEMES_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.map(normalizeCustomTheme).filter((theme): theme is CustomTheme => theme !== null);
  } catch {
    return [];
  }
}

function persistCustomThemes() {
  try {
    localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify(customThemes.value));
  } catch {
    /* 配额不足时只在本次会话生效 */
  }
}

function validSkinValue(value: string | null): string {
  if (!value) return "default";
  if (BUILTIN_SKINS.includes(value as BuiltinSkin)) return value;
  if (customThemes.value.some((theme) => theme.id === value)) return value;
  return "default";
}

function applySkin() {
  const root = document.documentElement;
  for (const key of appliedCustomTokens) root.style.removeProperty(key);
  appliedCustomTokens = [];

  const active = validSkinValue(skin.value);
  if (active !== skin.value) skin.value = active;
  const custom = customThemes.value.find((theme) => theme.id === active);
  if (custom) {
    root.dataset.skin = "custom";
    root.dataset.skinId = custom.id;
    const tokens = {
      ...(custom.tokens ?? {}),
      ...((isDark.value ? custom.dark : custom.light) ?? {}),
    };
    for (const [key, value] of Object.entries(tokens)) {
      root.style.setProperty(key, value);
      appliedCustomTokens.push(key);
    }
    scheduleAppearanceNotify();
    return;
  }

  delete root.dataset.skinId;
  root.dataset.skin = active;
  scheduleAppearanceNotify();
}

function apply(m: ThemeMode) {
  isDark.value = resolve(m);
  document.documentElement.dataset.theme = isDark.value ? "dark" : "light";
  document.documentElement.style.colorScheme = isDark.value ? "dark" : "light";
  applySkin();
  for (const listener of themeListeners) listener(isDark.value);
}

/** 在浅色 / 深色已经确定后应用当前皮肤（供插件宿主外壳窗口使用）。 */
export function initSkin() {
  customThemes.value = readCustomThemes();
  skin.value = validSkinValue(localStorage.getItem(SKIN_KEY));
  standaloneBackdrop.value = parseStandaloneBackdrop(localStorage.getItem(STANDALONE_BACKDROP_KEY));
  standaloneOpacity.value = clampStandaloneOpacity(localStorage.getItem(STANDALONE_OPACITY_KEY));
  applySkin();
  applyStandaloneAppearance();
}

export function applyResolvedTheme(theme: ResolvedTheme) {
  const dark = theme === "dark";
  isDark.value = dark;
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
  applySkin();
  for (const listener of themeListeners) listener(dark);
}

export function onThemeChange(handler: (dark: boolean) => void): () => void {
  themeListeners.add(handler);
  return () => themeListeners.delete(handler);
}

export function onAppearanceChange(
  handler: (snapshot: HostAppearanceSnapshot) => void,
): () => void {
  appearanceListeners.add(handler);
  return () => appearanceListeners.delete(handler);
}

/** 应用启动时调用一次 */
export function initTheme() {
  const saved = localStorage.getItem(STORAGE_KEY);
  mode.value = isThemeMode(saved) ? saved : "system";
  customThemes.value = readCustomThemes();
  skin.value = validSkinValue(localStorage.getItem(SKIN_KEY));
  standaloneBackdrop.value = parseStandaloneBackdrop(localStorage.getItem(STANDALONE_BACKDROP_KEY));
  standaloneOpacity.value = clampStandaloneOpacity(localStorage.getItem(STANDALONE_OPACITY_KEY));
  apply(mode.value);
  applyStandaloneAppearance();

  window.addEventListener("storage", (e) => {
    if (e.key === STORAGE_KEY) {
      mode.value = isThemeMode(e.newValue) ? e.newValue : "system";
      apply(mode.value);
    } else if (e.key === CUSTOM_THEMES_KEY) {
      customThemes.value = readCustomThemes();
      skin.value = validSkinValue(skin.value);
      applySkin();
    } else if (e.key === SKIN_KEY) {
      skin.value = validSkinValue(e.newValue);
      applySkin();
    } else if (e.key === STANDALONE_BACKDROP_KEY) {
      standaloneBackdrop.value = parseStandaloneBackdrop(e.newValue);
      applyStandaloneAppearance();
    } else if (e.key === STANDALONE_OPACITY_KEY) {
      standaloneOpacity.value = clampStandaloneOpacity(e.newValue);
      applyStandaloneAppearance();
    }
  });

  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    if (mode.value === "system") apply("system");
  });
}

export function importCustomTheme(jsonText: string): CustomTheme {
  let parsed: unknown;
  try {
    parsed = JSON.parse(jsonText);
  } catch {
    throw new Error("主题文件不是合法的 JSON");
  }
  const theme = normalizeCustomTheme(parsed);
  if (!theme) {
    throw new Error("主题 JSON 需要 schemaVersion: 1、合法的 id / name，以及 --kt-* 形式的 tokens");
  }
  const next = customThemes.value.filter((item) => item.id !== theme.id);
  next.push(theme);
  customThemes.value = next;
  persistCustomThemes();
  useTheme().setSkin(theme.id);
  return theme;
}

export function useTheme() {
  function setMode(m: ThemeMode) {
    mode.value = m;
    localStorage.setItem(STORAGE_KEY, m);
    apply(m);
  }

  function setSkin(id: string) {
    const next = validSkinValue(id);
    skin.value = next;
    try {
      localStorage.setItem(SKIN_KEY, next);
    } catch {
      /* 忽略存储失败 */
    }
    applySkin();
  }

  function setStandaloneBackdrop(enabled: boolean) {
    const next = Boolean(enabled);
    standaloneBackdrop.value = next;
    try {
      localStorage.setItem(STANDALONE_BACKDROP_KEY, next ? "1" : "0");
    } catch {
      /* 忽略存储失败 */
    }
    applyStandaloneAppearance();
  }

  function setStandaloneOpacity(percent: number) {
    const next = clampStandaloneOpacity(percent);
    standaloneOpacity.value = next;
    try {
      localStorage.setItem(STANDALONE_OPACITY_KEY, String(next));
    } catch {
      /* 忽略存储失败 */
    }
    applyStandaloneAppearance();
  }

  function removeCustomTheme(id: string) {
    customThemes.value = customThemes.value.filter((theme) => theme.id !== id);
    persistCustomThemes();
    if (skin.value === id) setSkin("default");
    else applySkin();
  }

  return {
    mode,
    isDark,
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
  };
}
