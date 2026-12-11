export type PackagerTab = "debug" | "package" | "git";
export type DebugView = "config" | "session" | "tests";
export type RepositoryView = "git" | "commands";
export type RunMode = "debug" | "profile" | "release";
export type RunStream = "stdout" | "stderr";

export interface InstallerFile {
  path: string;
  name: string;
  size: number;
  modifiedMs: number;
  kind: "apk" | "aab" | "ipa" | "nsis";
}

export interface GitSummary {
  isRepo: boolean;
  repoRoot: string | null;
  branch: string | null;
  dirty: number;
  lastCommit: string | null;
}

export interface FlutterProject {
  path: string;
  kind: "workspace" | "app" | "library";
  name: string;
  version: string;
  description: string;
  hasAndroid?: boolean;
  hasIos?: boolean;
  hasWindows: boolean;
  releaseDir: string | null;
  exePath: string | null;
  installerScript: string | null;
  installerKind: "inno" | "nsis" | "custom" | "none";
  installers: InstallerFile[];
  artifacts: InstallerFile[];
  git: GitSummary;
}

export interface GitFileChange {
  status: string;
  path: string;
}

export interface GitStatusResponse {
  summary: GitSummary;
  files: GitFileChange[];
  branches: string[];
  upstream: string;
  aheadBehind: string;
}

export interface GitActionResponse {
  ok: boolean;
  code: number;
  output: string;
  status: GitStatusResponse;
}

export interface RunLine {
  stream: RunStream;
  text: string;
}

export interface BuildCommand {
  id: string;
  name: string;
  command: string;
}

export type PackagingPlatform = "android" | "ios" | "windows";
export type AndroidPackageTarget = "apk" | "appbundle";
export type IosPackageTarget = "ios" | "ipa";

export interface PackagingEnvironmentProfile {
  flavor: string;
  target: string;
  apiBaseUrl: string;
  dartDefines: string;
}

export interface InstallerConfig {
  envName: string;
  appName: string;
  publisher: string;
  platform: PackagingPlatform;
  androidTarget: AndroidPackageTarget;
  iosTarget: IosPackageTarget;
  createWindowsInstaller: boolean;
  args: string;
  outputDirectory: string;
  installerOutputDirectory: string;
  environmentProfiles: Record<string, PackagingEnvironmentProfile>;
}

export interface FlutterDevice {
  id: string;
  name: string;
  platform: string;
  emulator: boolean;
  sdk: string | null;
  isSupported: boolean;
  capabilities: unknown;
}

export interface AdbDevice {
  serial: string;
  state: string;
  model: string | null;
  product: string | null;
  device: string | null;
  transportId: string | null;
  network: boolean;
}

export interface AdbMdnsService {
  name: string;
  serviceType: string;
  kind: "pairing" | "connect" | "other" | string;
  address: string;
}

export interface AdbStatusResponse {
  available: boolean;
  adbPath: string | null;
  version: string | null;
  devices: AdbDevice[];
  mdnsServices: AdbMdnsService[];
  error: string | null;
}

export interface AdbActionResponse {
  message: string;
  output: string;
  status: AdbStatusResponse;
}

export interface AdbQrPairingSession {
  sessionId: string;
  serviceName: string;
  qrSvg: string;
  expiresAtMs: number;
}

export interface AdbQrPollResponse {
  state: "waiting" | "found" | "expired";
  service: AdbMdnsService | null;
}

export interface FlutterSdkInfo {
  path: string;
  source: string;
  version: string;
}

export interface DevToolsInfo {
  url: string;
  port: number;
}

export interface LaunchConfigIssue {
  severity: "warning" | "error" | string;
  field: string | null;
  message: string;
}

export interface LaunchConfiguration {
  id: string;
  name: string;
  type: string;
  request: "launch" | "attach" | string;
  program: string;
  cwd: string;
  args: string[];
  toolArgs: string[];
  env: Record<string, string>;
  envFile: string | null;
  vmServiceUri: string | null;
  deviceId: string | null;
  mode: RunMode;
  noDebug: boolean;
  stopOnEntry: boolean;
  runViaFlutter: boolean;
  customTool: string | null;
  sdkPath: string | null;
  raw: unknown;
  warnings: LaunchConfigIssue[];
  unsupportedFields: string[];
  applicable: boolean;
}

export interface LaunchCompound {
  name: string;
  configurations: string[];
  raw: unknown;
  warnings: LaunchConfigIssue[];
}

export interface LaunchConfigImport {
  path: string;
  projectPath: string;
  workspaceFolder: string;
  importedAt: number;
  version: unknown;
  configurations: LaunchConfiguration[];
  compounds: LaunchCompound[];
  inputs: unknown[];
}

export interface NetworkRequestData {
  headers?: Record<string, unknown> | null;
  connectionInfo?: Record<string, unknown> | null;
  contentLength?: number | null;
  cookies?: string[] | null;
  error?: string | null;
  isRedirect?: boolean | null;
  reasonPhrase?: string | null;
  redirects?: Array<Record<string, unknown>> | null;
  statusCode?: number | null;
}

