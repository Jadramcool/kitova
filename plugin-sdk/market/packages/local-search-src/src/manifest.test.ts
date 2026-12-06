import { describe, expect, it } from "vitest";
import manifest from "../plugin.json";

describe("local search manifest", () => {
  it("declares the standalone launcher provider page in v0.5.0", () => {
    expect(manifest.version).toBe("0.5.0");
    expect(manifest.entry).toBe("index.html");
    expect(manifest.launcherProvider).toEqual({ entry: "provider.html" });
  });

  it("keeps launcher:provide on both the plugin and feature scopes", () => {
    expect(manifest.permissions).toContain("launcher:provide");
    expect(manifest.features).toHaveLength(1);
    expect(manifest.features[0]?.permissions).toContain("launcher:provide");
  });
});
