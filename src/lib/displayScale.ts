/**
 * 分辨率自适应字号。
 *
 * 窗口宽度不能代表显示器尺寸：同一个 1220px 插件窗口可以出现在 1080p、2K 或 4K
 * 屏幕上。这里使用 screen.width × devicePixelRatio 估算物理宽度，只调整根字号，
 * 不缩放窗口几何，避免 2K/4K 上文字和控件显得过小。
 */

export type ScreenScaleClass = "standard" | "high" | "ultra";

const displayScaleListeners = new Set<(scale: number) => void>();

export function onDisplayScaleChange(handler: (scale: number) => void): () => void {
  displayScaleListeners.add(handler);
  return () => displayScaleListeners.delete(handler);
}

export function screenScaleForPhysicalWidth(width: number): number {
  if (!Number.isFinite(width) || width <= 0) return 1;
  if (width >= 3200) return 1.25;
  if (width >= 2200) return 1.12;
  return 1;
}

export function screenScaleClass(scale: number): ScreenScaleClass {
  if (scale >= 1.25) return "ultra";
  if (scale >= 1.12) return "high";
  return "standard";
}

export function getDisplayScale(): number {
  if (typeof window === "undefined") return 1;
  const width = Math.max(0, Number(window.screen?.width) || 0);
  const dpr = Math.max(1, Number(window.devicePixelRatio) || 1);
  return screenScaleForPhysicalWidth(width * dpr);
}

export function initDisplayScale(): () => void {
  const apply = () => {
    const scale = getDisplayScale();
    const root = document.documentElement;
    root.style.setProperty("--kt-screen-scale", String(scale));
    root.dataset.screenScale = screenScaleClass(scale);
    root.dataset.screenScaleValue = String(Math.round(scale * 100));
    for (const listener of displayScaleListeners) listener(scale);
  };

  apply();
  window.addEventListener("resize", apply, { passive: true });
  window.screen?.orientation?.addEventListener?.("change", apply);
  return () => {
    window.removeEventListener("resize", apply);
    window.screen?.orientation?.removeEventListener?.("change", apply);
  };
}
