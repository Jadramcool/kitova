import type {
  BuildCommand,
  FlutterProject,
  InstallerConfig,
  NsisCompressionMode,
  PackagingEnvironmentProfile,
  PackagerStore,
  PackagerTab,
} from "../types";

export const DEFAULT_ROOT = "";

export function normalizeRootPath(path: string): string {
  const trimmed = path.trim().replaceAll("\\", "/").replace(/\/+$/, "");
  return trimmed.replaceAll("/", "\\");
}

export function rootPathKey(path: string): string {
  return normalizeRootPath(path).toLocaleLowerCase();
}

export function normalizeRootPaths(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const roots: string[] = [];
  for (const item of value) {
    if (typeof item !== "string") continue;
    const path = normalizeRootPath(item);
    const key = rootPathKey(path);
    if (!key || seen.has(key)) continue;
    seen.add(key);
    roots.push(path);
  }
  return roots;
}

export function rootDisplayName(path: string): string {
  const parts = normalizeRootPath(path).split("\\").filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

function normalizeStringRecord(value: unknown): Record<string, string> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  return Object.fromEntries(
    Object.entries(value).filter(
      ([key, item]) => Boolean(key.trim()) && typeof item === "string",
    ),
  ) as Record<string, string>;
}

function normalizeCommandsRecord(value: unknown): Record<string, BuildCommand[]> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const result: Record<string, BuildCommand[]> = {};
  for (const [path, items] of Object.entries(value)) {
    if (!path.trim() || !Array.isArray(items)) continue;
    const seen = new Set<string>();
    const commands = items.flatMap((item): BuildCommand[] => {
      if (!item || typeof item !== "object" || Array.isArray(item)) return [];
      const command = item as Partial<BuildCommand>;
      if (
        typeof command.id !== "string" ||
        !command.id.trim() ||
        typeof command.name !== "string" ||
        !command.name.trim() ||
        typeof command.command !== "string" ||
        seen.has(command.id)
      ) {
        return [];
      }
      seen.add(command.id);
      return [
        {
          id: command.id,
          name: command.name,
          command: command.command,
        },
      ];
    });
    if (commands.length) result[path] = commands;
  }
  return result;
}

function normalizeInstallerConfigRecord(
  value: unknown,
): Record<string, InstallerConfig> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const result: Record<string, InstallerConfig> = {};
  for (const [path, config] of Object.entries(value)) {
    if (!path.trim() || !config || typeof config !== "object" || Array.isArray(config)) {
      continue;
    }
    result[path] = normalizeInstallerConfig(config);
  }
  return result;
}

function normalizeBooleanRecord(value: unknown): Record<string, boolean> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  return Object.fromEntries(
    Object.entries(value).filter(([, item]) => typeof item === "boolean"),
  ) as Record<string, boolean>;
}

function normalizeStringArrayRecord(value: unknown): Record<string, string[]> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const result: Record<string, string[]> = {};
  for (const [key, items] of Object.entries(value)) {
    if (!Array.isArray(items)) continue;
    result[key] = items.filter((item): item is string => typeof item === "string");
  }
  return result;
}

function normalizeNestedStringRecord(value: unknown): Record<string, Record<string, string>> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const result: Record<string, Record<string, string>> = {};
  for (const [key, nested] of Object.entries(value)) {
    if (!nested || typeof nested !== "object" || Array.isArray(nested)) continue;
    result[key] = Object.fromEntries(
      Object.entries(nested).filter(([, item]) => typeof item === "string"),
    ) as Record<string, string>;
  }
  return result;
}

function normalizeRequestRecord(value: unknown): Record<string, "launch" | "attach"> {
  const record = normalizeStringRecord(value);
  return Object.fromEntries(
    Object.entries(record).filter(([, item]) => item === "launch" || item === "attach"),
  ) as Record<string, "launch" | "attach">;
}