export interface NetworkRequest {
  id: string;
  isolateId: string;
  method: string;
  uri: string;
  startTime: number;
  endTime?: number | null;
  request?: NetworkRequestData | null;
  response?: NetworkRequestData | null;
}

export interface NetworkRequestDetail extends NetworkRequest {
  requestBody?: number[] | null;
  responseBody?: number[] | null;
}

export interface NetworkProfile {
  timestamp: number;
  requests: NetworkRequest[];
}

export interface NetworkProfileResponse {
  profile: NetworkProfile;
  recording: boolean;
}

export interface NetworkRequestDetailResponse {
  detail: NetworkRequestDetail;
  truncated: boolean;
  limitBytes: number;
}

export interface FlutterTestFile {
  path: string;
  name: string;
  size: number;
}

export interface SourcePage {
  path: string;
  startLine: number;
  endLine: number;
  line: number;
  lines: string[];
}

export type SessionState =
  | "preparing"
  | "starting"
  | "running"
  | "paused"
  | "stopping"
  | "ended"
  | "failed";

export interface SessionSnapshot {
  sessionId: string;
  projectPath: string;
  sdkPath: string;
  sdkSource: string;
  sdkVersion: string;
  deviceId: string;
  mode: RunMode;
  environmentName: string | null;
  state: SessionState;
  operation: string | null;
  error: string | null;
  exitCode: number | null;
  startedMs: number;
  elapsedMs: number;
  serviceUri: string | null;
  capabilities: Record<string, unknown>;
  threads: Array<{ id: number; name?: string }>;
  attached: boolean;
  autoHotReload: boolean;
}

export interface SessionPollResponse {
  snapshot: SessionSnapshot;
  lines: RunLine[];
  nextCursor: number;
  droppedBefore: number;
}

export type TaskState =
  | "starting"
  | "running"
  | "stopping"
  | "succeeded"
  | "failed"
  | "cancelled";

export interface TaskSnapshot {
  id: string;
  projectPath: string;
  kind: "build" | "command" | "test" | string;
  target: string | null;
  command: string | null;
  sdkPath: string | null;
  sdkSource: string | null;
  sdkVersion: string | null;
  state: TaskState;
  running: boolean;
  exitCode: number | null;
  startedMs: number;
  elapsedMs: number;
  artifact: string | null;
  outputDirectory: string | null;
  version: string | null;
  error: string | null;
}

export interface TaskPollResponse {
  snapshot: TaskSnapshot;
  lines: RunLine[];
  nextCursor: number;
  droppedBefore: number;
}

export interface PackagerStore {
  version: 1;
  /** 用户主动导入的工程根目录列表；同一路径只保留一次。 */
  roots: string[];
  /** 当前左侧选中的工程根目录。 */
  selectedRoot: string;
  commandsByProject: Record<string, BuildCommand[]>;
  selectedCommandByProject: Record<string, string>;
  /** 每个工程用于顶部“构建项目”的默认打包预设。 */
  defaultCommandByProject: Record<string, string>;
  installerConfigByProject: Record<string, InstallerConfig>;
  selectedDeviceByProject: Record<string, string>;
  selectedChildByRoot: Record<string, string>;
  savedSdkPaths: string[];
  sdkPathByProject: Record<string, string>;
  sessionModeByProject: Record<string, RunMode>;
  sessionProgramByProject: Record<string, string>;
  sessionArgsByProject: Record<string, string>;
  sessionProgramArgsByProject: Record<string, string[]>;
  sessionEnvByProject: Record<string, Record<string, string>>;
  sessionEnvironmentNameByProject: Record<string, string>;
  sessionAttachUriByProject: Record<string, string>;
  sessionRequestByProject: Record<string, "launch" | "attach">;
  sessionNoDebugByProject: Record<string, boolean>;
  sessionStopOnEntryByProject: Record<string, boolean>;
  sessionRunViaFlutterByProject: Record<string, boolean>;
  sessionCustomToolByProject: Record<string, string>;
  autoHotReloadByProject: Record<string, boolean>;
  launchImportsByProject: Record<string, LaunchConfigImport>;
  selectedLaunchConfigByProject: Record<string, string>;
  breakpointsByProject: Record<string, Record<string, number[]>>;
}

export type ImportedRootStatus = "idle" | "ready" | "error";

export interface ImportedRootInfo {
  path: string;
  name: string;
  kind: FlutterProject["kind"] | null;
  childCount: number;
  status: ImportedRootStatus;
  error: string;
  searchText: string;
}

export interface PackageResponse {
  releaseDir: string;
  exePath: string;
  installers: InstallerFile[];
  newest: InstallerFile | null;
}

export type PackageJobState = "running" | "succeeded" | "failed" | "cancelled";

export interface PackageJobPoll {
  packageId: string;
  state: PackageJobState;
  running: boolean;
  result: PackageResponse | null;
  error: string | null;
  elapsedMs: number;
  command: string | null;
  exitCode: number | null;
  lines: RunLine[];
  nextCursor: number;
  droppedBefore: number;
}

export interface ArtifactMaintenanceResponse {
  action: "archive" | "delete";
  archivedDir: string | null;
  moved: string[];
  deleted: string[];
}
