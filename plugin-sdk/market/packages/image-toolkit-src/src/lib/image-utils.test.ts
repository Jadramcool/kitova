import { describe, expect, it } from "vitest";
import {
  buildOutputName,
  centeredCropForAspect,
  computeDrawRect,
  computeTargetSize,
  constrainCropToAspect,
  cropFromPoints,
  extensionForMime,
  normalizeSettings,
  resolveMime,
  uniqueFileNames,
} from "./image-utils";
import { COMPRESSION_LEVEL_QUALITY, DEFAULT_SETTINGS } from "../types";

describe("image crop geometry", () => {
  it("centers the largest crop for a target aspect ratio", () => {
    expect(centeredCropForAspect("1:1", 1920, 1080)).toEqual({
      x: 0.21875,
      y: 0,
      width: 0.5625,
      height: 1,
    });
  });

  it("returns the full image for free crop", () => {
    expect(centeredCropForAspect("free", 800, 600)).toEqual({
      x: 0,
      y: 0,
      width: 1,
      height: 1,
    });
  });

  it("constrains a dragged crop while keeping its center", () => {
    const crop = constrainCropToAspect(
      { x: 0.1, y: 0.1, width: 0.8, height: 0.8 },
      "16:9",
      1600,
      900,
    );
    expect(crop.width).toBeCloseTo(0.8);
    expect(crop.height).toBeCloseTo(0.8);
    expect(crop.x).toBeCloseTo(0.1);
    expect(crop.y).toBeCloseTo(0.1);
  });

  it("normalizes dragged points regardless of direction", () => {
    const crop = cropFromPoints({ x: 0.8, y: 0.7 }, { x: 0.2, y: 0.1 });
    expect(crop.x).toBeCloseTo(0.2);
    expect(crop.y).toBeCloseTo(0.1);
    expect(crop.width).toBeCloseTo(0.6);
    expect(crop.height).toBeCloseTo(0.6);
  });
});

describe("target dimensions", () => {
  const defaults = {
    resizeMode: "none" as const,
    resizePercent: 100,
    resizeLongEdge: 1920,
    resizeWidth: 1920,
    resizeHeight: 1080,
    allowUpscale: false,
  };

  it("does not upscale a long-edge resize by default", () => {
    expect(computeTargetSize(1200, 800, { ...defaults, resizeMode: "long-edge" })).toEqual({
      width: 1200,
      height: 800,
    });
  });

  it("scales down a long-edge resize", () => {
    expect(computeTargetSize(3840, 2160, { ...defaults, resizeMode: "long-edge" })).toEqual({
      width: 1920,
      height: 1080,
    });
  });

  it("allows percentage upscale when requested", () => {
    expect(
      computeTargetSize(1000, 500, {
        ...defaults,
        resizeMode: "percent",
        resizePercent: 200,
        allowUpscale: true,
      }),
    ).toEqual({ width: 2000, height: 1000 });
  });

  it("uses exact canvas dimensions", () => {
    expect(
      computeTargetSize(4000, 3000, {
        ...defaults,
        resizeMode: "exact",
        resizeWidth: 1200,
        resizeHeight: 628,
      }),
    ).toEqual({ width: 1200, height: 628 });
  });

  it("applies a tighter preview output limit without changing aspect ratio", () => {
    expect(
      computeTargetSize(4000, 3000, {
        ...defaults,
        maxDimension: 2048,
        maxPixels: 4_000_000,
      }),
    ).toEqual({ width: 2048, height: 1536 });
  });
});

describe("output format and names", () => {
  it("keeps known source formats and falls back to png", () => {
    expect(resolveMime("keep", "image/jpeg")).toBe("image/jpeg");
    expect(resolveMime("keep", "image/webp")).toBe("image/webp");
    expect(resolveMime("keep", "image/gif")).toBe("image/png");
    expect(extensionForMime("image/jpeg")).toBe("jpg");
  });

  it("builds suffix, template and sequence names", () => {
    const base = {
      sourceName: "photo.original.png",
      index: 2,
      width: 1280,
      height: 720,
      mime: "image/webp",
      nameSuffix: "-min",
      nameTemplate: "{name}-{width}x{height}-{index}",
      sequenceStart: 10,
    };
    expect(buildOutputName({ ...base, namingMode: "suffix" })).toBe("photo.original-min.webp");
    expect(buildOutputName({ ...base, namingMode: "template" })).toBe(
      "photo.original-1280x720-012.webp",
    );
    expect(buildOutputName({ ...base, namingMode: "sequence" })).toBe("012.webp");
  });

  it("sanitizes Windows-invalid filename characters", () => {
    expect(
      buildOutputName({
        sourceName: "a<b>.png",
        index: 0,
        width: 1,
        height: 1,
        mime: "image/png",
        namingMode: "suffix",
        nameSuffix: ":demo?",
        nameTemplate: "",
        sequenceStart: 1,
      }),
    ).toBe("a-b--demo-.png");
  });

  it("protects Windows reserved names and bounds oversized stems", () => {
    expect(
      buildOutputName({
        sourceName: "CON.svg",
        index: 0,
        width: 1,
        height: 1,
        mime: "image/png",
        namingMode: "template",
        nameSuffix: "",
        nameTemplate: "{name}",
        sequenceStart: 1,
      }),
    ).toBe("CON_.png");
    expect(
      buildOutputName({
        sourceName: `${"a".repeat(400)}.png`,
        index: 0,
        width: 1,
        height: 1,
        mime: "image/png",
        namingMode: "suffix",
        nameSuffix: "-min",
        nameTemplate: "",
        sequenceStart: 1,
      }).length,
    ).toBeLessThan(240);
  });

  it("deduplicates names case-insensitively", () => {
    expect(uniqueFileNames(["A.png", "a.png", "A-2.png"])).toEqual([
      "A.png",
      "a-2.png",
      "A-2-2.png",
    ]);
  });
});