function normalizeImportRecord(
  value: unknown,
): Record<string, PackagerStore["launchImportsByProject"][string]> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  return Object.fromEntries(
    Object.entries(value).filter(([, item]) => Boolean(item && typeof item === "object")),
  ) as Record<string, PackagerStore["launchImportsByProject"][string]>;
}

function normalizeModeRecord(value: unknown): Record<string, "debug" | "profile" | "release"> {
  const record = normalizeStringRecord(value);
  return Object.fromEntries(
    Object.entries(record).filter(([, item]) =>
      item === "debug" || item === "profile" || item === "release"
    ),
  ) as Record<string, "debug" | "profile" | "release">;
}

function normalizeBreakpointRecord(
  value: unknown,
): Record<string, Record<string, number[]>> {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const result: Record<string, Record<string, number[]>> = {};
  for (const [project, files] of Object.entries(value)) {
    if (!files || typeof files !== "object" || Array.isArray(files)) continue;
    const normalizedFiles: Record<string, number[]> = {};
    for (const [file, lines] of Object.entries(files)) {
      if (!Array.isArray(lines)) continue;
      normalizedFiles[file] = [
        ...new Set(
          lines.filter(
            (line): line is number =>
              typeof line === "number" && Number.isInteger(line) && line > 0,
          ),
        ),
      ].sort((left, right) => left - right);
    }
    result[project] = normalizedFiles;
  }
  return result;
}

export function createId(prefix = "id"): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return prefix + "-" + crypto.randomUUID();
  }
  return prefix + "-" + Date.now() + "-" + Math.random().toString(16).slice(2);
}

export function defaultWindowsCommand(): BuildCommand {
  return {
    id: "windows-release",
    name: "Windows Release",
    command:
      "flutter pub get; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; flutter build windows --release",
  };
}

export function defaultCommands(): BuildCommand[] {
  return [
    {
      id: "android-apk",
      name: "Android APK",
      command:
        "flutter pub get; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; flutter build apk --release",
    },
    {
      id: "android-aab",
      name: "Android App Bundle",
      command:
        "flutter pub get; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; flutter build appbundle --release",
    },
    {
      id: "web-release",
      name: "Web Release",
      command:
        "flutter pub get; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; flutter build web --release",
    },
    defaultWindowsCommand(),
    {
      id: "windows-debug",
      name: "Windows Debug",
      command:
        "flutter pub get; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; flutter build windows --debug",
    },
    {
      id: "pub-get",
      name: "Flutter Pub Get",
      command: "flutter pub get",
    },
    {
      id: "clean",
      name: "Flutter Clean",
      command: "flutter clean",
    },
    {
      id: "analyze",
      name: "Flutter Analyze",
      command: "flutter analyze",
    },
    {
      id: "test",
      name: "Flutter Test",
      command: "flutter test",
    },
  ];
}

export function defaultInstallerConfig(project: FlutterProject | null): InstallerConfig {
  const platform =
    !project
      ? "windows"
      : project.hasWindows
        ? "windows"
        : project.hasAndroid !== false
          ? "android"
          : project.hasIos !== false
            ? "ios"
            : "windows";
  return {
    platform,
    envName: "prod",
    appName: project ? project.name.replaceAll("_", " ") : "Flutter App",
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
    environmentProfiles: defaultPackagingEnvironments(),
  };
}

export function defaultPackagingEnvironments(): Record<string, PackagingEnvironmentProfile> {
  return {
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
  };
}

