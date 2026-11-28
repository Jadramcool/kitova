import { afterEach, describe, expect, it, vi } from "vitest";
import type { ProcessedImage } from "../types";
import { DEFAULT_SETTINGS } from "../types";
import { processImage, saveImageBatch } from "./image-renderer";

function processedImage(name: string): ProcessedImage {
  const blob = new Blob([name], { type: "image/png" });
  return {
    blob,
    url: `blob:${name}`,
    width: 1,
    height: 1,
    size: blob.size,
    format: "image/png",
    name,
    settingsRevision: 0,
  };
}

describe("directory export", () => {
  it("renames files instead of overwriting existing directory entries", async () => {
    const existing = new Set(["photo-min.png", "photo-min-2.png", "photo-min-3.png"]);
    const writes: { name: string; bytes: string }[] = [];
    const target = window as Window & {
      showDirectoryPicker?: () => Promise<unknown>;
    };
    const previous = target.showDirectoryPicker;

    const makeHandle = (name: string) => ({
      createWritable: async () => ({
        write: async (blob: Blob) => {
          writes.push({ name, bytes: await blob.text() });
        },
        close: async () => undefined,
      }),
    });

    target.showDirectoryPicker = async () => ({
      getFileHandle: async (name: string, options: { create: boolean }) => {
        if (!options.create) {
          if (!existing.has(name)) {
            throw new DOMException("Missing file", "NotFoundError");
          }
          return makeHandle(name);
        }
        existing.add(name);
        return makeHandle(name);
      },
    });

    try {
      const mode = await saveImageBatch([
        processedImage("photo-min.png"),
        processedImage("photo-min.png"),
      ]);

      expect(mode).toBe("files");
      expect(writes).toEqual([
        { name: "photo-min-4.png", bytes: "photo-min.png" },
        { name: "photo-min-5.png", bytes: "photo-min.png" },
      ]);
    } finally {
      target.showDirectoryPicker = previous;
    }
  });
});

describe("image processing bounds", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders directly into the bounded output canvas", async () => {
    const canvases: { width: number; height: number }[] = [];
    const drawCalls: unknown[][] = [];
    const context = {
      imageSmoothingEnabled: false,
      imageSmoothingQuality: "low",
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      scale: vi.fn(),
      rotate: vi.fn(),
      fillRect: vi.fn(),
      drawImage: vi.fn((...args: unknown[]) => drawCalls.push(args)),
    };
    const originalCreateElement = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation(
      ((tagName: string, options?: ElementCreationOptions) => {
        if (tagName !== "canvas") return originalCreateElement(tagName, options);
        const canvas = {
          width: 0,
          height: 0,
          getContext: () => context,
          toBlob: (callback: BlobCallback) => {
            callback(new Blob(["output"], { type: "image/png" }));
          },
        };
        canvases.push(canvas);
        return canvas;
      }) as typeof document.createElement,
    );
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:output");

    const result = await processImage(
      new File(["source"], "huge.png", { type: "image/png" }),
      {
        ...DEFAULT_SETTINGS,
        resizeEnabled: true,
        resizeMode: "long-edge",
        resizeLongEdge: 1920,
        transformEnabled: true,
        rotation: 90,
      },
      0,
      1,
      {
        source: {} as CanvasImageSource,
        width: 30_000,
        height: 30_000,
        close: vi.fn(),
      },
    );

    expect(canvases).toHaveLength(1);
    expect(canvases[0]).toMatchObject({ width: 1920, height: 1920 });
    expect(result).toMatchObject({
      width: 1920,
      height: 1920,
      settingsRevision: 1,
    });
    expect(drawCalls).toHaveLength(1);
  });

  it("encodes at maximum quality until compression is enabled", async () => {
    const qualities: number[] = [];
    const context = {
      imageSmoothingEnabled: false,
      imageSmoothingQuality: "low",
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      scale: vi.fn(),
      rotate: vi.fn(),
      fillRect: vi.fn(),
      drawImage: vi.fn(),
    };
    const originalCreateElement = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation(
      ((tagName: string, options?: ElementCreationOptions) => {
        if (tagName !== "canvas") return originalCreateElement(tagName, options);
        return {
          width: 0,
          height: 0,
          getContext: () => context,
          toBlob: (
            callback: BlobCallback,
            _type?: string,
            quality?: number,
          ) => {
            qualities.push(quality ?? 0);
            callback(new Blob(["output"], { type: "image/jpeg" }));
          },
        };
      }) as typeof document.createElement,
    );
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:output");
    const source = {
      source: {} as CanvasImageSource,
      width: 100,
      height: 100,
      close: vi.fn(),
    };

    await processImage(
      new File(["source"], "photo.jpg", { type: "image/jpeg" }),
      {
        ...DEFAULT_SETTINGS,
        format: "jpeg",
        compressionEnabled: false,
        quality: 0.4,
      },
      0,
      0,
      source,
    );
    await processImage(
      new File(["source"], "photo.jpg", { type: "image/jpeg" }),
      {
        ...DEFAULT_SETTINGS,
        format: "jpeg",
        compressionEnabled: true,
        quality: 0.4,
      },
      0,
      0,
      source,
    );

    expect(qualities).toEqual([1, 0.4]);
  });

  it("ignores resize and transform values until their switches are enabled", async () => {
    const canvases: { width: number; height: number }[] = [];
    const context = {
      imageSmoothingEnabled: false,
      imageSmoothingQuality: "low",
      save: vi.fn(),
      restore: vi.fn(),
      translate: vi.fn(),
      scale: vi.fn(),
      rotate: vi.fn(),
      fillRect: vi.fn(),
      drawImage: vi.fn(),
    };
    const originalCreateElement = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation(
      ((tagName: string, options?: ElementCreationOptions) => {
        if (tagName !== "canvas") return originalCreateElement(tagName, options);
        const canvas = {
          width: 0,
          height: 0,
          getContext: () => context,
          toBlob: (callback: BlobCallback) => {
            callback(new Blob(["output"], { type: "image/png" }));
          },
        };
        canvases.push(canvas);
        return canvas;
      }) as typeof document.createElement,
    );
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:output");
    const source = {
      source: {} as CanvasImageSource,
      width: 1200,
      height: 800,
      close: vi.fn(),
    };

    await processImage(
      new File(["source"], "photo.png", { type: "image/png" }),
      {
        ...DEFAULT_SETTINGS,
        resizeMode: "long-edge",
        resizeLongEdge: 300,
        rotation: 90,
        flipX: true,
      },
      0,
      0,
      source,
    );
    await processImage(
      new File(["source"], "photo.png", { type: "image/png" }),
      {
        ...DEFAULT_SETTINGS,
        resizeEnabled: true,
        resizeMode: "long-edge",
        resizeLongEdge: 300,
        transformEnabled: true,
        rotation: 90,
        flipX: true,
      },
      0,
      0,
      source,
    );

    expect(canvases.map(({ width, height }) => ({ width, height }))).toEqual([
      { width: 1200, height: 800 },
      { width: 200, height: 300 },
    ]);
    expect(context.rotate).toHaveBeenNthCalledWith(1, 0);
    expect(context.rotate).toHaveBeenNthCalledWith(2, Math.PI / 2);
  });
});
