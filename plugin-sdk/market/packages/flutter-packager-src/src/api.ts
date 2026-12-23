import type {
  AdbActionResponse,
  AdbQrPairingSession,
  AdbQrPollResponse,
  AdbStatusResponse,
  ArtifactMaintenanceResponse,
  CaptureCaInfo,
  CaptureCertPushResponse,
  CaptureCleanupResponse,
  CaptureConnectDeviceResponse,
  CaptureDeviceItem,
  CaptureDeviceProbe,
  CaptureExportResponse,
  CaptureFlowDetailResponse,
  CaptureMode,
  CapturePollResponse,
  CaptureProjectHooks,
  CaptureStatusResponse,
  FlutterProject,
  GitActionResponse,
  GitStatusResponse,
  DevToolsInfo,
  FlutterDevice,
  LaunchConfigImport,
  NetworkProfileResponse,
  NetworkRequestDetailResponse,
  PackageJobPoll,
  NsisCompressionMode,
  RefreshArtifactsResponse,
  FlutterSdkInfo,
  FlutterTestFile,
  SessionPollResponse,
  SessionSnapshot,
  TaskPollResponse,
  TaskSnapshot,
  SourcePage,
} from "./types";

interface TauriGlobal {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
}

declare global {
  interface Window {
    __TAURI__?: TauriGlobal;
  }
}

function tauri(): TauriGlobal {
  const bridge = window.__TAURI__;
  if (!bridge) throw new Error("宿主桥未注入（__TAURI__ 不存在）");
  return bridge;
}

function call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return tauri().core.invoke<T>("native_call", { method, params });
}

