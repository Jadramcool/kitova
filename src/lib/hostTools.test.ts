import { describe, expect, it } from "vitest";
import { hostToolRoute, hostToolViewForHash } from "./hostTools";

describe("host tool window registry", () => {
  it("parses window hash routes", () => {
    expect(hostToolRoute("#/timer")).toBe("timer");
    expect(hostToolRoute("#/system-info?x=1")).toBe("system-info");
    expect(hostToolRoute("#/quick-note#section")).toBe("quick-note");
    expect(hostToolRoute("")).toBe("");
  });

  it("resolves every known host tool window", () => {
    for (const key of ["clipboard", "quick-note", "timer", "script-runner", "system-info"]) {
      expect(hostToolViewForHash(`#/${key}`)).not.toBeNull();
    }
  });

  it("does not treat shell pages as host tool windows", () => {
    expect(hostToolViewForHash("#/plugins")).toBeNull();
    expect(hostToolViewForHash("#/toolbox")).toBeNull();
    expect(hostToolViewForHash("#/quick")).toBeNull();
  });
});
