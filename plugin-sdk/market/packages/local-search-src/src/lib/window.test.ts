import { afterEach, describe, expect, it, vi } from "vitest";
import {
  closePluginWindow,
  isPluginAlwaysOnTop,
  isPluginMaximized,
  minimizePluginWindow,
  setPluginAlwaysOnTop,
  togglePluginMaximize,
} from "./window";

describe("plugin window compatibility helper", () => {
  afterEach(() => {
    delete window.KitovaWindow;
  });

  it("prefers the unified KitovaWindow bridge", async () => {
    const bridge = {
      close: vi.fn(async () => undefined),
      requestClose: vi.fn(async () => undefined),
      destroy: vi.fn(async () => undefined),
      minimize: vi.fn(async () => undefined),
      toggleMaximize: vi.fn(async () => undefined),
      setAlwaysOnTop: vi.fn(async () => undefined),
      toggleAlwaysOnTop: vi.fn(async () => undefined),
      isMaximized: vi.fn(async () => true),
      isAlwaysOnTop: vi.fn(async () => true),
    };
    window.KitovaWindow = bridge;

    await closePluginWindow();
    await minimizePluginWindow();
    await togglePluginMaximize();
    await setPluginAlwaysOnTop(true);

    expect(bridge.close).toHaveBeenCalledOnce();
    expect(bridge.minimize).toHaveBeenCalledOnce();
    expect(bridge.toggleMaximize).toHaveBeenCalledOnce();
    expect(bridge.setAlwaysOnTop).toHaveBeenCalledWith(true);
    await expect(isPluginMaximized()).resolves.toBe(true);
    await expect(isPluginAlwaysOnTop()).resolves.toBe(true);
  });
});