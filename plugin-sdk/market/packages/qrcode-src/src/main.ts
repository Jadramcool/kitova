import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import QrPluginView from "./QrPluginView.vue";
import "@host/styles/tokens.css";
import "@host/styles/base.css";

/**
 * 插件是独立 WebView，不会自动继承宿主主窗口的 `data-theme`。
 * 先跟原生窗口/系统主题；宿主里手动切主题时插件仍以系统为准
 * （两者不同源，无法直接读取主窗口的 localStorage）。
 */
const media = window.matchMedia("(prefers-color-scheme: dark)");
const pluginWindow = getCurrentWindow();

function applyTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
}

void pluginWindow
  .theme()
  .then((theme) => applyTheme(theme ?? (media.matches ? "dark" : "light")))
  .catch(() => applyTheme(media.matches ? "dark" : "light"));
void pluginWindow
  .onThemeChanged(({ payload }) => applyTheme(payload))
  .catch(() => undefined);
media.addEventListener("change", (event) => {
  if (!document.documentElement.dataset.theme) {
    applyTheme(event.matches ? "dark" : "light");
  }
});

createApp(QrPluginView).mount("#app");
