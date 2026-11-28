import { describe, expect, it } from "vitest";
import { screenScaleClass, screenScaleForPhysicalWidth } from "./displayScale";

describe("display scale", () => {
  it("keeps standard screens at 100%", () => {
    expect(screenScaleForPhysicalWidth(1920)).toBe(1);
    expect(screenScaleClass(1)).toBe("standard");
  });

  it("raises 2K and 4K screens without changing window geometry", () => {
    expect(screenScaleForPhysicalWidth(2560)).toBe(1.12);
    expect(screenScaleForPhysicalWidth(3840)).toBe(1.25);
    expect(screenScaleClass(1.12)).toBe("high");
    expect(screenScaleClass(1.25)).toBe("ultra");
  });

  it("tolerates missing or invalid screen data", () => {
    expect(screenScaleForPhysicalWidth(0)).toBe(1);
    expect(screenScaleForPhysicalWidth(Number.NaN)).toBe(1);
  });
});
