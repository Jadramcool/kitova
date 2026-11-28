/**
 * 主题：浅色 / 深色 / 跟随系统
 *
 * 通过 <html data-theme="..."> 切换 tokens.css 的语义色变量。
 */
import { ref } from "vue";

export type ThemeMode = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

const STORAGE_KEY = "kitova.theme";
const mode = ref<ThemeMode>("system");
const isDark = ref(false);
const themeListeners = new Set<(dark: boolean) => void>();

/**
 * 存档里的值可能是脏的（手改、旧版本写的、别的代码写错 key），
 * 不是三个合法值之一就当作没存过。
 *
 * 「密度」与「字号」两个偏好一直有这道校验，主题这里原先漏了 ——
 * 后果是脏值会原样进到 `mode`，界面上主题选择器就找不到对应项。
 */
function isThemeMode(v: unknown): v is ThemeMode {
  return v === "system" || v === "light" || v === "dark";
}

function resolve(m: ThemeMode): boolean {
  if (m === "dark") return true;
  if (m === "light") return false;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function apply(m: ThemeMode) {
  isDark.value = resolve(m);
  document.documentElement.dataset.theme = isDark.value ? "dark" : "light";
  document.documentElement.style.colorScheme = isDark.value ? "dark" : "light";
  for (const listener of themeListeners) listener(isDark.value);
}

export function applyResolvedTheme(theme: ResolvedTheme) {
  const dark = theme === "dark";
  isDark.value = dark;
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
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
  apply(mode.value);

  // 别的窗口（看板）改了主题：同一份 localStorage，同源窗口会收到 storage 事件。
  // 「密度」与「字号」两个偏好一直有这个监听，主题这里原先漏了 ——
  // 后果是在主窗口切主题时，已经打开的看板窗口不会跟着变，两个窗口主题不一致。
  window.addEventListener("storage", (e) => {
    if (e.key !== STORAGE_KEY) return;
    mode.value = isThemeMode(e.newValue) ? e.newValue : "system";
    apply(mode.value);
  });

  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    if (mode.value === "system") apply("system");
  });
}

export function useTheme() {
  function setMode(m: ThemeMode) {
    mode.value = m;
    localStorage.setItem(STORAGE_KEY, m);
    apply(m);
  }
  return { mode, isDark, setMode };
}