export function normalizeInstallerConfig(
  value: unknown,
  project: FlutterProject | null = null,
): InstallerConfig {
  const defaults = defaultInstallerConfig(project);
  if (!value || typeof value !== "object" || Array.isArray(value)) return defaults;
  const source = value as Partial<InstallerConfig>;
  const environmentProfiles = normalizePackagingEnvironments(
    source.environmentProfiles,
    typeof source.envName === "string" ? source.envName : defaults.envName,
  );
  return {
    platform:
      source.platform === "android" ||
      source.platform === "ios" ||
      source.platform === "windows"
        ? source.platform
        : defaults.platform,
    envName:
      typeof source.envName === "string" && source.envName.trim()
        ? source.envName
        : defaults.envName,
    appName:
      typeof source.appName === "string" && source.appName.trim()
        ? source.appName
        : defaults.appName,
    publisher: typeof source.publisher === "string" ? source.publisher : defaults.publisher,
    androidTarget: source.androidTarget === "appbundle" ? "appbundle" : "apk",
    iosTarget: source.iosTarget === "ios" ? "ios" : "ipa",
    createWindowsInstaller:
      typeof source.createWindowsInstaller === "boolean"
        ? source.createWindowsInstaller
        : defaults.createWindowsInstaller,
    noPub: typeof source.noPub === "boolean" ? source.noPub : false,
    androidArm64Only:
      typeof source.androidArm64Only === "boolean" ? source.androidArm64Only : false,
    windowsNsisCompression: normalizeNsisCompression(source.windowsNsisCompression),
    args: typeof source.args === "string" ? source.args : defaults.args,
    outputDirectory:
      typeof source.outputDirectory === "string" ? source.outputDirectory : "",
    installerOutputDirectory:
      typeof source.installerOutputDirectory === "string" &&
      source.installerOutputDirectory.trim()
        ? source.installerOutputDirectory
        : defaults.installerOutputDirectory,
    environmentProfiles,
  };
}

function normalizePackagingEnvironments(
  value: unknown,
  selectedEnv: string,
): Record<string, PackagingEnvironmentProfile> {
  const defaults = defaultPackagingEnvironments();
  const profiles =
    value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(
          Object.entries(value).map(([name, raw]) => {
            const source =
              raw && typeof raw === "object" && !Array.isArray(raw)
                ? (raw as Partial<PackagingEnvironmentProfile>)
                : {};
            return [
              name,
              {
                flavor: typeof source.flavor === "string" ? source.flavor : "",
                target: typeof source.target === "string" ? source.target : "",
                apiBaseUrl:
                  typeof source.apiBaseUrl === "string" ? source.apiBaseUrl : "",
                dartDefines:
                  typeof source.dartDefines === "string" && source.dartDefines.trim()
                    ? source.dartDefines
                    : `ENV=${name}`,
              },
            ];
          }),
        )
      : defaults;
  if (!profiles[selectedEnv]) {
    profiles[selectedEnv] = {
      flavor: "",
      target: "",
      apiBaseUrl: "",
      dartDefines: `ENV=${selectedEnv}`,
    };
  }
  return profiles;
}

function normalizeNsisCompression(value: unknown): NsisCompressionMode {
  if (value === "fast" || value === "normal" || value === "solid") return value;
  return "normal";
}

function normalizeActiveTab(value: unknown): PackagerTab {
  if (value === "debug" || value === "package" || value === "git") return value;
  return "debug";
}

/** Generate a build number using local YYMMDDHH (e.g. 2026-12-19 20:30 -> "26121920"). */
export function generateTimestampBuildNumber(date = new Date()): string {
  const yy = String(date.getFullYear() % 100).padStart(2, "0");
  const mm = String(date.getMonth() + 1).padStart(2, "0");
  const dd = String(date.getDate()).padStart(2, "0");
  const hh = String(date.getHours()).padStart(2, "0");
  return `${yy}${mm}${dd}${hh}`;
}

/** Compose effective version from pubspec version and optional non-persistent buildNumber override. */
export function resolveEffectiveVersion(
  pubspecVersion: string,
  buildNumberOverride?: string | null,
): string {
  const parts = parsePackageVersion(pubspecVersion);
  const override = (buildNumberOverride ?? "").trim();
  if (!override) return pubspecVersion.trim();
  return `${parts.buildName}+${override}`;
}

export function packagingTarget(config: InstallerConfig): string {
  if (config.platform === "android") return config.androidTarget;
  if (config.platform === "ios") return config.iosTarget;
  return "windows";
}

