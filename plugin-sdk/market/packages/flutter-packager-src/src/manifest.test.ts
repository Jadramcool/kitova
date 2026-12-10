import { describe, expect, it } from "vitest";
import manifest from "../plugin.json";

describe("Flutter Packager plugin manifest", () => {
  it("publishes the focused 2.2 Flutter workbench", () => {
    expect(manifest.version).toBe("2.2.0");
    expect(manifest.description).toContain("调试");
    expect(manifest.description).toContain("ADB");
    expect(manifest.description).toContain("打包");
    expect(manifest.description).toContain("Git");
  });

  it("exposes only the single workspace module in the toolbox", () => {
    expect(manifest.features).toHaveLength(1);
    expect(manifest.features[0]).toMatchObject({
      id: "workspace",
      kind: "module",
      entry: manifest.entry,
    });
  });
});
