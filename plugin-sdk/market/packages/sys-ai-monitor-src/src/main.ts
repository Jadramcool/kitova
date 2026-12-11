import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { initDisplayScale } from "@host/lib/displayScale";
import "@host/styles/tokens.css";
import "@host/styles/base.css";
import SysAiView from "./SysAiView.vue";

const media = window.matchMedia("(prefers-color-scheme: dark)");
const pluginWindow = getCurrentWindow();
let hostTheme: "light" | "dark" | null = null;

function applyTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
}

function applyHostTheme(theme: unknown) {
  if (theme !== "light" && theme !== "dark") return;
  hostTheme = theme;
  applyTheme(theme);
}

applyHostTheme(new URLSearchParams(window.location.search).get("kt_theme"));
void pluginWindow
  .theme()
  .then((theme) => {
    if (!hostTheme) applyTheme(theme ?? (media.matches ? "dark" : "light"));
  })
  .catch(() => {
    if (!hostTheme) applyTheme(media.matches ? "dark" : "light");
  });
void pluginWindow
  .onThemeChanged(({ payload }) => {
    if (!hostTheme) applyTheme(payload);
  })
  .catch(() => undefined);
media.addEventListener("change", (event) => {
  if (!hostTheme) applyTheme(event.matches ? "dark" : "light");
});
window.addEventListener("message", (event) => {
  if (event.source !== window.parent) return;
  const data = event.data as { source?: string; type?: string; payload?: { theme?: unknown } } | null;
  if (data?.source === "kitova-host" && data.type === "theme") {
    applyHostTheme(data.payload?.theme);
  }
});
window.addEventListener("kitova:theme", (event) => {
  applyHostTheme((event as CustomEvent<{ theme?: unknown }>).detail?.theme);
});

initDisplayScale();
createApp(SysAiView).mount("#app");
