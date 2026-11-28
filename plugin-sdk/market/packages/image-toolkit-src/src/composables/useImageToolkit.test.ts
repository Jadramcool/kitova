import { createApp, defineComponent, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ImageAsset, ImageSettings, ProcessedImage } from "../types";
import { DEFAULT_SETTINGS } from "../types";
import { loadImageSource, processImage, saveImageBatch } from "../lib/image-renderer";
import { useImageToolkit } from "./useImageToolkit";

vi.mock("../lib/image-renderer", () => ({
  loadImageSource: vi.fn(),
  processImage: vi.fn(),
  saveImageBatch: vi.fn(),
}));

const processImageMock = vi.mocked(processImage);
const saveImageBatchMock = vi.mocked(saveImageBatch);
const loadImageSourceMock = vi.mocked(loadImageSource);

function asset(settingsRevision?: number): ImageAsset {
  return {
    id: "asset-1",
    file: new File(["source"], "photo.png", { type: "image/png" }),
    name: "photo.png",
    previewUrl: "blob:source",
    width: 100,
    height: 100,
    size: 6,
    type: "image/png",
    selected: true,
    status: "ready",
    error: "",
    result: settingsRevision === undefined ? null : processedResult(settingsRevision),
    livePreview: null,
  };
}

function processedResult(settingsRevision: number): ProcessedImage {
  const blob = new Blob(["result"], { type: "image/png" });
  return {
    blob,
    url: `blob:result-${settingsRevision}`,
    width: 100,
    height: 100,
    size: blob.size,
    format: "image/png",
    name: "photo-min.png",
    settingsRevision,
  };
}

