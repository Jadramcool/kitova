import { createApp, defineComponent, nextTick, reactive, ref } from "vue";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS } from "../types";
import { useImagePreviewMode } from "./useImagePreviewMode";

describe("image preview mode", () => {
  let app: ReturnType<typeof createApp> | null = null;

  beforeEach(() => {
    document.body.innerHTML = "";
  });

  afterEach(() => {
    app?.unmount();
    app = null;
  });

  function mountMode(initiallyAvailable = false) {
    const settings = reactive(structuredClone(DEFAULT_SETTINGS));
    const imageId = ref("image-1");
    const hasResult = ref(initiallyAvailable);
    let preview!: ReturnType<typeof useImagePreviewMode>;
    const root = document.createElement("div");
    document.body.append(root);
    app = createApp(
      defineComponent({
        setup() {
          preview = useImagePreviewMode({
            settings,
            imageId: () => imageId.value,
            hasResult: () => hasResult.value,
          });
          return () => null;
        },
      }),
    );
    app.mount(root);
    return { settings, imageId, hasResult, preview };
  }

  it("moves to the result after a setting edit", async () => {
    const { settings, preview } = mountMode();
    settings.rotation = 90;
    await nextTick();
    expect(preview.mode.value).toBe("result");
  });

  it("keeps the original visible while applying an entry preset", async () => {
    const { settings, preview } = mountMode(true);
    preview.chooseMode("result");

    preview.applyPreset(() => {
      settings.compressionLevel = "balanced";
      settings.quality = 0.8;
    });
    await nextTick();

    expect(preview.mode.value).toBe("before");

    settings.rotation = 90;
    await nextTick();
    expect(preview.mode.value).toBe("result");
  });

  it("moves other edits to the result even when crop is enabled", async () => {
    const { settings, preview } = mountMode();
    settings.cropEnabled = true;
    await nextTick();
    settings.rotation = 90;
    await nextTick();
    expect(preview.mode.value).toBe("result");
  });

  it("keeps the original visible only while a crop is actively changing", async () => {
    const { settings, preview } = mountMode();
    preview.beginCropEdit();
    settings.crop = { x: 0.1, y: 0.1, width: 0.8, height: 0.8 };
    await nextTick();
    expect(preview.mode.value).toBe("before");

    preview.finishCrop();
    expect(preview.mode.value).toBe("result");
  });

  it("toggles compare independently from original and result", () => {
    const { preview } = mountMode(true);
    preview.chooseMode("result");
    preview.toggleCompare();
    expect(preview.mode.value).toBe("split");
    preview.toggleCompare();
    expect(preview.mode.value).toBe("result");
  });

  it("allows temporary original preview only outside the original mode", () => {
    const { preview } = mountMode(true);
    expect(preview.beginPeek()).toBe(false);
    preview.chooseMode("result");
    expect(preview.beginPeek()).toBe(true);
    expect(preview.spacePeeking.value).toBe(true);
    preview.endPeek();
    expect(preview.spacePeeking.value).toBe(false);
  });
});
