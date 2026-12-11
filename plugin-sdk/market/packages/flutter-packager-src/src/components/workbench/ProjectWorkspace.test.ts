// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import { defaultPackagingEnvironments } from "../../lib/model";
import type { FlutterProject } from "../../types";
import ProjectWorkspace from "./ProjectWorkspace.vue";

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
    hasWindows: false,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: true, repoRoot: null, branch: "main", dirty: 0, lastCommit: null },
  };
}

describe("ProjectWorkspace", () => {
  it("keeps project status out of a duplicate aside and collapses advanced launch fields", async () => {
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
      adbStatus: null,
      adbBusy: false,
      adbBusyAction: "",
      adbError: "",
      adbMessage: "",
      adbOutput: "",
      adbQrSession: null,
      adbQrState: "idle",
      adbQrService: null,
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

    expect(root.querySelector(".adb-trigger")?.textContent).toContain("ADB 无线");
    expect(root.querySelector(".project-summary")).toBeNull();
    expect(root.querySelector(".summary-list")).toBeNull();
    const advanced = root.querySelector<HTMLDetailsElement>("details.advanced-config");
    expect(advanced).not.toBeNull();
    expect(advanced?.open).toBe(false);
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
