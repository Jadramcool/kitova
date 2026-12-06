import { describe, expect, it } from "vitest";
import { isPackagerTab, primaryWorkflows } from "./workflows";

describe("primary Flutter workbench workflows", () => {
  it("keeps the host navigation focused on debug, package, and Git", () => {
    expect(primaryWorkflows.map((workflow) => workflow.id)).toEqual([
      "debug",
      "package",
      "git",
    ]);
    expect(primaryWorkflows.map((workflow) => workflow.label)).toEqual(["调试", "打包", "Git"]);
  });

  it("rejects legacy or unknown host tab ids", () => {
    expect(isPackagerTab("debug")).toBe(true);
    expect(isPackagerTab("project")).toBe(false);
    expect(isPackagerTab("tests")).toBe(false);
    expect(isPackagerTab("installer")).toBe(false);
  });
});
