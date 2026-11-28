import { describe, expect, it } from "vitest";
import { formatRuntimeVersion, lineNumbers, SCRIPT_EXAMPLES } from "./scriptRunner";

describe("script runner helpers", () => {
  it("counts editor lines including an empty last line", () => {
    expect(lineNumbers("")).toEqual([1]);
    expect(lineNumbers("a\nb\n")).toEqual([1, 2, 3]);
  });

  it("provides an example for every runtime", () => {
    expect(SCRIPT_EXAMPLES.python).toContain("print");
    expect(SCRIPT_EXAMPLES.node).toContain("console.log");
    expect(SCRIPT_EXAMPLES.powershell).toContain("Write-Output");
  });

  it("formats runtime availability", () => {
    expect(
      formatRuntimeVersion({
        id: "python",
        label: "Python",
        available: true,
        version: "Python 3.13.0",
        error: "",
      }),
    ).toBe("Python 3.13.0");
    expect(
      formatRuntimeVersion({
        id: "node",
        label: "Node.js",
        available: false,
        version: "",
        error: "not found",
      }),
    ).toBe("不可用");
  });
});
