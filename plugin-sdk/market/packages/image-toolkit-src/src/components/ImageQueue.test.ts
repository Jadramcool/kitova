import { createApp, defineComponent, h, nextTick } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import type { ImageAsset } from "../types";
import ImageQueue from "./ImageQueue.vue";

const image: ImageAsset = {
  id: "image-1",
  file: new File(["source"], "photo.png", { type: "image/png" }),
  name: "photo.png",
  previewUrl: "blob:source",
  width: 1200,
  height: 800,
  size: 6,
  type: "image/png",
  selected: true,
  status: "ready",
  error: "",
  result: null,
  livePreview: null,
};

describe("ImageQueue clear confirmation", () => {
  let app: ReturnType<typeof createApp> | null = null;

  afterEach(() => {
    app?.unmount();
    app = null;
    document.body.innerHTML = "";
  });

  it("requires a second action before clearing the queue", async () => {
    const clears: number[] = [];
    const root = document.createElement("div");
    document.body.append(root);
    app = createApp(
      defineComponent({
        setup() {
          return () =>
            h(ImageQueue, {
              images: [image],
              selectedId: image.id,
              importing: false,
              locked: false,
              accept: "image/*",
              onAdd: () => undefined,
              onSelect: () => undefined,
              onToggle: () => undefined,
              onRemove: () => undefined,
              onClear: () => clears.push(1),
            });
        },
      }),
    );
    app.mount(root);
    await nextTick();

    const clearButton = document.querySelector<HTMLButtonElement>(".queue-foot > button");
    expect(clearButton).not.toBeNull();
    clearButton?.click();
    await nextTick();

    expect(clears).toEqual([]);
    expect(document.querySelector(".clear-confirm")?.textContent).toContain(
      "清空全部图片和结果",
    );

    const confirmButton = document.querySelector<HTMLButtonElement>(
      ".clear-confirm .danger",
    );
    expect(confirmButton).not.toBeNull();
    confirmButton?.click();
    await nextTick();

    expect(clears).toHaveLength(1);
  });

  it("handles a queue drop once and prevents the page-level fallback", async () => {
    const additions: File[][] = [];
    const root = document.createElement("div");
    document.body.append(root);
    app = createApp(
      defineComponent({
        setup() {
          return () =>
            h(ImageQueue, {
              images: [],
              selectedId: "",
              importing: false,
              locked: false,
              accept: "image/*",
              onAdd: (files) => additions.push(files),
              onSelect: () => undefined,
              onToggle: () => undefined,
              onRemove: () => undefined,
              onClear: () => undefined,
            });
        },
      }),
    );
    app.mount(root);
    await nextTick();

    const event = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "dataTransfer", {
      value: { files: [new File(["image"], "image.png", { type: "image/png" })] },
    });
    document.querySelector(".queue-body")?.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(true);
    expect(additions).toHaveLength(1);
  });
});
