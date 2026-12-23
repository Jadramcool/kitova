// @vitest-environment happy-dom

import { createApp, defineComponent, nextTick, shallowRef } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  FlutterProject,
  InstallerConfig,
  TaskSnapshot,
} from "../types";
import { useCompletedBuildSync } from "./useCompletedBuildSync";

const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
});

function task(state: TaskSnapshot["state"], running: boolean): TaskSnapshot {
  return {
    id: "task-1",
    projectPath: "D:\\work\\demo",
    kind: "build",
    target: "windows",
    command: "flutter build windows --release",
    sdkPath: null,
    sdkSource: null,
    sdkVersion: null,
    state,
    running,
    exitCode: running ? null : 0,
    startedMs: 1,
    elapsedMs: 10,
    artifact: running ? null : "D:\\work\\demo\\build\\windows\\x64\\runner\\Release",
    outputDirectory: null,
    version: "1.0.0+1",
    error: null,
  };
}

function config(): InstallerConfig {
  return {
    platform: "windows",
    envName: "preview",
    appName: "Demo",
    publisher: "Kitova",
    createWindowsInstaller: true,
    androidTarget: "apk",
    iosTarget: "ipa",
    args: "--release",
    outputDirectory: "",
    installerOutputDirectory: "installer/out",
    environmentProfiles: {
      preview: {
        flavor: "",
        target: "",
        apiBaseUrl: "",
        dartDefines: "ENV=preview",
      },
    },
  };
}

describe("useCompletedBuildSync", () => {
  it("passes the packaging config snapshot captured when the build starts", async () => {
    const running = task("running", true);
    const completed = task("succeeded", false);
    const tasks = shallowRef<TaskSnapshot[]>([running]);
    const packageInstaller = vi.fn().mockResolvedValue(undefined);
    const configSnapshot = config();
    let synchronize!: () => Promise<void>;
    let trackPackagingTask!: ReturnType<
      typeof useCompletedBuildSync
    >["trackPackagingTask"];

    const app = createApp(
      defineComponent({
        setup() {
          const sync = useCompletedBuildSync({
            getTasks: () => tasks.value,
            refreshProject: async () =>
              ({ path: running.projectPath } as FlutterProject),
            packageInstaller,
          });
          synchronize = sync.synchronize;
          trackPackagingTask = sync.trackPackagingTask;
          return () => null;
        },
      }),
    );
    app.mount(document.createElement("div"));
    apps.push(app);

    trackPackagingTask(running, running.projectPath, configSnapshot, "26121920");
    tasks.value = [completed];
    await nextTick();
    await synchronize();

    await vi.waitFor(() => {
      expect(packageInstaller).toHaveBeenCalledWith({
        projectPath: running.projectPath,
        config: configSnapshot,
        buildNumber: "26121920",
      });
    });
  });
});
