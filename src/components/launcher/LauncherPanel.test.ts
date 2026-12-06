import { createApp, nextTick, type App } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import LauncherPanel from "./LauncherPanel.vue";

let app: App | null = null;

afterEach(() => {
  app?.unmount();
  app = null;
  document.body.innerHTML = "";
});

function mountPanel(onClose: () => void = () => {}) {
  const root = document.createElement("div");
  document.body.append(root);
  app = createApp(LauncherPanel, { items: [], onClose });
  app.mount(root);
  return root;
}

function pressEscape(target: HTMLElement, isComposing = false) {
  const event = new KeyboardEvent("keydown", {
    key: "Escape",
    bubbles: true,
    cancelable: true,
    isComposing,
  });
  target.dispatchEvent(event);
  return event;
}

function pasteText(root: HTMLElement, text: string) {
  const event = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
  Object.defineProperty(event, "clipboardData", {
    value: {
      items: [],
      files: [],
      getData: (format: string) => (format === "text/plain" ? text : ""),
    },
  });
  root.querySelector(".launcher-panel")?.dispatchEvent(event);
  return event;
}

describe("LauncherPanel quick input", () => {
  it("opens the Kitova main page from the launcher header", () => {
    let openMainCount = 0;
    const root = document.createElement("div");
    document.body.append(root);
    app = createApp(LauncherPanel, {
      items: [],
      onOpenMain: () => {
        openMainCount += 1;
      },
    });
    app.mount(root);

    root.querySelector<HTMLButtonElement>(".home-button")?.click();

    expect(openMainCount).toBe(1);
  });

  it("puts pasted text directly into the search input", async () => {
    const root = mountPanel();
    const event = pasteText(root, '{"name":"Kitova"}');
    await nextTick();

    expect(event.defaultPrevented).toBe(true);
    expect(root.querySelector<HTMLInputElement>(".search-input")?.value).toBe('{"name":"Kitova"}');
    expect(root.querySelector(".launcher-search .quick-input-chip")).toBeNull();
    expect(root.querySelector(".quick-input-bar")).toBeNull();
  });

  it("clears pasted text from the input", async () => {
    const root = mountPanel();
    pasteText(root, "hello");
    await nextTick();

    root.querySelector<HTMLButtonElement>(".inline-input-clear")?.click();
    await nextTick();

    expect(root.querySelector<HTMLInputElement>(".search-input")?.value).toBe("");
    expect(root.querySelector<HTMLInputElement>(".search-input")?.placeholder).toContain(
      "搜索应用",
    );
  });

  it("Escape clears input content before closing the panel", async () => {
    let closeCount = 0;
    const root = mountPanel(() => {
      closeCount += 1;
    });
    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    input.value = "json";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();

    const event = pressEscape(input);
    await nextTick();

    expect(event.defaultPrevented).toBe(true);
    expect(closeCount).toBe(0);
    expect(input.value).toBe("");
    expect(document.activeElement).toBe(input);

    pressEscape(input);
    expect(closeCount).toBe(1);
  });

  it("Escape clears pasted text without closing the panel", async () => {
    let closeCount = 0;
    const root = mountPanel(() => {
      closeCount += 1;
    });
    pasteText(root, "hello");
    await nextTick();

    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    pressEscape(input);
    await nextTick();

    expect(closeCount).toBe(0);
    expect(input.value).toBe("");
  });

  it("does not handle Escape while an IME composition is active", () => {
    let closeCount = 0;
    const root = mountPanel(() => {
      closeCount += 1;
    });
    const input = root.querySelector<HTMLInputElement>(".search-input");
    expect(input).not.toBeNull();
    if (!input) return;

    const event = pressEscape(input, true);

    expect(event.defaultPrevented).toBe(false);
    expect(closeCount).toBe(0);
  });
});
