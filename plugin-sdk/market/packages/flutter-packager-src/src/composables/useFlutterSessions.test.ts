// @vitest-environment happy-dom

import { createApp, defineComponent, reactive } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FlutterProject, SessionSnapshot } from "../types";

const apiMocks = vi.hoisted(() => ({
  listDevices: vi.fn(),
  sessionStart: vi.fn(),
  sessionList: vi.fn(),
  sessionPoll: vi.fn(),
  sessionRemove: vi.fn(),
}));

vi.mock("../api", () => ({ api: apiMocks }));

import { defaultInstallerConfig, defaultStore } from "../lib/model";
import { useFlutterSessions } from "./useFlutterSessions";

const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  vi.clearAllMocks();
});

function project(): FlutterProject {
  return {
    path: "D:\\work\\demo",
    kind: "app",
    name: "demo",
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

function session(): SessionSnapshot {
  return {
    sessionId: "session-1",
    projectPath: "D:\\work\\demo",
    sdkPath: "C:\\flutter",
    sdkSource: "PATH",
    sdkVersion: "3.38.3",
    deviceId: "windows",
    mode: "debug",
    environmentName: "qa",
    state: "running",
    operation: null,
    error: null,
    exitCode: null,
    startedMs: 1,
    elapsedMs: 0,
    serviceUri: null,
    capabilities: {},
    threads: [],
    attached: false,
    autoHotReload: false,
  };
}

describe("useFlutterSessions environment startup", () => {
  it("applies the selected environment to the DAP launch payload", async () => {
    const demo = project();
    const store = reactive(defaultStore());
    store.installerConfigByProject[demo.path] = defaultInstallerConfig(demo);
    store.installerConfigByProject[demo.path].environmentProfiles.qa = {
      flavor: "qa",
      target: "lib/main_qa.dart",
      apiBaseUrl: "https://qa.example.com",
      dartDefines: "ENV=qa\nFEATURE_FLAG=true",
    };
    store.selectedDeviceByProject[demo.path] = "windows";
    store.sessionRequestByProject[demo.path] = "launch";
    store.sessionProgramByProject[demo.path] = "lib/manual.dart";
    store.sessionArgsByProject[demo.path] =
      "--flavor\nmanual\n--dart-define=ENV=manual\n--dart-define=FEATURE_FLAG=false\n--verbose";
    store.sessionEnvironmentNameByProject[demo.path] = "qa";

    apiMocks.listDevices.mockResolvedValue({
      devices: [{ id: "windows", isSupported: true }],
      sdk: { path: "C:\\flutter", source: "PATH", version: "3.38.3" },
    });
    apiMocks.sessionStart.mockResolvedValue(session());
    apiMocks.sessionRemove.mockResolvedValue(undefined);

    const notify = vi.fn();
    let sessions!: ReturnType<typeof useFlutterSessions>;
    const app = createApp(
      defineComponent({
        setup() {
          sessions = useFlutterSessions(store, {
            getProject: () => demo,
            notify,
          });
          return () => null;
        },
      }),
    );
    app.mount(document.createElement("div"));
    apps.push(app);

    await sessions.loadDevices(true);
    expect(store.sdkPathByProject[demo.path]).toBeUndefined();
    await sessions.startSession();

    expect(apiMocks.sessionStart).toHaveBeenCalledWith(
      expect.objectContaining({
        projectPath: demo.path,
        sdkPath: null,
        deviceId: "windows",
        program: "lib/main_qa.dart",
        environmentName: "qa",
        args: [
          "--verbose",
          "--flavor",
          "qa",
          "--dart-define=ENV=qa",
          "--dart-define=FEATURE_FLAG=true",
          "--dart-define=API_BASE_URL=https://qa.example.com",
        ],
      }),
    );
    expect(notify).toHaveBeenCalledWith("Flutter 会话已启动 · qa", "ok");
  });
});
