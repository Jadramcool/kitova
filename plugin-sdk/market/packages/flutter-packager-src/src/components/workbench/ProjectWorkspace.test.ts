// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import { defaultPackagingEnvironments } from "../../lib/model";
import type { FlutterProject, InstallerFile } from "../../types";
import ProjectWorkspace from "./ProjectWorkspace.vue";

const roots: HTMLElement[] = [];
const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  for (const root of roots.splice(0)) root.remove();
});

function artifact(name: string, modifiedMs: number): InstallerFile {
  return {
    path: `D:\\work\\demo\\build\\${name}`,
    name,
    size: 1024,
    modifiedMs,
    kind: "apk",
  };
}

function project(): FlutterProject {
  return {
    path: "D:\\work\\demo",
    kind: "app",
    name: "demo",
    version: "2.0.0+42",
    description: "",
    hasAndroid: true,
    hasIos: false,
    hasWindows: false,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [artifact("old.apk", 1), artifact("new.apk", 2)],
    git: { isRepo: true, repoRoot: null, branch: "main", dirty: 0, lastCommit: null },
  };
}

describe("ProjectWorkspace", () => {
  it("summarizes the latest packaging artifact from pubspec-backed project state", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const app = createApp(ProjectWorkspace, {
      project: project(),
      devices: [],
      loading: false,
      selectedDeviceId: "",
      selectedDevice: null,
      launchImport: null,
      launchImportLoading: false,
      launchImportError: "",
      selectedLaunchConfigId: "",
      environmentProfiles: defaultPackagingEnvironments(),
      sessionEnv: {},
      noDebug: false,
      stopOnEntry: false,
      runViaFlutter: true,
      customTool: "",
      mode: "debug",
      program: "",
      args: "",
      programArgs: "",
      request: "launch",
      attachUri: "",
      environment: "",
      autoHotReload: false,
      sdkPath: "",
      sdks: [],
      addingSdk: false,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    const labels = [...root.querySelectorAll<HTMLElement>(".summary-list dt")];
    const values = [...root.querySelectorAll<HTMLElement>(".summary-list dd")];
    const versionIndex = labels.findIndex((item) => item.textContent?.includes("工程版本"));
    const artifactIndex = labels.findIndex((item) => item.textContent?.includes("打包产物"));
    expect(values[versionIndex]?.textContent).toContain("2.0.0+42");
    expect(values[artifactIndex]?.textContent).toContain("2 个 · APK");
    expect(values[artifactIndex]?.title).toBe("new.apk");
    const environmentField = [...root.querySelectorAll<HTMLElement>("label.field")].find(
      (item) => item.querySelector(":scope > span")?.textContent?.includes("运行环境"),
    );
    const environmentOptions = [
      ...(environmentField?.querySelectorAll<HTMLOptionElement>("select option") ?? []),
    ].map((option) => option.textContent?.trim());
    expect(environmentOptions).toContain("生产 (prod)");
    expect(environmentOptions).toContain("测试 (qa)");
  });
});