describe("image toolkit processing revisions", () => {
  let app: ReturnType<typeof createApp> | null = null;
  let kit: ReturnType<typeof useImageToolkit>;

  beforeEach(async () => {
    localStorage.clear();
    loadImageSourceMock.mockReset();
    processImageMock.mockReset();
    processImageMock.mockResolvedValue(processedResult(0));
    saveImageBatchMock.mockReset();
    const root = document.createElement("div");
    app = createApp(
      defineComponent({
        setup() {
          kit = useImageToolkit();
          return () => null;
        },
      }),
    );
    app.mount(root);
    await kit.hydrateSettings();
    await nextTick();
  });

  afterEach(() => {
    app?.unmount();
    app = null;
    vi.useRealTimers();
    document.body.innerHTML = "";
  });

  it("uses a settings snapshot and keeps mid-process changes stale", async () => {
    let resolveFirst!: (result: ProcessedImage) => void;
    let capturedSettings!: ImageSettings;
    processImageMock.mockImplementationOnce(
      async (_file, settings, _index, settingsRevision) => {
        capturedSettings = settings;
        return new Promise((resolve) => {
          resolveFirst = (result) => resolve({ ...result, settingsRevision });
        });
      },
    );
    kit.images.value = [asset()];

    const pending = kit.processImages("all");
    await vi.waitFor(() => expect(processImageMock).toHaveBeenCalledOnce());
    kit.settings.format = "webp";
    await nextTick();
    resolveFirst(processedResult(0));
    await pending;

    expect(capturedSettings.format).toBe("keep");
    expect(kit.images.value[0].result?.format).toBe("image/png");
    expect(kit.dirty.value).toBe(true);
    expect(kit.canExport.value).toBe(false);
  });

  it("restores crop geometry without reopening crop mode", async () => {
    localStorage.setItem(
      "kitova.image-toolkit.settings",
      JSON.stringify({
        ...structuredClone(DEFAULT_SETTINGS),
        cropEnabled: true,
        compressionEnabled: true,
        resizeEnabled: true,
        transformEnabled: true,
        cropAspect: "1:1",
        crop: { x: 0.1, y: 0.2, width: 0.6, height: 0.7 },
      }),
    );

    await kit.hydrateSettings();

    expect(kit.settings.cropEnabled).toBe(false);
    expect(kit.settings.compressionEnabled).toBe(false);
    expect(kit.settings.resizeEnabled).toBe(false);
    expect(kit.settings.transformEnabled).toBe(false);
    expect(kit.settings.cropAspect).toBe("1:1");
    expect(kit.settings.crop).toEqual({
      x: 0.1,
      y: 0.2,
      width: 0.6,
      height: 0.7,
    });
  });

  it("only enables export when every selected result matches the current settings", async () => {
    kit.images.value = [asset(0)];
    kit.settings.format = "webp";
    await nextTick();
    expect(kit.canExport.value).toBe(false);

    processImageMock.mockImplementation(
      async (_file, settings, _index, settingsRevision) => ({
        ...processedResult(settingsRevision),
        format: settings.format === "webp" ? "image/webp" : "image/png",
        name: settings.format === "webp" ? "photo-min.webp" : "photo-min.png",
      }),
    );
    await kit.processImages("selected");

    expect(kit.dirty.value).toBe(false);
    expect(kit.canExport.value).toBe(true);
  });

  it("does not let a newly processed selection hide stale unselected results", async () => {
    const fresh = asset();
    const stale = {
      ...asset(0),
      id: "asset-2",
      name: "other.png",
      selected: false,
    };
    kit.images.value = [fresh, stale];
    kit.settings.format = "webp";
    await nextTick();
    processImageMock.mockImplementation(
      async (_file, _settings, _index, settingsRevision) => processedResult(settingsRevision),
    );

    await kit.processImages("selected");
    expect(kit.canExport.value).toBe(true);

    kit.images.value[1].selected = true;
    await nextTick();
    expect(kit.canExport.value).toBe(false);
  });

  it("locks queue mutations while processing", async () => {
    let finish!: (result: ProcessedImage) => void;
    processImageMock.mockImplementation(
      (_file, _settings, _index, settingsRevision) =>
        new Promise((resolve) => {
          finish = (result) => resolve({ ...result, settingsRevision });
        }),
    );
    kit.images.value = [asset()];

    const pending = kit.processImages("all");
    await vi.waitFor(() => expect(kit.processing.value).toBe(true));

    expect(kit.canAdd.value).toBe(false);
    expect(kit.canProcess.value).toBe(false);
    expect(kit.canExport.value).toBe(false);

    kit.removeImage("asset-1");
    kit.clearAll();
    await kit.addFiles([new File(["more"], "more.png", { type: "image/png" })]);

    expect(kit.images.value).toHaveLength(1);
    expect(kit.notice.value).toBe("正在处理图片，请稍候");

    finish(processedResult(0));
    await pending;
    expect(kit.processing.value).toBe(false);
    expect(kit.canAdd.value).toBe(true);
  });

  it("constrains a preset chosen before import to the first image", async () => {
    loadImageSourceMock.mockResolvedValue({
      source: {} as CanvasImageSource,
      width: 1200,
      height: 800,
      close: vi.fn(),
    });
    kit.settings.cropEnabled = true;
    kit.chooseCropAspect("1:1");
    expect(kit.settings.crop).toEqual({ x: 0, y: 0, width: 1, height: 1 });

    await kit.addFiles([new File(["image"], "landscape.svg", { type: "image/svg+xml" })]);
    await nextTick();

    expect(kit.settings.crop.x).toBeCloseTo(1 / 6);
    expect(kit.settings.crop.y).toBeCloseTo(0);
    expect(kit.settings.crop.width).toBeCloseTo(2 / 3);
    expect(kit.settings.crop.height).toBeCloseTo(1);
  });

  it("reapplies the active aspect when switching images", async () => {
    loadImageSourceMock
      .mockResolvedValueOnce({
        source: {} as CanvasImageSource,
        width: 1200,
        height: 800,
        close: vi.fn(),
      })
      .mockResolvedValueOnce({
        source: {} as CanvasImageSource,
        width: 800,
        height: 1200,
        close: vi.fn(),
      });
    kit.settings.cropEnabled = true;
    kit.chooseCropAspect("1:1");
    await kit.addFiles([new File(["one"], "one.svg", { type: "image/svg+xml" })]);
    await kit.addFiles([new File(["two"], "two.svg", { type: "image/svg+xml" })]);

    const portrait = kit.images.value[1];
    kit.selectImage(portrait.id);
    await nextTick();

    const pixelWidth = kit.settings.crop.width * portrait.width;
    const pixelHeight = kit.settings.crop.height * portrait.height;
    expect(pixelWidth).toBeCloseTo(pixelHeight, 5);
    expect(pixelWidth).toBeCloseTo((portrait.width * 2) / 3, 5);
  });

  it("only enables quality when JPEG or WebP output is possible", async () => {
    kit.images.value = [asset()];
    await nextTick();
    expect(kit.settings.compressionEnabled).toBe(false);
    expect(kit.settings.format).toBe("keep");
    expect(kit.qualityEnabled.value).toBe(false);

    kit.settings.compressionEnabled = true;
    kit.images.value[0].type = "image/webp";
    await nextTick();
    expect(kit.qualityEnabled.value).toBe(true);

    kit.settings.format = "png";
    await nextTick();
    expect(kit.qualityEnabled.value).toBe(false);

    kit.settings.format = "jpeg";
    await nextTick();
    expect(kit.qualityEnabled.value).toBe(true);
  });

  it("keeps launcher presets scoped to their target operation", () => {
    kit.settings.rotation = 90;
    kit.settings.flipX = true;
    kit.settings.cropEnabled = true;
    kit.settings.watermarkEnabled = true;
    kit.settings.resizeMode = "exact";

    kit.applyActionPreset("convert-images");

    expect(kit.settings.format).toBe("webp");
    expect(kit.settings.compressionEnabled).toBe(false);
    expect(kit.settings.resizeEnabled).toBe(false);
    expect(kit.settings.transformEnabled).toBe(false);
    expect(kit.settings.resizeMode).toBe("none");
    expect(kit.settings.rotation).toBe(0);
    expect(kit.settings.flipX).toBe(false);
    expect(kit.settings.cropEnabled).toBe(false);
    expect(kit.settings.watermarkEnabled).toBe(false);
  });

  it("enables the size switch for the resize launcher action", () => {
    kit.applyActionPreset("resize-images");

    expect(kit.settings.resizeEnabled).toBe(true);
    expect(kit.settings.resizeMode).toBe("long-edge");
    expect(kit.settings.transformEnabled).toBe(false);
    expect(kit.settings.compressionEnabled).toBe(false);
  });

  it("generates a debounced live preview that follows setting changes", async () => {
    vi.useFakeTimers();
    processImageMock.mockImplementation(
      async (_file, settings, _index, settingsRevision) => ({
        ...processedResult(settingsRevision),
        url: `blob:preview-${settingsRevision}-${settings.format}`,
        format: settings.format === "webp" ? "image/webp" : "image/png",
      }),
    );
    kit.images.value = [asset()];

    kit.selectImage("asset-1");
    await vi.advanceTimersByTimeAsync(179);
    expect(processImageMock).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    expect(processImageMock).toHaveBeenCalledOnce();
    expect(kit.selectedLivePreview.value?.format).toBe("image/png");
    expect(kit.selectedDisplayIsLivePreview.value).toBe(true);
    expect(kit.selectedDisplayIsStale.value).toBe(false);
    expect(kit.livePreviewing.value).toBe(false);

    kit.settings.format = "webp";
    await nextTick();
    expect(kit.livePreviewing.value).toBe(true);
    expect(kit.selectedDisplayIsStale.value).toBe(true);

    await vi.advanceTimersByTimeAsync(180);
    expect(processImageMock).toHaveBeenCalledTimes(2);
    expect(kit.selectedLivePreview.value?.format).toBe("image/webp");
    expect(kit.selectedDisplayIsStale.value).toBe(false);
  });

  it("ignores an older live preview response that finishes late", async () => {
    vi.useFakeTimers();
    const pending: {
      format: ImageSettings["format"];
      revision: number;
      resolve: (result: ProcessedImage) => void;
    }[] = [];
    processImageMock.mockImplementation(
      (_file, settings, _index, settingsRevision) =>
        new Promise((resolve) => {
          pending.push({
            format: settings.format,
            revision: settingsRevision,
            resolve: (result) => resolve({ ...result, settingsRevision }),
          });
        }),
    );
    kit.images.value = [asset()];

    kit.selectImage("asset-1");
    await vi.advanceTimersByTimeAsync(180);
    expect(pending.map((item) => item.format)).toEqual(["keep"]);

    kit.settings.format = "webp";
    await nextTick();
    await vi.advanceTimersByTimeAsync(180);
    expect(pending.map((item) => item.format)).toEqual(["keep", "webp"]);

    pending[1].resolve({
      ...processedResult(pending[1].revision),
      url: "blob:new-preview",
      format: "image/webp",
    });
    await nextTick();
    pending[0].resolve({
      ...processedResult(0),
      url: "blob:old-preview",
      format: "image/png",
    });
    await nextTick();

    expect(kit.selectedLivePreview.value?.url).toBe("blob:new-preview");
    expect(kit.selectedDisplayIsStale.value).toBe(false);
  });
});
