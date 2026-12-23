import { createApp } from "vue";
import App from "./App.vue";
import { api } from "./api";
import { hostToolRoute, hostToolViewForHash } from "./lib/hostTools";
import {
  applyHostAppearanceSnapshot,
  applyResolvedTheme,
  getHostAppearanceSnapshot,
  initSkin,
  initTheme,
  onAppearanceChange,
  readInitialHostThemeSnapshot,
  type ResolvedTheme,
} from "./composables/useTheme";
import { initFontScale } from "./composables/useFontScale";
import { initDensity } from "./composables/useDensity";
import { installContextMenu } from "./composables/useContextMenu";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/skins.css";

// 主题 / 界面字号 / 界面密度都是前端偏好，挂载前先应用，避免首帧闪一下。
const hash = window.location.hash;
const isPluginHostWindow = hash.startsWith("#/plugin-host");
const isQuickPanel = hostToolRoute(hash) === "quick";
const hostToolView = hostToolViewForHash(hash);

function pluginThemeFromHash(): ResolvedTheme | null {
  const queryStart = hash.indexOf("?");
  if (queryStart < 0) return null;
  const theme = new URLSearchParams(hash.slice(queryStart + 1)).get("kt_theme");
  return theme === "dark" || theme === "light" ? theme : null;
}

if (!isPluginHostWindow && !isQuickPanel && !hostToolView) {
  onAppearanceChange((snapshot) => {
    void api.setHostAppearance(snapshot).catch(() => {
      void api.setHostTheme(snapshot.theme === "dark").catch(() => {
        // 旧宿主或纯 Web 预览下没有该命令，保持本地主题即可。
      });
    });
  });
}

const initialHostSnapshot = isPluginHostWindow ? readInitialHostThemeSnapshot() : null;
const pluginTheme = isPluginHostWindow ? pluginThemeFromHash() : null;
if (initialHostSnapshot) {
  applyHostAppearanceSnapshot(initialHostSnapshot);
} else if (pluginTheme) {
  initSkin();
  applyResolvedTheme(pluginTheme);
} else {
  initTheme();
  if (!isQuickPanel && !hostToolView) {
    queueMicrotask(() => {
      void api.setHostAppearance(getHostAppearanceSnapshot()).catch(() => {});
    });
  }
}
initFontScale();
initDensity();
installContextMenu();

/**
 * dev 专属：全局错误显性化到屏幕底部红条。
 * 白屏 / 卡死时报错不再无声吞掉 —— 窗口底部直接给出原因与堆栈。
 * release 构建下是空操作（错误只走 console）。
 */
function showBootError(tag: string, detail: string) {
  if (!import.meta.env.DEV) return;
  let el = document.getElementById("kt-boot-error");
  if (!el) {
    el = document.createElement("pre");
    el.id = "kt-boot-error";
    el.style.cssText =
      "position:fixed;left:0;right:0;bottom:0;max-height:40vh;overflow:auto;" +
      "background:#dc2626;color:#fff;font:12px/1.5 Consolas,monospace;" +
      "padding:8px 12px;z-index:99999;white-space:pre-wrap;margin:0";
    document.body.appendChild(el);
  }
  el.textContent += `[${tag}] ${detail}\n\n`;
}

function errText(reason: unknown): string {
  const r = reason as { stack?: string; message?: string } | null | undefined;
  return String((r && (r.stack || r.message)) || reason).slice(0, 600);
}

window.addEventListener("error", (e) =>
  showBootError("error", `${e.message}\n  at ${e.filename}:${e.lineno}:${e.colno}`),
);
window.addEventListener("unhandledrejection", (e) => showBootError("promise", errText(e.reason)));

const app = createApp(App);
app.config.errorHandler = (err) => {
  console.error(err);
  showBootError("vue", errText(err));
};
app.mount("#app");
