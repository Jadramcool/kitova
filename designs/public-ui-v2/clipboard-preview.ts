import { createApp } from "vue";
import ClipboardView from "../../src/ClipboardView.vue";
import { initDensity } from "../../src/composables/useDensity";
import { initFontScale } from "../../src/composables/useFontScale";
import { initTheme } from "../../src/composables/useTheme";
import "../../src/styles/tokens.css";
import "../../src/styles/base.css";

const params = new URLSearchParams(window.location.search);
const theme = params.get("theme");
const scale = params.get("scale");
const density = params.get("density");

if (theme) localStorage.setItem("kitova.theme", theme);
if (scale) localStorage.setItem("kitova.fontScale", scale);
if (density) localStorage.setItem("kitova.density", density);

initTheme();
initFontScale();
initDensity();

createApp(ClipboardView).mount("#app");
