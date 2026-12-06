// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BuildCommand, FlutterProject, TaskSnapshot } from "../types";
import CommandsTab from "./CommandsTab.vue";

const roots: HTMLElement[] = [];
const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  for (const root of roots.splice(0)) root.remove();
});

function project(): FlutterProject {
  return {
    path: "D:\\work\\demo",
    kind: "app",
    name: "demo",
    version: "2.0.0+42",
    description: "",
    hasWindows: true,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: true, repoRoot: null, branch: "main", dirty: 0, lastCommit: null },
  };
}

function task(overrides: Partial<TaskSnapshot> = {}): TaskSnapshot {
  return {
    id: "task-1",
    projectPath: project().path,
    kind: "command",
    target: null,
    command: "flutter pub get",
    sdkPath: null,
    sdkSource: null,
    sdkVersion: null,
    state: "running",
    running: true,
    exitCode: null,
    startedMs: 1,
    elapsedMs: 1200,
    artifact: null,
    outputDirectory: null,
    version: null,
    error: null,
    ...overrides,
  };
}

describe("CommandsTab", () => {
  it("runs the selected repository command and renders its task output", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onRun = vi.fn();
    const command: BuildCommand = { id: "deps", name: "依赖", command: "flutter pub get" };
    const app = createApp(CommandsTab, {
      project: project(),
      commands: [command],
      selectedCommand: command,
      activeTask: task(),
      lines: [{ stream: "stdout", text: "Resolving dependencies" }],
      onRun,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    expect(root.textContent).toContain("Resolving dependencies");
    expect(root.textContent).toContain("停止");
    expect(root.querySelector(".command-output")).not.toBeNull();

    const stoppedApp = createApp(CommandsTab, {
      project: project(),
      commands: [command],
      selectedCommand: command,
      activeTask: null,
      lines: [],
      onRun,
    });
    const stoppedRoot = document.createElement("div");
    document.body.append(stoppedRoot);
    stoppedApp.mount(stoppedRoot);
    roots.push(stoppedRoot);
    apps.push(stoppedApp);
    await nextTick();
    [...stoppedRoot.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "运行命令")
      ?.click();
    expect(onRun).toHaveBeenCalledOnce();
  });
});