export interface PackageVersionParts {
  buildName: string;
  buildNumber: string;
  full: string;
  fileName: string;
}

export function parsePackageVersion(version: string): PackageVersionParts {
  const trimmed = version.trim();
  const separator = trimmed.indexOf("+");
  const buildName = (separator < 0 ? trimmed : trimmed.slice(0, separator)).trim() || "0.0.0";
  const buildNumber = separator < 0 ? "" : trimmed.slice(separator + 1).trim();
  return {
    buildName,
    buildNumber,
    full: buildNumber ? `${buildName}+${buildNumber}` : buildName,
    fileName: buildNumber ? `${buildName}.${buildNumber}` : buildName,
  };
}

export function packagingArtifactPrefix(config: InstallerConfig): string {
  const appName = config.appName.trim() || "Flutter App";
  const envName = config.envName.trim() || "prod";
  return `${appName}-${envName}`;
}

export function packagingArtifactStem(
  config: InstallerConfig,
  projectVersion: string,
): string {
  const version = parsePackageVersion(projectVersion);
  const prefix = packagingArtifactPrefix(config);
  return `${prefix}-${version.fileName}`;
}

export function stripPackageVersionOverrides(args: string[]): string[] {
  const result: string[] = [];
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg === "--build-name" || arg === "--build-number") {
      index += 1;
      continue;
    }
    if (
      arg.startsWith("--build-name=") ||
      arg.startsWith("--build-name ") ||
      arg.startsWith("--build-number=") ||
      arg.startsWith("--build-number ")
    ) {
      continue;
    }
    result.push(arg);
  }
  return result;
}

export function packagingArgs(
  config: InstallerConfig,
  projectVersion: string,
): string[] {
  let args = stripPackageVersionOverrides(
    config.args
    .split(/\r?\n/)
    .map((item) => item.trim())
    .filter(Boolean),
  );
  if (config.platform === "windows" && config.createWindowsInstaller) {
    args = args.filter((item) => item !== "--debug" && item !== "--profile");
    if (!args.includes("--release")) args.unshift("--release");
  } else if (!args.some((item) => ["--debug", "--profile", "--release"].includes(item))) {
    args.unshift("--release");
  }
  if (config.noPub && !args.includes("--no-pub")) {
    args.push("--no-pub");
  }
  if (
    config.platform === "android" &&
    config.androidArm64Only &&
    !args.some((item) => item === "--target-platform" || item.startsWith("--target-platform="))
  ) {
    args.push("--target-platform", "android-arm64");
  }
  const version = parsePackageVersion(projectVersion);
  if (version.buildName) {
    args.push("--build-name", version.buildName);
    if (version.buildNumber && /^\d+$/.test(version.buildNumber)) {
      args.push("--build-number", version.buildNumber);
    }
  }
  const environment =
    config.environmentProfiles[config.envName] ?? {
      flavor: "",
      target: "",
      apiBaseUrl: "",
      dartDefines: `ENV=${config.envName}`,
    };
  if (environment.flavor && !args.includes("--flavor")) {
    args.push("--flavor", environment.flavor);
  }
  if (environment.target && !args.includes("--target")) {
    args.push("--target", environment.target);
  }
  const defines = environment.dartDefines
    .split(/\r?\n/)
    .map((item) => item.trim())
    .filter(Boolean);
  if (!defines.some((item) => item.startsWith("ENV="))) {
    defines.unshift(`ENV=${config.envName}`);
  }
  if (environment.apiBaseUrl.trim() && !defines.some((item) => item.startsWith("API_BASE_URL="))) {
    defines.push(`API_BASE_URL=${environment.apiBaseUrl.trim()}`);
  }
  for (const define of defines) {
    const argument = `--dart-define=${define}`;
    if (!args.includes(argument)) args.push(argument);
  }
  return args;
}

