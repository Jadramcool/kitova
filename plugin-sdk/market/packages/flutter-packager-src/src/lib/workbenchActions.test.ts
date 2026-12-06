import { describe, expect, it } from "vitest";
import { resolvePrimaryAction, type PrimaryActionInput } from "./workbenchActions";

function input(overrides: Partial<PrimaryActionInput> = {}): PrimaryActionInput {
  return {
    tab: "debug",
    debugView: "config",
    isWorkspace: false,
    isApp: true,
    sessionActive: false,
    sessionStopping: false,
    taskRunning: false,
    packaging: false,
    projectVersion: "2.0.0+42",
    platform: "android",
    platformAvailable: true,
    hostSupportsPlatform: true,
    ...overrides,
  };
}

describe("resolvePrimaryAction", () => {
  it("uses a danger stop action for an active debug session", () => {
    expect(
      resolvePrimaryAction(input({ tab: "debug", debugView: "session", sessionActive: true })),
    ).toMatchObject({
      label: "停止调试",
      tone: "danger",
    });
  });

  it("blocks packaging when pubspec version is missing", () => {
    expect(
      resolvePrimaryAction(input({ tab: "package", projectVersion: "" })),
    ).toMatchObject({
      disabled: true,
      title: "请先在 pubspec.yaml 中声明 version",
    });
  });

  it("keeps tests and Git in local workspaces without a global primary action", () => {
    expect(resolvePrimaryAction(input({ tab: "debug", debugView: "tests" }))).toBeNull();
    expect(resolvePrimaryAction(input({ tab: "git" }))).toBeNull();
  });
});
