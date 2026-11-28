import { createApp, defineComponent, h, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CropRect, ImageAsset, ProcessedImage } from "../types";
import ImagePreview from "./ImagePreview.vue";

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

const displayResult: ProcessedImage = {
  blob: new Blob(["result"], { type: "image/png" }),
  url: "blob:result",
  width: 1200,
  height: 800,
  size: 6,
  format: "image/png",
  name: "photo-min.png",
  settingsRevision: 1,
};

function wheelEvent(
  x: number,
  y: number,
  deltaY: number,
): WheelEvent {
  const event = new WheelEvent("wheel", {
    deltaY,
    bubbles: true,
    cancelable: true,
  });
  Object.defineProperties(event, {
    clientX: { value: x },
    clientY: { value: y },
  });
  return event;
}

describe("ImagePreview crop keyboard controls", () => {
  let app: ReturnType<typeof createApp> | null = null;

  beforeEach(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        disconnect() {}
      },
    );
    vi.stubGlobal(
      "requestAnimationFrame",
      (callback: FrameRequestCallback) => {
        callback(0);
        return 1;
      },
    );
  });

  afterEach(() => {
    app?.unmount();
    app = null;
    document.body.innerHTML = "";
    vi.unstubAllGlobals();
  });

  async function mountPreview(
    onUpdate: (crop: CropRect) => void,
    overrides: {
      mode?: "before" | "split" | "result";
      displayResult?: ProcessedImage | null;
    } = {},
  ) {
    const root = document.createElement("div");
    document.body.append(root);
    app = createApp(
      defineComponent({
        setup() {
          return () =>
            h(ImagePreview, {
              image,
              mode: overrides.mode ?? "before",
              cropEnabled: true,
              crop: { x: 0.2, y: 0.2, width: 0.5, height: 0.5 },
              displayResult: overrides.displayResult ?? null,
              "onUpdate:crop": onUpdate,
            });
        },
      }),
    );
    app.mount(root);
    await nextTick();
  }

  it("moves the crop with arrow keys", async () => {
    const updates: CropRect[] = [];
    await mountPreview((crop) => updates.push(crop));
    const event = new KeyboardEvent("keydown", {
      key: "ArrowRight",
      bubbles: true,
      cancelable: true,
    });

    const layer = document.querySelector<HTMLElement>(".crop-layer");
    expect(layer).not.toBeNull();
    layer?.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(true);
    const update = updates[updates.length - 1];
    expect(update.x).toBeCloseTo(0.21);
    expect(update.y).toBeCloseTo(0.2);
    expect(update.width).toBeCloseTo(0.5);
    expect(update.height).toBeCloseTo(0.5);
  });

  it("resizes the crop with Alt plus arrow keys", async () => {
    const updates: CropRect[] = [];
    await mountPreview((crop) => updates.push(crop));
    const event = new KeyboardEvent("keydown", {
      key: "ArrowUp",
      altKey: true,
      shiftKey: true,
      bubbles: true,
      cancelable: true,
    });

    const layer = document.querySelector<HTMLElement>(".crop-layer");
    expect(layer).not.toBeNull();
    layer?.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(true);
    const update = updates[updates.length - 1];
    expect(update.x).toBeCloseTo(0.2);
    expect(update.y).toBeCloseTo(0.2);
    expect(update.width).toBeCloseTo(0.5);
    expect(update.height).toBeCloseTo(0.45);
  });

  it("supports a keyboard-adjustable split comparison", async () => {
    await mountPreview(() => undefined, {
      mode: "split",
      displayResult,
    });
    const divider = document.querySelector<HTMLElement>(".compare-divider");
    expect(divider).not.toBeNull();
    expect(document.querySelectorAll(".preview-image")).toHaveLength(2);

    divider?.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "ArrowRight",
        bubbles: true,
        cancelable: true,
      }),
    );
    await nextTick();

    expect(divider?.getAttribute("aria-valuenow")).toBe("51");
  });

  it("switches preview zoom levels without affecting compare state", async () => {
    await mountPreview(() => undefined, {
      mode: "split",
      displayResult,
    });
    const zoomButtons = [...document.querySelectorAll<HTMLButtonElement>(".zoom-controls button")];
    const at100 = zoomButtons.find((button) => button.innerText === "100%");
    expect(at100).not.toBeUndefined();

    at100?.click();
    await nextTick();

    expect(at100?.getAttribute("aria-pressed")).toBe("true");
    expect(document.querySelector(".compare-divider")).not.toBeNull();
  });

  it("zooms continuously with the wheel and keeps the pointer position anchored", async () => {
    await mountPreview(() => undefined, {
      mode: "result",
      displayResult,
    });
    const stage = document.querySelector<HTMLElement>(".preview-stage");
    const imageBox = document.querySelector<HTMLElement>(".image-box");
    const zoomButtons = [
      ...document.querySelectorAll<HTMLButtonElement>(".zoom-controls button"),
    ];
    const at100 = zoomButtons.find((button) => button.innerText === "100%");
    expect(stage).not.toBeNull();
    expect(imageBox).not.toBeNull();
    expect(at100).not.toBeUndefined();

    vi.spyOn(stage!, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      top: 0,
      right: 800,
      bottom: 600,
      left: 0,
      width: 800,
      height: 600,
      toJSON: () => ({}),
    });
    at100?.click();
    await nextTick();
    document
      .querySelector<HTMLImageElement>(".preview-image")
      ?.dispatchEvent(new Event("load"));
    await nextTick();

    const oldLeft = Number.parseFloat(imageBox!.style.left);
    const oldWidth = Number.parseFloat(imageBox!.style.width);
    const pointer = { x: 300, y: 300 };
    const wheel = wheelEvent(pointer.x, pointer.y, -100);
    stage?.dispatchEvent(wheel);
    await nextTick();

    const newLeft = Number.parseFloat(imageBox!.style.left);
    const newWidth = Number.parseFloat(imageBox!.style.width);
    const oldRelative = (pointer.x - oldLeft) / oldWidth;
    const newRelative = (pointer.x - newLeft) / newWidth;
    const readout = document.querySelector<HTMLElement>(".zoom-readout");

    expect(wheel.defaultPrevented).toBe(true);
    expect(readout?.textContent).not.toBe("100%");
    expect(readout?.textContent).toMatch(/^\d+%$/);
    expect(newWidth).toBeGreaterThan(oldWidth);
    expect(newRelative).toBeCloseTo(oldRelative, 2);
  });

  it("leaves wheel scrolling alone outside the image content", async () => {
    await mountPreview(() => undefined, {
      mode: "result",
      displayResult,
    });
    const stage = document.querySelector<HTMLElement>(".preview-stage");
    const zoomButtons = [
      ...document.querySelectorAll<HTMLButtonElement>(".zoom-controls button"),
    ];
    const at50 = zoomButtons.find((button) => button.innerText === "50%");
    expect(stage).not.toBeNull();
    expect(at50).not.toBeUndefined();

    vi.spyOn(stage!, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      top: 0,
      right: 800,
      bottom: 600,
      left: 0,
      width: 800,
      height: 600,
      toJSON: () => ({}),
    });
    at50?.click();
    await nextTick();
    document
      .querySelector<HTMLImageElement>(".preview-image")
      ?.dispatchEvent(new Event("load"));
    await nextTick();

    const wheel = wheelEvent(5, 5, -100);
    stage?.dispatchEvent(wheel);

    expect(wheel.defaultPrevented).toBe(false);
    expect(
      document.querySelector<HTMLElement>(".zoom-readout")?.textContent,
    ).toBe("50%");
  });
});
