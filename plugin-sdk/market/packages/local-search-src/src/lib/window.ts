import { getCurrentWindow } from "@tauri-apps/api/window";

function nativeWindow() {
  return getCurrentWindow();
}

export async function closePluginWindow(): Promise<void> {
  try {
    if (window.KitovaWindow) {
      await window.KitovaWindow.close();
      return;
    }
    await nativeWindow().destroy();
  } catch {
    /* 窗口可能已经销毁 */
  }
}

export async function minimizePluginWindow(): Promise<void> {
  try {
    if (window.KitovaWindow) {
      await window.KitovaWindow.minimize();
      return;
    }
    await nativeWindow().minimize();
  } catch {
    /* 窗口能力不可用时保持当前状态 */
  }
}

export async function togglePluginMaximize(): Promise<void> {
  try {
    if (window.KitovaWindow) {
      await window.KitovaWindow.toggleMaximize();
      return;
    }
    await nativeWindow().toggleMaximize();
  } catch {
    /* 窗口能力不可用时保持当前状态 */
  }
}

export async function setPluginAlwaysOnTop(enabled: boolean): Promise<void> {
  try {
    if (window.KitovaWindow) {
      await window.KitovaWindow.setAlwaysOnTop(enabled);
      return;
    }
    await nativeWindow().setAlwaysOnTop(enabled);
  } catch {
    /* 窗口能力不可用时保持当前状态 */
  }
}

export async function isPluginMaximized(): Promise<boolean> {
  try {
    if (window.KitovaWindow) return await window.KitovaWindow.isMaximized();
    return await nativeWindow().isMaximized();
  } catch {
    return false;
  }
}

export async function isPluginAlwaysOnTop(): Promise<boolean> {
  try {
    if (window.KitovaWindow) return await window.KitovaWindow.isAlwaysOnTop();
    return await nativeWindow().isAlwaysOnTop();
  } catch {
    return false;
  }
}