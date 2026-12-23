import { describe, expect, it } from "vitest";
import {
  commandsForProject,
  defaultCommands,
  defaultCommandForProject,
  defaultInstallerConfig,
  defaultStore,
  defaultWindowsCommand,
  buildDefaultRunCommand,
  normalizeInstallerConfig,
  normalizeRootPaths,
  normalizeStore,
  packagingArgs,
  packagingArtifactStem,
  packagingTarget,
  parsePackageVersion,
  resolveEffectiveVersion,
  generateTimestampBuildNumber,
  rootDisplayName,
  stripPackageVersionOverrides,
} from "./model";
import { formatBytes } from "./presentation";
import type { FlutterProject, PackagerStore } from "../types";

function project(): FlutterProject {
  return {
    path: "D:\\work\\app_pos",
    kind: "app",
    name: "app_pos",
    version: "0.9.12",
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

describe("flutter packager model", () => {
  it("provides peer Android, Web and Windows build presets", () => {
    const commands = defaultCommands();
    const ids = commands.map((command) => command.id);

    expect(ids.slice(0, 5)).toEqual([
      "android-apk",
      "android-aab",
      "web-release",
      "windows-release",
      "windows-debug",
    ]);
    expect(commands.find((command) => command.id === "web-release")?.command).toContain(
      "flutter build web --release",
    );
    expect(commands.find((command) => command.id === "windows-release")).toEqual(
      defaultWindowsCommand(),
    );
  });

  it("migrates the legacy single root into the imported project list", () => {
    const store = normalizeStore({
      root: "D:\\flutter-projects",
      commandsByProject: { demo: defaultCommands() },
    });
    expect(store.roots).toEqual(["D:\\flutter-projects"]);
    expect(store.selectedRoot).toBe("D:\\flutter-projects");
    expect(store.commandsByProject.demo).toHaveLength(defaultCommands().length);
    expect(store.selectedCommandByProject).toEqual({});
    expect(store.defaultCommandByProject).toEqual({});
    expect(store.selectedChildByRoot).toEqual({});
  });

  it("deduplicates normalized imported roots and keeps a valid selection", () => {
    const store = normalizeStore({
      roots: ["D:\\work\\app_pos", "d:/WORK/APP_POS/", "D:\\work\\app_kds"],
      selectedRoot: "d:/work/app_pos",
    });

    expect(store.roots).toEqual(["D:\\work\\app_pos", "D:\\work\\app_kds"]);
    expect(store.selectedRoot).toBe("D:\\work\\app_pos");
  });

  it("falls back to the first imported root when the saved selection is missing", () => {
    const store = normalizeStore({
      roots: ["D:\\work\\app_pos", "D:\\work\\app_kds"],
      selectedRoot: "D:\\missing",
    });

    expect(store.selectedRoot).toBe("D:\\work\\app_pos");
  });

  it("normalizes root lists and derives a display name", () => {
    expect(normalizeRootPaths([" D:/work/app_pos/ ", "D:\\work\\app_pos", 42])).toEqual([
      "D:\\work\\app_pos",
    ]);
    expect(rootDisplayName("D:/work/lark-flutter-clerk-platform/")).toBe(
      "lark-flutter-clerk-platform",
    );
  });

  it("preserves existing project state when adding child-project memory", () => {
    const savedCommands = defaultCommands();
    const savedInstaller = defaultInstallerConfig(project());
    const store = normalizeStore({
      version: 1,
      root: "D:\\flutter-projects",
      commandsByProject: { "D:\\work\\app_pos": savedCommands },
      installerConfigByProject: { "D:\\work\\app_pos": savedInstaller },
    });

    expect(store.commandsByProject["D:\\work\\app_pos"]).toEqual(savedCommands);
    expect(store.installerConfigByProject["D:\\work\\app_pos"]).toEqual(savedInstaller);
    expect(store.selectedChildByRoot).toEqual({});
  });

  it("preserves valid child-project memory", () => {
    const store = normalizeStore({
      selectedChildByRoot: { "D:\\work\\repo": "D:\\work\\repo\\app_pos" },
    });

    expect(store.selectedChildByRoot).toEqual({
      "D:\\work\\repo": "D:\\work\\repo\\app_pos",
    });
  });

  it("rejects malformed child-project memory values", () => {
    expect(normalizeStore({ selectedChildByRoot: ["bad"] }).selectedChildByRoot).toEqual({});
    expect(
      normalizeStore({ selectedChildByRoot: { "D:\\work\\repo": 42 } }).selectedChildByRoot,
    ).toEqual({});
  });

  it("drops malformed persisted command and selection records", () => {
    const store = normalizeStore({
      commandsByProject: {
        valid: [
          { id: "build", name: "Build", command: "flutter build apk" },
          { id: "build", name: "Duplicate", command: "duplicate" },
          { id: "", name: "Invalid", command: "invalid" },
          "invalid",
        ],
        invalid: "not-an-array",
      },
      selectedCommandByProject: {
        valid: "build",
        invalid: 42,
      },
      defaultCommandByProject: {
        valid: "build",
        invalid: null,
      },
      selectedDeviceByProject: {
        valid: "windows",
        invalid: false,
      },
      installerConfigByProject: {
        valid: { appName: "Demo" },
        invalid: "bad",
      },
    });

    expect(store.commandsByProject).toEqual({
      valid: [{ id: "build", name: "Build", command: "flutter build apk" }],
    });
    expect(store.selectedCommandByProject).toEqual({ valid: "build" });
    expect(store.defaultCommandByProject).toEqual({ valid: "build" });
    expect(store.selectedDeviceByProject).toEqual({ valid: "windows" });
    expect(store.installerConfigByProject.valid.appName).toBe("Demo");
    expect(store.installerConfigByProject).not.toHaveProperty("invalid");
  });

  it("normalizes launch import and session override records", () => {
    const store = normalizeStore({
      sessionRequestByProject: {
        "D:\\work\\app": "attach",
        "D:\\work\\bad": "invalid",
      },
      sessionProgramArgsByProject: {
        "D:\\work\\app": ["--probe", 42],
      },
      sessionEnvByProject: {
        "D:\\work\\app": { API_URL: "https://example.com", BAD: 42 },
      },
      sessionEnvironmentNameByProject: {
        "D:\\work\\app": "qa",
        "D:\\work\\bad": 42,
      },
      sessionNoDebugByProject: { "D:\\work\\app": true },
      selectedLaunchConfigByProject: { "D:\\work\\app": "launch-0-dev" },
      launchImportsByProject: {
        "D:\\work\\app": {
          path: "D:\\work\\app\\.vscode\\launch.json",
          projectPath: "D:\\work\\app",
          workspaceFolder: "D:\\work\\app",
          importedAt: 1,
          version: "0.2.0",
          configurations: [],
          compounds: [],
          inputs: [],
        },
      },
    });
    expect(store.sessionRequestByProject).toEqual({ "D:\\work\\app": "attach" });
    expect(store.sessionProgramArgsByProject["D:\\work\\app"]).toEqual(["--probe"]);
    expect(store.sessionEnvByProject["D:\\work\\app"]).toEqual({
      API_URL: "https://example.com",
    });
    expect(store.sessionEnvironmentNameByProject).toEqual({
      "D:\\work\\app": "qa",
    });
    expect(store.sessionNoDebugByProject["D:\\work\\app"]).toBe(true);
    expect(store.selectedLaunchConfigByProject["D:\\work\\app"]).toBe("launch-0-dev");
    expect(store.launchImportsByProject["D:\\work\\app"]?.configurations).toEqual([]);
  });

  it("returns defaults when a project has no saved commands", () => {
    const store: PackagerStore = defaultStore();
    expect(commandsForProject(store, project())).toEqual(defaultCommands());
  });

  it("resolves a project-specific default packaging command", () => {
    const store: PackagerStore = defaultStore();
    store.defaultCommandByProject[project().path] = "web-release";

    expect(defaultCommandForProject(store, project())?.id).toBe("web-release");
  });

  it("falls back to the current command for legacy project state", () => {
    const store: PackagerStore = defaultStore();
    store.selectedCommandByProject[project().path] = "windows-debug";

    expect(defaultCommandForProject(store, project())?.id).toBe("windows-debug");
  });

  it("builds an installer config from pubspec metadata", () => {
    expect(defaultInstallerConfig(project())).toEqual({
      platform: "windows",
      envName: "prod",
      appName: "app pos",
      publisher: "Kitova",
      androidTarget: "apk",
      iosTarget: "ipa",
      createWindowsInstaller: true,
      noPub: false,
      androidArm64Only: false,
      windowsNsisCompression: "normal",
      args: "--release",
      outputDirectory: "",
      installerOutputDirectory: "installer/out",
      environmentProfiles: {
        prod: {
          flavor: "",
          target: "",
          apiBaseUrl: "",
          dartDefines: "ENV=prod",
        },
        preview: {
          flavor: "",
          target: "",
          apiBaseUrl: "",
          dartDefines: "ENV=preview",
        },
        qa: {
          flavor: "",
          target: "",
          apiBaseUrl: "",
          dartDefines: "ENV=qa",
        },
      },
    });
  });

  it("normalizes legacy packaging configs and resolves platform targets", () => {
    const config = normalizeInstallerConfig({
      envName: "qa",
      appName: "Demo",
      publisher: "Team",
      version: "9.9.9",
    });

    expect(config.platform).toBe("windows");
    expect(config.androidTarget).toBe("apk");
    expect(config.iosTarget).toBe("ipa");
    expect(config.createWindowsInstaller).toBe(true);
    expect(config.noPub).toBe(false);
    expect(config.androidArm64Only).toBe(false);
    expect(config.windowsNsisCompression).toBe("normal");
    expect(packagingTarget({ ...config, platform: "android", androidTarget: "appbundle" })).toBe(
      "appbundle",
    );
    expect(packagingTarget({ ...config, platform: "ios", iosTarget: "ios" })).toBe("ios");
    expect(packagingArgs({ ...config, args: "--dart-define=ENV=qa" }, "1.2.3+4")).toEqual([
      "--release",
      "--dart-define=ENV=qa",
      "--build-name",
      "1.2.3",
      "--build-number",
      "4",
    ]);
    expect(
      packagingArgs(
        {
          ...config,
          platform: "windows",
          createWindowsInstaller: true,
          noPub: true,
          args: "--profile\n--dart-define=ENV=qa",
        },
        "1.2.3+26121920",
      ),
    ).toEqual([
      "--release",
      "--dart-define=ENV=qa",
      "--no-pub",
      "--build-name",
      "1.2.3",
      "--build-number",
      "26121920",
    ]);
    expect(
      packagingArgs(
        {
          ...config,
          platform: "android",
          androidArm64Only: true,
          args: "--release",
        },
        "1.2.3+26121920",
      ),
    ).toEqual([
      "--release",
      "--target-platform",
      "android-arm64",
      "--build-name",
      "1.2.3",
      "--build-number",
      "26121920",
      "--dart-define=ENV=qa",
    ]);
    expect(generateTimestampBuildNumber(new Date(2026, 11, 19, 20, 45))).toBe("26121920");
    expect(resolveEffectiveVersion("0.9.9+12", "26121920")).toBe("0.9.9+26121920");
    expect(resolveEffectiveVersion("0.9.9+12", "")).toBe("0.9.9+12");
    expect(normalizeStore({ activeTab: "package" }).activeTab).toBe("package");
    expect(normalizeStore({ activeTab: "invalid" }).activeTab).toBe("debug");
    expect(parsePackageVersion("0.9.9+26111010")).toEqual({
      buildName: "0.9.9",
      buildNumber: "26111010",
      full: "0.9.9+26111010",
      fileName: "0.9.9.26111010",
    });
    expect(
      packagingArtifactStem(
        {
          ...config,
          appName: "魔方管家",
          envName: "preview",
        },
        "0.9.9+26111010",
      ),
    ).toBe("魔方管家-preview-0.9.9.26111010");
    expect(
      packagingArgs(
        {
          ...config,
          platform: "android",
          args: "--release\n--build-name 1.0.0\n--build-number=1",
        },
        "0.9.9+26111010",
      ),
    ).toEqual([
      "--release",
      "--build-name",
      "0.9.9",
      "--build-number",
      "26111010",
      "--dart-define=ENV=qa",
    ]);
    expect(config).not.toHaveProperty("version");
    expect(
      defaultInstallerConfig({
        ...project(),
        hasWindows: false,
        hasAndroid: true,
        hasIos: true,
      }).platform,
    ).toBe("android");
    const normalizedWithLegacyVersion = normalizeInstallerConfig(
      { ...config, version: "9.9.9" },
      { ...project(), version: "2.0.0+42" },
    );
    expect(normalizedWithLegacyVersion).not.toHaveProperty("version");
    expect(
      packagingArtifactStem(normalizedWithLegacyVersion, "2.0.0+42"),
    ).toBe("Demo-qa-2.0.0.42");
  });

  it("builds a device-specific run command", () => {
    expect(buildDefaultRunCommand("emulator-5554", "debug")).toBe(
      'flutter run -d "emulator-5554" --debug',
    );
  });

  it("removes every package version override from custom build arguments", () => {
    expect(
      stripPackageVersionOverrides([
        "--release",
        "--build-name",
        "1.0.0",
        "--build-number=9",
        "--build-name 2.0.0",
        "--dart-define=ENV=prod",
      ]),
    ).toEqual(["--release", "--dart-define=ENV=prod"]);
  });

  it("formats build artifact sizes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(37 * 1024 * 1024)).toBe("37.0 MB");
  });
});
