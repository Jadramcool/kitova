import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import FlutterPackagerView from "./FlutterPackagerView.vue";
import { initDisplayScale } from "@host/lib/displayScale";
import "@host/styles/tokens.css";
import "@host/styles/base.css";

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

initDisplayScale();

createApp(FlutterPackagerView).mount("#app");
