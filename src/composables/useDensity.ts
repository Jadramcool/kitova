/**
 * 界面密度：紧凑 / 舒适。
 *
 * 实现方式是 `<html data-density="compact">`，只在 tokens.css 里覆盖 5~6 个**尺寸**令牌
 * （行高、卡片最小高、内边距、行距、行图标）。与「界面字号」互补：
 *
 * - 界面字号 改**根字号** → 放大文字与图标，布局骨架不变（适合视力需求）
 * - 界面密度 改**尺寸令牌** → 同字号下塞进更多行（适合屏幕空间需求）
 *
 * 两者可以叠加使用，互不冲突。
 *
 * 存储与主题 / 字号一致（前端偏好，不进 config.json）：
 * - 主窗口、看板窗口同源，共用同一份；`storage` 事件让别的窗口改了也能跟着变
 * - **插件窗口不受影响**：它们是 `plugin://` 下的独立文档，样式由插件自己提供
 */
import { ref } from "vue";

export type Density = "comfortable" | "compact";

const STORAGE_KEY = "kitova.density";

function isDensity(v: unknown): v is Density {
  return v === "comfortable" || v === "compact";
}

const density = ref<Density>("comfortable");

function apply(d: Density) {
  document.documentElement.dataset.density = d;
}

/** 应用启动时调用一次（`main.ts`） */
export function initDensity() {
  const saved = localStorage.getItem(STORAGE_KEY);
  density.value = isDensity(saved) ? saved : "comfortable";
  apply(density.value);

  // 别的窗口（看板）改了密度：同一份 localStorage，同源窗口会收到 storage 事件
  window.addEventListener("storage", (e) => {
    if (e.key !== STORAGE_KEY) return;
    density.value = isDensity(e.newValue) ? e.newValue : "comfortable";
    apply(density.value);
  });
}

export function useDensity() {
  function setDensity(d: Density) {
    density.value = d;
    localStorage.setItem(STORAGE_KEY, d);
    apply(d);
  }
  return { density, setDensity };
}