export function defaultStore(): PackagerStore {
  return {
    version: 1,
    roots: [],
    selectedRoot: "",
    activeTab: "debug",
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
}

export function normalizeStore(value: unknown): PackagerStore {
  if (!value || typeof value !== "object") return defaultStore();
  const source = value as Partial<PackagerStore> & { root?: unknown };
  const legacyRoot = typeof source.root === "string" ? source.root : "";
  const roots = normalizeRootPaths([...(Array.isArray(source.roots) ? source.roots : []), legacyRoot]);
  const requestedRoot =
    typeof source.selectedRoot === "string" ? normalizeRootPath(source.selectedRoot) : "";
  const selectedRoot =
    roots.find((root) => rootPathKey(root) === rootPathKey(requestedRoot)) ?? roots[0] ?? "";
  return {
    version: 1,
    roots,
    selectedRoot,
    activeTab: normalizeActiveTab(source.activeTab),
    commandsByProject: normalizeCommandsRecord(source.commandsByProject),
    selectedCommandByProject: normalizeStringRecord(source.selectedCommandByProject),
    defaultCommandByProject: normalizeStringRecord(source.defaultCommandByProject),
    installerConfigByProject: normalizeInstallerConfigRecord(
      source.installerConfigByProject,
    ),
    selectedDeviceByProject: normalizeStringRecord(source.selectedDeviceByProject),
    selectedChildByRoot: normalizeStringRecord(source.selectedChildByRoot),
    savedSdkPaths: normalizeRootPaths([
      ...(Array.isArray(source.savedSdkPaths) ? source.savedSdkPaths : []),
      ...Object.values(normalizeStringRecord(source.sdkPathByProject)),
    ]),
    sdkPathByProject: normalizeStringRecord(source.sdkPathByProject),
    sessionModeByProject: normalizeModeRecord(source.sessionModeByProject),
    sessionProgramByProject: normalizeStringRecord(source.sessionProgramByProject),
    sessionArgsByProject: normalizeStringRecord(source.sessionArgsByProject),
    sessionProgramArgsByProject: normalizeStringArrayRecord(source.sessionProgramArgsByProject),
    sessionEnvByProject: normalizeNestedStringRecord(source.sessionEnvByProject),
    sessionEnvironmentNameByProject: normalizeStringRecord(source.sessionEnvironmentNameByProject),
    sessionAttachUriByProject: normalizeStringRecord(source.sessionAttachUriByProject),
    sessionRequestByProject: normalizeRequestRecord(source.sessionRequestByProject),
    sessionNoDebugByProject: normalizeBooleanRecord(source.sessionNoDebugByProject),
    sessionStopOnEntryByProject: normalizeBooleanRecord(source.sessionStopOnEntryByProject),
    sessionRunViaFlutterByProject: normalizeBooleanRecord(source.sessionRunViaFlutterByProject),
    sessionCustomToolByProject: normalizeStringRecord(source.sessionCustomToolByProject),
    autoHotReloadByProject: normalizeBooleanRecord(source.autoHotReloadByProject),
    launchImportsByProject: normalizeImportRecord(source.launchImportsByProject),
    selectedLaunchConfigByProject: normalizeStringRecord(source.selectedLaunchConfigByProject),
    breakpointsByProject: normalizeBreakpointRecord(source.breakpointsByProject),
  };
}
export function commandsForProject(
  store: PackagerStore,
  project: FlutterProject | null,
): BuildCommand[] {
  if (!project) return [];
  return store.commandsByProject[project.path]?.length
    ? store.commandsByProject[project.path]
    : defaultCommands();
}

export function defaultCommandForProject(
  store: PackagerStore,
  project: FlutterProject | null,
): BuildCommand | null {
  if (!project) return null;
  const commands = commandsForProject(store, project);
  const id =
    store.defaultCommandByProject[project.path] ?? store.selectedCommandByProject[project.path];
  return commands.find((command) => command.id === id) ?? commands[0] ?? null;
}

export function buildDefaultRunCommand(deviceId: string, mode: "debug" | "profile" | "release"): string {
  return `flutter run -d "${deviceId.replaceAll('"', '\\"')}" --${mode}`;
}
