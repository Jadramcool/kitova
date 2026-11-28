import { createApp } from "vue";
import App from "../../src/App.vue";
import { initDensity } from "../../src/composables/useDensity";
import { initFontScale } from "../../src/composables/useFontScale";
import { initTheme } from "../../src/composables/useTheme";
import "../../src/styles/tokens.css";
import "../../src/styles/base.css";

const previewParams = new URLSearchParams(window.location.search);
const previewPage = previewParams.get("page") ?? "workbench";
const previewTheme = previewParams.get("theme");
const previewScale = previewParams.get("scale");
const previewDensity = previewParams.get("density");
const previewSidebar = previewParams.get("sidebar");
if (previewTheme) localStorage.setItem("kitova.theme", previewTheme);
if (previewScale) localStorage.setItem("kitova.fontScale", previewScale);
if (previewDensity) localStorage.setItem("kitova.density", previewDensity);
if (previewSidebar) {
  localStorage.setItem("kitova.sidebarCollapsed", previewSidebar === "collapsed" ? "1" : "0");
}

initTheme();
initFontScale();
initDensity();

createApp(App).mount("#app");

await new Promise((resolve) => window.setTimeout(resolve, 50));
if (previewPage === "settings") {
  const settingsButton = [...document.querySelectorAll<HTMLButtonElement>(".nav-item")].find(
    (button) => button.textContent?.includes("设置"),
  );
  settingsButton?.click();
  await new Promise((resolve) => window.setTimeout(resolve, 25));
  const appearanceTab = [...document.querySelectorAll<HTMLButtonElement>(".settings-tab")].find(
    (button) => button.textContent?.includes("外观主题"),
  );
  appearanceTab?.click();
}
