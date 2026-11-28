import { beforeAll, describe, expect, it, vi } from "vitest";
import bridgeSource from "../../src-tauri/plugin-context-menu.js?raw";

describe("plugin context menu bridge", () => {
  beforeAll(() => {
    document.body.replaceChildren();
    document.getElementById("kitova-plugin-context-menu")?.remove();
    delete (window as Window & { KitovaContextMenu?: unknown }).KitovaContextMenu;
    window.eval(bridgeSource);
  });

  it("prevents the browser menu and uses a registered provider", async () => {
    const provider = vi.fn(() => [{ label: "复制条目", action: vi.fn() }]);
    const api = (
      window as unknown as Window & {
        KitovaContextMenu: {
          use: (provider: unknown) => () => void;
          close: () => void;
        };
      }
    ).KitovaContextMenu;
    api.use(provider);

    const event = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 40,
      clientY: 50,
    });
    document.body.dispatchEvent(event);
    await Promise.resolve();

    expect(event.defaultPrevented).toBe(true);
    expect(provider).toHaveBeenCalledOnce();
    expect(document.getElementById("kitova-plugin-context-menu")).not.toBeNull();
    api.close();
  });

  it("exposes programmatic show and close", () => {
    const api = (
      window as unknown as Window & {
        KitovaContextMenu: {
          show: (items: unknown[], options: { x: number; y: number }) => void;
          close: () => void;
        };
      }
    ).KitovaContextMenu;
    api.show([{ label: "导出" }], { x: 20, y: 30 });
    expect(document.getElementById("kitova-plugin-context-menu")).not.toBeNull();
    api.close();
  });
});
