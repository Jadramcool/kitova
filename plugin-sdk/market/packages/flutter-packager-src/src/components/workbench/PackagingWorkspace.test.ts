// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  FlutterProject,
  InstallerConfig,
  InstallerFile,
  PackageJobPoll,
} from "../../types";
import PackagingWorkspace from "./PackagingWorkspace.vue";

const mounted: HTMLElement[] = [];
const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  for (const root of mounted.splice(0)) root.remove();
});

function project(): FlutterProject {
  return {
    path: "D:\\work\\demo",
    kind: "app",
    name: "demo",
    version: "2.0.0+42",
    description: "",
    hasAndroid: true,
    hasIos: true,
    hasWindows: false,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: false, repoRoot: null, branch: null, dirty: 0, lastCommit: null },
  };
}

function config(): InstallerConfig {
  return {
    platform: "android",
    envName: "preview",
    appName: "Demo",
    publisher: "Kitova",
    androidTarget: "apk",
    iosTarget: "ipa",
    createWindowsInstaller: false,
    args: "--release",
    outputDirectory: "",
    installerOutputDirectory: "installer/out",
    environmentProfiles: {
      preview: { flavor: "", target: "", apiBaseUrl: "", dartDefines: "ENV=preview" },
    },
  };
}

function artifact(name: string, kind: InstallerFile["kind"], modifiedMs: number): InstallerFile {
  return {
    path: `D:\\work\\demo\\build\\${name}`,
    name,
    size: 1024,
    modifiedMs,
    kind,
  };
}