describe("composition helpers", () => {
  it("computes contain and cover rectangles", () => {
    expect(computeDrawRect(1000, 500, 400, 400, "contain")).toEqual({
      x: 0,
      y: 100,
      width: 400,
      height: 200,
    });
    expect(computeDrawRect(1000, 500, 400, 400, "cover")).toEqual({
      x: -200,
      y: 0,
      width: 800,
      height: 400,
    });
  });

  it("normalizes persisted settings and clamps unsafe values", () => {
    const settings = normalizeSettings({
      quality: 9,
      resizePercent: 0,
      crop: { x: 0.95, y: 0.9, width: 0.8, height: 0.8 },
      watermarkOpacity: 0,
    });
    expect(settings.quality).toBe(1);
    expect(settings.resizeEnabled).toBe(false);
    expect(settings.transformEnabled).toBe(false);
    expect(settings.resizePercent).toBe(1);
    expect(settings.watermarkOpacity).toBe(0.05);
    expect(settings.crop.x).toBeCloseTo(0.95);
    expect(settings.crop.y).toBeCloseTo(0.9);
    expect(settings.crop.width).toBeCloseTo(0.05);
    expect(settings.crop.height).toBeCloseTo(0.1);
    expect(settings.format).toBe(DEFAULT_SETTINGS.format);
  });

  it("falls back when persisted settings contain invalid runtime values", () => {
    const settings = normalizeSettings({
      format: "gif",
      quality: "invalid",
      rotation: 45,
      cropAspect: "2:1",
      crop: "invalid",
      watermarkPosition: "outside",
      watermarkColor: "red",
      backgroundColor: "#12GG00",
      namingMode: "random",
      sequenceStart: -10,
    });

    expect(settings.format).toBe(DEFAULT_SETTINGS.format);
    expect(settings.quality).toBe(DEFAULT_SETTINGS.quality);
    expect(settings.rotation).toBe(DEFAULT_SETTINGS.rotation);
    expect(settings.cropAspect).toBe(DEFAULT_SETTINGS.cropAspect);
    expect(settings.crop).toEqual(DEFAULT_SETTINGS.crop);
    expect(settings.watermarkPosition).toBe(DEFAULT_SETTINGS.watermarkPosition);
    expect(settings.watermarkColor).toBe(DEFAULT_SETTINGS.watermarkColor);
    expect(settings.backgroundColor).toBe(DEFAULT_SETTINGS.backgroundColor);
    expect(settings.namingMode).toBe(DEFAULT_SETTINGS.namingMode);
    expect(settings.sequenceStart).toBe(0);
  });

  it("normalizes compression presets and preserves custom quality", () => {
    expect(
      normalizeSettings({
        compressionLevel: "strong",
        quality: 0.2,
      }).quality,
    ).toBe(COMPRESSION_LEVEL_QUALITY.strong);
    expect(
      normalizeSettings({
        compressionLevel: "custom",
        quality: 0.73,
      }).quality,
    ).toBeCloseTo(0.73);
    expect(normalizeSettings({ quality: 0.73 })).toMatchObject({
      compressionLevel: "custom",
      quality: 0.73,
    });
  });

  it("keeps resize and transform switches compatible with stored settings", () => {
    expect(
      normalizeSettings({
        resizeEnabled: true,
        resizeMode: "long-edge",
        transformEnabled: true,
        rotation: 90,
        flipX: true,
      }),
    ).toMatchObject({
      resizeEnabled: true,
      resizeMode: "long-edge",
      transformEnabled: true,
      rotation: 90,
      flipX: true,
    });
  });
});
