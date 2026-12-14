import { describe, expect, it } from "vitest";

import { compareSemver, parseSemver } from "./semver";

describe("compareSemver", () => {
  it("按数值比较核心版本，而不是字符串", () => {
    expect(compareSemver("0.10.0", "0.2.0")).toBe(1);
    expect(compareSemver("2.0.0", "10.0.0")).toBe(-1);
    expect(compareSemver("1.2.3", "1.2.3")).toBe(0);
  });

  it("正确处理预发布版本", () => {
    expect(compareSemver("1.0.0-beta.1", "1.0.0")).toBe(-1);
    expect(compareSemver("1.0.0", "1.0.0-beta.1")).toBe(1);
    expect(compareSemver("1.0.0-beta.2", "1.0.0-beta.1")).toBe(1);
    expect(compareSemver("1.0.0-beta.10", "1.0.0-beta.2")).toBe(1);
    expect(compareSemver("1.0.0-alpha", "1.0.0-beta")).toBe(-1);
    expect(compareSemver("1.0.0-beta", "1.0.0-beta.1")).toBe(-1);
  });

  it("忽略构建元数据", () => {
    expect(compareSemver("1.0.0+build.1", "1.0.0+build.2")).toBe(0);
  });

  it("非法版本返回 null", () => {
    expect(compareSemver("next", "1.0.0")).toBeNull();
    expect(compareSemver("1.0", "1.0.0")).toBeNull();
    expect(compareSemver("1.0.0-", "1.0.0")).toBeNull();
  });
});

describe("parseSemver", () => {
  it("拆分核心版本与预发布标识", () => {
    expect(parseSemver(" 0.2.0-beta.3+build ")).toEqual({
      major: 0,
      minor: 2,
      patch: 0,
      prerelease: ["beta", "3"],
    });
  });
});
