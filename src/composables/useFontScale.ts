/**
 * 界面字号：小 / 中 / 大。
 *
 * 实现方式是改**根字号**（`html { font-size }`）：字号与图标用 rem，间距 / 圆角 /
 * 阴影仍是 px，所以放大的是文字和图标，布局骨架不会被撑变形。
 *
 * 与主题一样存在 `localStorage`（前端偏好，不进 config.json）：
 * - 主窗口与看板窗口同源，共用同一份；`storage` 事件让别的窗口改了也能跟着变
 * - **插件窗口不受影响**：它们是 `plugin://` 下的独立文档，样式由插件自己提供
 */
import { ref } from "vue";

export type FontScale = "small" | "normal" | "large";

const STORAGE_KEY = "kitova.fontScale";

/** 根字号百分比（100% = 16px，WebView2 默认） */
const SCALE_PCT: Record<FontScale, number> = {
  small: 90,
  normal: 100,
  large: 115,
};

function isScale(v: unknown): v is FontScale {
  return v === "small" || v === "normal" || v === "large";
}

const scale = ref<FontScale>("normal");

function apply(s: FontScale) {
  document.documentElement.style.fontSize = `${SCALE_PCT[s]}%`;
}

/** 应用启动时调用一次（`main.ts`） */
export function initFontScale() {
  const saved = localStorage.getItem(STORAGE_KEY);
  scale.value = isScale(saved) ? saved : "normal";
  apply(scale.value);

  // 别的窗口（看板）改了字号：同一份 localStorage，同源窗口会收到 storage 事件
  window.addEventListener("storage", (e) => {
    if (e.key !== STORAGE_KEY) return;
    scale.value = isScale(e.newValue) ? e.newValue : "normal";
    apply(scale.value);
  });
}

export function useFontScale() {
  function setScale(s: FontScale) {
    scale.value = s;
    localStorage.setItem(STORAGE_KEY, s);
    apply(s);
  }
  return { scale, setScale };
}
