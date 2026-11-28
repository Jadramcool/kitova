import { createApp, nextTick } from "vue";
import QrPluginView from "../../plugin-sdk/market/packages/qrcode-src/src/QrPluginView.vue";
import "../../src/styles/tokens.css";
import "../../src/styles/base.css";

const params = new URLSearchParams(window.location.search);
const theme = params.get("theme") === "dark" ? "dark" : "light";
document.documentElement.dataset.theme = theme;
document.documentElement.style.colorScheme = theme;

createApp(QrPluginView).mount("#app");

await nextTick();
const input = document.querySelector<HTMLTextAreaElement>(".form textarea");
if (input) {
  input.value = "Kitova · 二维码生成器 · 全部在本地完成";
  input.dispatchEvent(new Event("input", { bubbles: true }));
}
