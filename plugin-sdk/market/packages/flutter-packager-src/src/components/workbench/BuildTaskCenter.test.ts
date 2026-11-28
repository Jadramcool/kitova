// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FlutterProject } from "../../types";
import BuildTaskCenter from "./BuildTaskCenter.vue";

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
    hasAndroid: true,
    hasIos: false,
    hasWindows: true,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: false, repoRoot: null, branch: null, dirty: 0, lastCommit: null },
  };
}

describe("BuildTaskCenter", () => {
  it("starts without accepting a version override", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onStart = vi.fn();
    const app = createApp(BuildTaskCenter, {
      project: project(),
      activeTask: null,
      lines: [],
      sdkPath: "",
      projectVersion: "2.0.0+42",
      onStart,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    const version = root.querySelector<HTMLInputElement>(".field input[readonly]");
    expect(version?.value).toBe("2.0.0+42");

    const startButton = [...root.querySelectorAll<HTMLButtonElement>("button")].find(
      (button) => button.textContent?.includes("按此配置构建"),
    );
    startButton?.click();
    expect(onStart).toHaveBeenCalledWith({
      target: "windows",
      args: ["--release"],
      outputDirectory: "",
    });
  });
});
