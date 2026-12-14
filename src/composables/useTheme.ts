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
const BUILTIN_SKINS: BuiltinSkin[] = ["default", "acrylic", "liquid-glass"];
const TOKEN_KEY_RE = /^--kt-[a-z0-9-]+$/;
const SKIN_ID_RE = /^[a-z0-9][a-z0-9-_]{0,47}$/;

const mode = ref<ThemeMode>("system");
const isDark = ref(false);
const skin = ref<string>("default");
const customThemes = ref<CustomTheme[]>([]);
const themeListeners = new Set<(dark: boolean) => void>();
let appliedCustomTokens: string[] = [];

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
  if (!trimmed || trimmed.length > 200) return null;
  const lower = trimmed.toLowerCase();
  if (/[;{}<>]/.test(trimmed) || lower.includes("url(") || lower.includes("expression(")) {
    return null;
  }
  if (lower.includes("@import")) return null;
  return trimmed;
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
    return;
  }

  delete root.dataset.skinId;
  root.dataset.skin = active;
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
  applySkin();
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

/** 应用启动时调用一次 */
export function initTheme() {
  const saved = localStorage.getItem(STORAGE_KEY);
  mode.value = isThemeMode(saved) ? saved : "system";
  customThemes.value = readCustomThemes();
  skin.value = validSkinValue(localStorage.getItem(SKIN_KEY));
  apply(mode.value);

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
    setMode,
    setSkin,
    importCustomTheme,
    removeCustomTheme,
  };
}