describe("PackagingWorkspace", () => {
  it("shows read-only pubspec version and supports artifact actions", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onCopyPath = vi.fn();
    const onSdkChange = vi.fn();
    const onReveal = vi.fn();
    const onRefreshArtifacts = vi.fn();
    const app = createApp(PackagingWorkspace, {
      project: project(),
      config: config(),
      activeTask: null,
      lines: [],
      artifacts: [
        artifact("Demo-preview-1.9.0-1.apk", "apk", 10),
        artifact("Demo-preview-2.0.0-42.apk", "apk", 20),
      ],
      packaging: false,
      packageTask: null,
      packageError: "",
      artifactBusy: false,
      artifactBusyPath: "",
      sdkPath: "",
      sdks: [{ path: "D:/flutter/3.29.0", version: "3.29.0", source: "FVM" }],
      "onUpdate:sdkPath": onSdkChange,
      addingSdk: false,
      projectVersion: "2.0.0+42",
      onCopyPath,
      onReveal,
      onRefreshArtifacts,
    });
    app.mount(root);
    mounted.push(root);
    apps.push(app);
    await nextTick();

    const picker = root.querySelector<HTMLSelectElement>(".sdk-picker select")!;
    expect(picker.value).toBe("");
    picker.value = "D:/flutter/3.29.0";
    picker.dispatchEvent(new Event("change"));
    expect(onSdkChange).toHaveBeenCalledWith("D:/flutter/3.29.0");

    const versionInput = root.querySelector<HTMLInputElement>(
      ".common-fields input[readonly]",
    );
    expect(versionInput?.value).toBe("2.0.0");
    const buildInput = root.querySelector<HTMLInputElement>(
      ".build-number-row input",
    );
    expect(buildInput?.placeholder).toBe("42");
    expect(root.querySelectorAll(".artifact-row")).toHaveLength(2);
    expect(root.querySelector(".artifact-history")?.textContent).toContain(
      "最近 APK",
    );
    const advanced = root.querySelector<HTMLDetailsElement>("details.packaging-advanced");
    expect(advanced).not.toBeNull();
    expect(advanced?.open).toBe(false);

    for (const row of root.querySelectorAll<HTMLElement>(".artifact-row")) {
      const buttons = row.querySelectorAll<HTMLButtonElement>("button");
      buttons[0].click();
      buttons[1].click();
    }
    root.querySelector<HTMLButtonElement>(".artifact-history header button")?.click();
    expect(onCopyPath).toHaveBeenCalledTimes(2);
    expect(onReveal).toHaveBeenCalledTimes(2);
    expect(onRefreshArtifacts).toHaveBeenCalledTimes(1);
  });

  it("shows package logs and exposes a package-specific cancel action", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onCancelPackage = vi.fn();
    const packageTask: PackageJobPoll = {
      packageId: "package-1",
      state: "running",
      running: true,
      result: null,
      error: null,
      elapsedMs: 1200,
      command: "makensis.exe installer.nsi",
      exitCode: null,
      lines: [{ stream: "stdout", text: "Processing script" }],
      nextCursor: 1,
      droppedBefore: 0,
    };
    const app = createApp(PackagingWorkspace, {
      project: { ...project(), hasWindows: true, releaseDir: "D:\\work\\demo\\Release" },
      config: {
        ...config(),
        platform: "windows",
        createWindowsInstaller: true,
      },
      activeTask: null,
      lines: packageTask.lines,
      artifacts: [],
      packaging: true,
      packageTask,
      packageError: "",
      artifactBusy: false,
      artifactBusyPath: "",
      sdkPath: "",
      sdks: [],
      addingSdk: false,
      projectVersion: "2.0.0+42",
      onCancelPackage,
    });
    app.mount(root);
    mounted.push(root);
    apps.push(app);
    await nextTick();

    expect(root.textContent).toContain("NSIS 安装包生成中");
    expect(root.textContent).toContain("Processing script");
    expect(root.textContent).toContain("仅复用现有 Release 重打安装包");
    const stop = [...root.querySelectorAll<HTMLButtonElement>("button")].find(
      (button) => button.textContent?.trim() === "停止",
    );
    stop?.click();
    expect(onCancelPackage).toHaveBeenCalledOnce();
  });

  it("supports one-click archive and confirmed single-artifact deletion", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onArchiveArtifact = vi.fn();
    const onArchiveArtifacts = vi.fn();
    const onDeleteArtifact = vi.fn();
    const file = artifact("Demo-preview-2.0.0-42.apk", "apk", 20);
    const app = createApp(PackagingWorkspace, {
      project: project(),
      config: config(),
      activeTask: null,
      lines: [],
      artifacts: [file],
      packaging: false,
      packageTask: null,
      packageError: "",
      artifactBusy: false,
      artifactBusyPath: "",
      sdkPath: "",
      sdks: [],
      addingSdk: false,
      projectVersion: "2.0.0+42",
      onArchiveArtifact,
      onArchiveArtifacts,
      onDeleteArtifact,
    });
    app.mount(root);
    mounted.push(root);
    apps.push(app);
    await nextTick();

    const buttons = () => [...root.querySelectorAll<HTMLButtonElement>("button")];
    buttons()
      .find((button) => button.textContent?.trim() === "一键归档")
      ?.click();
    expect(onArchiveArtifacts).toHaveBeenCalledWith([file.path]);

    buttons()
      .find((button) => button.textContent?.trim() === "归档")
      ?.click();
    expect(onArchiveArtifact).toHaveBeenCalledWith(file.path);

    buttons()
      .find((button) => button.textContent?.trim() === "删除")
      ?.click();
    await nextTick();
    expect(root.textContent).toContain("永久删除？");
    expect(onDeleteArtifact).not.toHaveBeenCalled();

    buttons()
      .find((button) => button.textContent?.trim() === "确认")
      ?.click();
    expect(onDeleteArtifact).toHaveBeenCalledWith(file.path);
  });

  it("emits generate/reset buildNumber and speed option changes", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onGenerateBuildNumber = vi.fn();
    const onResetBuildNumber = vi.fn();
    const onUpdateConfig = vi.fn();
    const app = createApp(PackagingWorkspace, {
      project: project(),
      config: config(),
      activeTask: null,
      lines: [],
      artifacts: [],
      packaging: false,
      packageTask: null,
      packageError: "",
      artifactBusy: false,
      artifactBusyPath: "",
      sdkPath: "",
      sdks: [],
      addingSdk: false,
      projectVersion: "2.0.0+42",
      buildNumberOverride: "26121920",
      onGenerateBuildNumber,
      onResetBuildNumber,
      onUpdateConfig,
    });
    app.mount(root);
    mounted.push(root);
    apps.push(app);
    await nextTick();

    expect(root.textContent).toContain("2.0.0+26121920");
    expect(root.textContent).toContain("临时构建号");
    const buttons = [...root.querySelectorAll<HTMLButtonElement>(".build-number-row button")];
    buttons[0].click();
    buttons[1].click();
    expect(onGenerateBuildNumber).toHaveBeenCalledOnce();
    expect(onResetBuildNumber).toHaveBeenCalledOnce();

    const noPub = [...root.querySelectorAll<HTMLInputElement>(".speed-checks input[type='checkbox']")][0];
    noPub.checked = true;
    noPub.dispatchEvent(new Event("change"));
    expect(onUpdateConfig).toHaveBeenCalledWith({ noPub: true });
  });
});
