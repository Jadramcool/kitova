import { describe, expect, it } from "vitest";
import manifest from "../plugin.json";

describe("local search manifest", () => {
  it("declares the native launcher provider and keep-alive sidecar in v0.6.0", () => {
    expect(manifest.version).toBe("0.6.0");
    expect(manifest.minHostVersion).toBe("0.2.0");
    expect(manifest.entry).toBe("index.html");
    expect(manifest.launcherProvider).toEqual({ native: true });
    expect(manifest.native).toEqual({
      command: "native/local-search-sidecar.exe",
      args: [],
      keepAlive: true,
    });
  });

  it("keeps launcher:provide on both the plugin and feature scopes", () => {
    expect(manifest.permissions).toContain("launcher:provide");
    expect(manifest.permissions).toContain("native");
    expect(manifest.features).toHaveLength(1);
    expect(manifest.features[0]?.permissions).toContain("launcher:provide");
  });
});