export const api = {
  pickFolder(purpose?: "sdk"): Promise<{ path: string | null }> {
    return call("pick_folder", { purpose });
  },

  importLaunchConfig(projectPath: string, workspacePath = ""): Promise<LaunchConfigImport> {
    return call("launch_config_import", {
      projectPath,
      workspacePath: workspacePath || null,
    });
  },

  scanProjects(root: string): Promise<{ root: string; projects: FlutterProject[] }> {
    return call("scan_projects", { root });
  },

  refreshArtifacts(projectPath: string): Promise<RefreshArtifactsResponse> {
    return call("refresh_artifacts", { projectPath });
  },

  gitStatus(projectPath: string): Promise<GitStatusResponse> {
    return call("git_status", { projectPath });
  },

  gitAction(params: {
    projectPath: string;
    action: string;
    message?: string;
    branch?: string;
    stageAll?: boolean;
  }): Promise<GitActionResponse> {
    return call("git_action", params);
  },

  packageStart(params: {
    projectPath: string;
    envName: string;
    appName: string;
    publisher: string;
    outputDirectory: string;
    buildNumber?: string | null;
    nsisCompression?: NsisCompressionMode;
  }): Promise<{ packageId: string }> {
    return call("package_start", params);
  },

  packagePoll(packageId: string, cursor = 0, limit = 5000): Promise<PackageJobPoll> {
    return call("package_poll", { packageId, cursor, limit });
  },

  packageCancel(packageId: string): Promise<{ cancelled: boolean }> {
    return call("package_cancel", { packageId });
  },

  archiveArtifacts(projectPath: string, paths: string[]): Promise<ArtifactMaintenanceResponse> {
    return call("artifact_archive", { projectPath, paths });
  },

  deleteArtifact(projectPath: string, path: string): Promise<ArtifactMaintenanceResponse> {
    return call("artifact_delete", { projectPath, path });
  },

  listDevices(
    projectPath: string,
    sdkPath = "",
    force = false,
  ): Promise<{ devices: FlutterDevice[]; sdk: FlutterSdkInfo }> {
    return call("list_devices", { projectPath, sdkPath: sdkPath || null, force });
  },

  adbStatus(projectPath: string): Promise<AdbStatusResponse> {
    return call("adb_status", { projectPath });
  },

  adbPair(params: {
    projectPath: string;
    host: string;
    pairingPort: number;
    pairingCode: string;
  }): Promise<AdbActionResponse> {
    return call("adb_pair", params);
  },

  adbConnect(projectPath: string, address: string): Promise<AdbActionResponse> {
    return call("adb_connect", { projectPath, address });
  },

  adbDisconnect(projectPath: string, address: string): Promise<AdbActionResponse> {
    return call("adb_disconnect", { projectPath, address });
  },

  adbRestart(projectPath: string): Promise<AdbActionResponse> {
    return call("adb_restart", { projectPath });
  },

  adbTcpip(projectPath: string, serial: string, port = 5555): Promise<AdbActionResponse> {
    return call("adb_tcpip", { projectPath, serial, port });
  },

  adbQrStart(projectPath: string): Promise<AdbQrPairingSession> {
    return call("adb_qr_start", { projectPath });
  },

  adbQrPoll(projectPath: string, sessionId: string): Promise<AdbQrPollResponse> {
    return call("adb_qr_poll", { projectPath, sessionId });
  },

  adbQrPair(
    projectPath: string,
    sessionId: string,
    address: string,
  ): Promise<AdbActionResponse> {
    return call("adb_qr_pair", { projectPath, sessionId, address });
  },

  adbQrCancel(sessionId: string): Promise<{ cancelled: boolean }> {
    return call("adb_qr_cancel", { sessionId });
  },

  listSdks(paths: string[]): Promise<FlutterSdkInfo[]> {
    return call("list_sdks", { paths });
  },

  resolveSdk(projectPath: string, sdkPath = ""): Promise<FlutterSdkInfo> {
    return call("resolve_sdk", { projectPath, sdkPath: sdkPath || null });
  },

  sessionStart(params: {
    projectPath: string;
    sdkPath?: string | null;
    deviceId: string;
    mode: "debug" | "profile" | "release";
    program?: string | null;
    args?: string[];
    programArgs?: string[];
    env?: Record<string, string>;
    noDebug?: boolean | null;
    stopOnEntry?: boolean;
    runViaFlutter?: boolean | null;
    customTool?: string | null;
    autoHotReload?: boolean;
    attachUri?: string | null;
    environmentName?: string | null;
  }): Promise<SessionSnapshot> {
    return call("session_start", params);
  },

  sessionPoll(
    sessionId: string,
    cursor: number,
    limit = 5000,
  ): Promise<SessionPollResponse> {
    return call("session_poll", { sessionId, cursor, limit });
  },

  sessionAction(
    sessionId: string,
    action: string,
    threadId?: number | null,
  ): Promise<{ result: unknown; snapshot: SessionSnapshot }> {
    return call("session_action", { sessionId, action, threadId: threadId ?? null });
  },

  sessionRequest(
    sessionId: string,
    command: string,
    argumentsValue: Record<string, unknown> = {},
  ): Promise<{ response: unknown; snapshot: SessionSnapshot }> {
    return call("session_request", {
      sessionId,
      command,
      arguments: argumentsValue,
    });
  },

  sessionList(): Promise<{ sessions: SessionSnapshot[] }> {
    return call("session_list");
  },

  sessionRemove(sessionId: string): Promise<{ removed: boolean }> {
    return call("session_remove", { sessionId });
  },

  sessionOpenDevtools(sessionId: string): Promise<DevToolsInfo> {
    return call("session_open_devtools", { sessionId });
  },

  sessionOpenDevtoolsExternal(sessionId: string): Promise<DevToolsInfo> {
    return call("session_open_devtools_external", { sessionId });
  },

  sessionNetworkProfile(
    sessionId: string,
    updatedSince?: number,
  ): Promise<NetworkProfileResponse> {
    return call("session_network_profile", {
      sessionId,
      updatedSince: updatedSince ?? null,
    });
  },

  sessionNetworkRequestDetail(
    sessionId: string,
    requestId: string,
  ): Promise<NetworkRequestDetailResponse> {
    return call("session_network_request_detail", { sessionId, requestId });
  },

  sessionNetworkClear(sessionId: string): Promise<{ cleared: boolean }> {
    return call("session_network_clear", { sessionId });
  },

  taskStart(params: {
    taskId?: string;
    projectPath: string;
    sdkPath?: string | null;
    kind: "build" | "command" | "test";
    command?: string | null;
    target?: string | null;
    args?: string[];
    outputDirectory?: string | null;
    artifactPrefix?: string | null;
    buildNumber?: string | null;
  }): Promise<TaskSnapshot> {
    return call("task_start", params);
  },

  taskPoll(taskId: string, cursor: number, limit = 5000): Promise<TaskPollResponse> {
    return call("task_poll", { taskId, cursor, limit });
  },

  taskCancel(taskId: string): Promise<{ cancelled: boolean }> {
    return call("task_cancel", { taskId });
  },

  taskList(): Promise<{ tasks: TaskSnapshot[] }> {
    return call("task_list");
  },

  taskRemove(taskId: string): Promise<{ removed: boolean }> {
    return call("task_remove", { taskId });
  },

  discoverTests(projectPath: string): Promise<{ tests: FlutterTestFile[] }> {
    return call("tests_discover", { projectPath });
  },

  readSource(params: {
    projectPath: string;
    sdkPath?: string;
    path: string;
    line: number;
    context?: number;
  }): Promise<SourcePage> {
    return call("source_read", params);
  },

  revealPath(path: string): Promise<void> {
    return call("reveal_path", { path });
  },

  captureStatus(): Promise<CaptureStatusResponse> {
    return call("capture_status");
  },

  captureListDevices(): Promise<{ devices: CaptureDeviceItem[] }> {
    return call("capture_list_devices");
  },

  captureConnectDevice(address: string): Promise<CaptureConnectDeviceResponse> {
    return call("capture_connect_device", { address });
  },

  captureProbeDevice(serial: string): Promise<CaptureDeviceProbe> {
    return call("capture_probe_device", { serial });
  },

  captureStart(params: {
    serial?: string | null;
    mode: CaptureMode;
    port: number;
    installSystemCert?: boolean;
    pushUserCert?: boolean;
  }): Promise<CaptureStatusResponse> {
    return call("capture_start", params);
  },

  captureStop(serial?: string | null): Promise<CaptureStatusResponse> {
    return call("capture_stop", { serial: serial ?? null });
  },

  capturePoll(sinceSeq?: number | null, limit = 500): Promise<CapturePollResponse> {
    return call("capture_poll", { sinceSeq: sinceSeq ?? null, limit });
  },

  captureDetail(id: number): Promise<CaptureFlowDetailResponse> {
    return call("capture_detail", { id });
  },

  captureClear(): Promise<{ ok: boolean }> {
    return call("capture_clear");
  },

  captureExport(params: {
    format: "har" | "json";
    redact: boolean;
    ids?: number[];
  }): Promise<CaptureExportResponse> {
    return call("capture_export", params);
  },

  captureCertInfo(regenerate = false): Promise<CaptureCaInfo> {
    return call("capture_cert_info", { regenerate });
  },

  captureCertPush(serial: string, installSystem: boolean): Promise<CaptureCertPushResponse> {
    return call("capture_cert_push", { serial, installSystem });
  },

  captureCleanupDevice(serial: string): Promise<CaptureCleanupResponse> {
    return call("capture_cleanup_device", { serial });
  },

  captureCheckProjectHooks(projectPath: string): Promise<CaptureProjectHooks> {
    return call("capture_check_project_hooks", { projectPath });
  },

  captureDiagLog(): Promise<{ path: string; content: string }> {
    return call("capture_diag_log");
  },

  async copyText(text: string): Promise<void> {
    try {
      await tauri().core.invoke("clipboard_write", { text });
    } catch {
      await navigator.clipboard.writeText(text);
    }
  },

  loadStore<T>(): Promise<T | null> {
    return tauri().core.invoke<T | null>("storage_load");
  },

  saveStore<T>(data: T): Promise<void> {
    return tauri().core.invoke("storage_save", { data });
  },
};
