import { createApp, defineComponent } from "vue";
import { describe, expect, it, vi } from "vitest";
import type { FlutterProject, InstallerConfig, PackagerStore } from "../types";

const apiMocks = vi.hoisted(() => ({
  loadStore: vi.fn(),
  saveStore: vi.fn(),
  scanProjects: vi.fn(),
  pickFolder: vi.fn(),
  resolveSdk: vi.fn(),
  listSdks: vi.fn().mockResolvedValue([]),
}));

vi.mock("../api", () => ({ api: apiMocks }));

import { useFlutterPackager } from "./useFlutterPackager";

function project(root: string): FlutterProject {
  return {
    path: root,
    kind: "app",
    name: "demo_app",
    version: "1.0.0",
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

describe("useFlutterPackager startup", () => {
  it("automatically scans only the restored default project", async () => {
    const defaultRoot = "D:\\work\\default-app";
    const otherRoot = "D:\\work\\other-app";
    const store: PackagerStore = {
      version: 1,
      roots: [defaultRoot, otherRoot],
      selectedRoot: defaultRoot,
      commandsByProject: {},
      selectedCommandByProject: {},
      defaultCommandByProject: {},
      installerConfigByProject: {},
      selectedDeviceByProject: {},
      selectedChildByRoot: {},
      savedSdkPaths: [],
      sdkPathByProject: {},
      sessionModeByProject: {},
      sessionProgramByProject: {},
      sessionArgsByProject: {},
      sessionProgramArgsByProject: {},
      sessionEnvByProject: {},
      sessionEnvironmentNameByProject: {},
      sessionAttachUriByProject: {},
      sessionRequestByProject: {},
      sessionNoDebugByProject: {},
      sessionStopOnEntryByProject: {},
      sessionRunViaFlutterByProject: {},
      sessionCustomToolByProject: {},
      autoHotReloadByProject: {},
      launchImportsByProject: {},
      selectedLaunchConfigByProject: {},
      breakpointsByProject: {},
    };
    apiMocks.loadStore.mockResolvedValue(store);
    apiMocks.saveStore.mockResolvedValue(undefined);
    apiMocks.scanProjects.mockResolvedValue({
      root: defaultRoot,
      projects: [project(defaultRoot)],
    });

    let kit!: ReturnType<typeof useFlutterPackager>;
    const host = document.createElement("div");
    const app = createApp(
      defineComponent({
        setup() {
          kit = useFlutterPackager();
          return () => null;
        },
      }),
    );
    app.mount(host);

    await kit.hydrate();

    expect(apiMocks.scanProjects).toHaveBeenCalledTimes(1);
    expect(apiMocks.scanProjects).toHaveBeenCalledWith(defaultRoot);
    expect(kit.activeRootPath.value).toBe(defaultRoot);
    expect(kit.selectedProject.value?.path).toBe(defaultRoot);
    expect(kit.notice.value).toBe("");

    kit.setDefaultCommand("web-release");
    kit.updateInstallerConfig({
      version: "2.4.0",
    } as Partial<InstallerConfig> & { version: string });
    expect(kit.defaultBuildCommand.value?.id).toBe("web-release");
    expect(kit.installerConfig.value).not.toHaveProperty("version");

    const sdk = { path: "C:\\Flutter\\3.38.3", source: "本地 SDK", version: "3.38.3" };
    apiMocks.pickFolder.mockResolvedValue({ path: sdk.path });
    apiMocks.resolveSdk.mockResolvedValue(sdk);
    await kit.sdks.add();
    await kit.sdks.add();
    expect(kit.store.savedSdkPaths).toEqual([sdk.path]);
    expect(kit.store.sdkPathByProject[defaultRoot]).toBe(sdk.path);
    expect(kit.store.sdkPathByProject[otherRoot]).toBeUndefined();
    expect(kit.sdks.available.value).toEqual([sdk]);
    app.unmount();
  });
});
