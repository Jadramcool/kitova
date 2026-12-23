import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import NetworkToolboxView from "./NetworkToolboxView.vue";
import { initDisplayScale } from "@host/lib/displayScale";
import "@host/styles/tokens.css";
import "@host/styles/base.css";

const media = window.matchMedia("(prefers-color-scheme: dark)");
const pluginWindow = getCurrentWindow();
let hostThemeControlled = false;

function applyFallbackTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
}

function applyInitialHostQuery() {
  const params = new URLSearchParams(window.location.search);
  const theme = params.get("kt_theme");
  const skin = params.get("kt_skin");
  if (theme === "light" || theme === "dark") {
    hostThemeControlled = true;
    applyFallbackTheme(theme);
  }
  if (skin === "default" || skin === "acrylic" || skin === "liquid-glass" || skin === "custom") {
    document.documentElement.dataset.skin = skin;
  }
}

if (window.KitovaTheme) {
  const snapshot = window.KitovaTheme.get();
  if (snapshot) {
    hostThemeControlled = true;
    window.KitovaTheme.apply();
  }
  window.KitovaTheme.onChange(() => {
    hostThemeControlled = true;
    window.KitovaTheme?.apply();
  });
}

if (!hostThemeControlled) {
  applyInitialHostQuery();
}

void pluginWindow
  .theme()
  .then((theme) => {
    if (!hostThemeControlled) applyFallbackTheme(theme ?? (media.matches ? "dark" : "light"));
  })
  .catch(() => {
    if (!hostThemeControlled) applyFallbackTheme(media.matches ? "dark" : "light");
  });
void pluginWindow
  .onThemeChanged(({ payload }) => {
    if (!hostThemeControlled) applyFallbackTheme(payload);
  })
  .catch(() => undefined);
media.addEventListener("change", (event) => {
  if (!hostThemeControlled) applyFallbackTheme(event.matches ? "dark" : "light");
});
window.addEventListener("kitova:theme", (event) => {
  const detail = (event as CustomEvent<{ theme?: unknown; policy?: unknown }>).detail;
  if (detail?.theme !== "light" && detail?.theme !== "dark") return;
  hostThemeControlled = true;
  if (!window.KitovaTheme || detail.policy !== "follow-host") {
    applyFallbackTheme(detail.theme);
  }
});

initDisplayScale();

createApp(NetworkToolboxView).mount("#app");