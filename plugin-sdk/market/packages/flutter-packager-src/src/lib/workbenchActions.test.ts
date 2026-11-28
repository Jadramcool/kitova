import { describe, expect, it } from "vitest";
import { resolvePrimaryAction, type PrimaryActionInput } from "./workbenchActions";

function input(overrides: Partial<PrimaryActionInput> = {}): PrimaryActionInput {
  return {
    tab: "project",
    isWorkspace: false,
    isApp: true,
    sessionActive: false,
    sessionStopping: false,
    taskRunning: false,
    packaging: false,
    defaultBuildName: "Windows Release",
    testRunning: false,
    testLoading: false,
    testFileCount: 2,
    gitRepo: true,
    gitBusy: false,
    selectedCommandName: "Build",
    projectVersion: "2.0.0+42",
    platform: "android",
    platformAvailable: true,
    hostSupportsPlatform: true,
    ...overrides,
  };
}

describe("resolvePrimaryAction", () => {
  it("uses a danger stop action for an active run tab", () => {
    expect(resolvePrimaryAction(input({ tab: "run", sessionActive: true }))).toMatchObject({
      label: "停止会话",
      tone: "danger",
    });
  });

  it("blocks packaging when pubspec version is missing", () => {
    expect(
      resolvePrimaryAction(input({ tab: "installer", projectVersion: "" })),
    ).toMatchObject({
      disabled: true,
      title: "请先在 pubspec.yaml 中声明 version",
    });
  });

  it("keeps test and Git actions visible with current state", () => {
    expect(resolvePrimaryAction(input({ tab: "tests" }))).toMatchObject({
      label: "运行全部测试",
      disabled: false,
      title: "运行 2 个测试文件",
    });
    expect(resolvePrimaryAction(input({ tab: "git", gitRepo: false }))).toMatchObject({
      label: "Push",
      disabled: true,
    });
  });
});
