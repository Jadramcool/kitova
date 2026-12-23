import { computed, onBeforeUnmount, reactive, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import { defaultPackagingEnvironments } from "../lib/model";
import {
  mergeSessionEnvironmentArgs,
  resolveSessionEnvironment,
} from "../lib/sessionEnvironment";
import type {
  DevToolsInfo,
  FlutterDevice,
  FlutterProject,
  PackagerStore,
  PackagingEnvironmentProfile,
  RunLine,
  RunMode,
  SessionSnapshot,
} from "../types";

type NoticeTone = "ok" | "err" | "muted";

interface Options {
  getProject: () => FlutterProject | null;
  notify: (message: string, tone?: NoticeTone, timeout?: number) => void;
}

interface DevToolsState {
  loading: boolean;
  error: string;
  url: string;
  port: number | null;
}

const emptyDevToolsState: DevToolsState = {
  loading: false,
  error: "",
  url: "",
  port: null,
};

export function useFlutterSessions(store: PackagerStore, options: Options) {
  const devices = shallowRef<FlutterDevice[]>([]);
  const devicesLoading = shallowRef(false);
  const sessions = shallowRef<SessionSnapshot[]>([]);
  const activeSessionId = shallowRef("");
  const devtoolsBySession = reactive<Record<string, DevToolsState>>({});
  const logsBySession = reactive<Record<string, RunLine[]>>({});
  const cursors = new Map<string, number>();
  let pollTimer: number | undefined;
  let polling = false;
  let deviceRequest = 0;

  const selectedDeviceId = computed(() => {
    const project = options.getProject();
    return project ? (store.selectedDeviceByProject[project.path] ?? "") : "";
  });

  const selectedDevice = computed(
    () => devices.value.find((device) => device.id === selectedDeviceId.value) ?? null,
  );

  const sessionMode = computed<RunMode>({
    get() {
      const project = options.getProject();
      return project ? (store.sessionModeByProject[project.path] ?? "debug") : "debug";
    },
    set(mode) {
      const project = options.getProject();
      if (project) store.sessionModeByProject[project.path] = mode;
    },
  });

  const sessionProgram = computed({
    get() {
      const project = options.getProject();
      return project ? (store.sessionProgramByProject[project.path] ?? "") : "";
    },
    set(value: string) {
      const project = options.getProject();
      if (project) store.sessionProgramByProject[project.path] = value;
    },
  });

  const sessionArgs = computed({
    get() {
      const project = options.getProject();
      return project ? (store.sessionArgsByProject[project.path] ?? "") : "";
    },
    set(value: string) {
      const project = options.getProject();
      if (project) store.sessionArgsByProject[project.path] = value;
    },
  });

  const sessionProgramArgs = computed({
    get() {
      const project = options.getProject();
      return project ? (store.sessionProgramArgsByProject[project.path] ?? []).join("\n") : "";
    },
    set(value: string) {
      const project = options.getProject();
      if (project) {
        store.sessionProgramArgsByProject[project.path] = value
          .split(/\r?\n/)
          .map((item) => item.trim())
          .filter(Boolean);
      }
    },
  });

  const sessionRequest = computed({
    get(): "launch" | "attach" {
      const project = options.getProject();
      return project ? (store.sessionRequestByProject[project.path] ?? "launch") : "launch";
    },
    set(value: "launch" | "attach") {
      const project = options.getProject();
      if (project) store.sessionRequestByProject[project.path] = value;
    },
  });

  const sessionAttachUri = computed({
    get() {
      const project = options.getProject();
      return project ? (store.sessionAttachUriByProject[project.path] ?? "") : "";
    },
    set(value: string) {
      const project = options.getProject();
      if (project) store.sessionAttachUriByProject[project.path] = value;
    },
  });

  const autoHotReload = computed({
    get() {
      const project = options.getProject();
      return project ? Boolean(store.autoHotReloadByProject[project.path]) : false;
    },
    set(value: boolean) {
      const project = options.getProject();
      if (project) store.autoHotReloadByProject[project.path] = value;
    },
  });

  const sessionEnvironmentProfiles = computed<Record<string, PackagingEnvironmentProfile>>(
    () => {
      const project = options.getProject();
      const profiles = project
        ? store.installerConfigByProject[project.path]?.environmentProfiles
        : undefined;
      return profiles && Object.keys(profiles).length
        ? profiles
        : defaultPackagingEnvironments();
    },
  );

  const sessionEnvironmentName = computed({
    get() {
      const project = options.getProject();
      const name = project
        ? (store.sessionEnvironmentNameByProject[project.path] ?? "")
        : "";
      return name && sessionEnvironmentProfiles.value[name] ? name : "";
    },
    set(value: string) {
      const project = options.getProject();
      if (!project) return;
      const normalized = value.trim();
      if (normalized) store.sessionEnvironmentNameByProject[project.path] = normalized;
      else delete store.sessionEnvironmentNameByProject[project.path];
    },
  });

  const sessionEnvironment = computed(() =>
    resolveSessionEnvironment(
      sessionEnvironmentName.value,
      sessionEnvironmentProfiles.value,
    ),
  );

  const effectiveSessionProgram = computed(() =>
    sessionRequest.value === "launch"
      ? sessionEnvironment.value.target || sessionProgram.value
      : sessionProgram.value,
  );

  const effectiveSessionArgs = computed(() => {
    const toolArgs = parseToolArgs(sessionArgs.value);
    return sessionRequest.value === "launch"
      ? mergeSessionEnvironmentArgs(
          toolArgs,
          sessionEnvironmentProfiles.value,
          sessionEnvironmentName.value,
        )
      : toolArgs;
  });

  const activeSession = computed(
    () => sessions.value.find((session) => session.sessionId === activeSessionId.value) ?? null,
  );

  const activeLines = computed(() =>
    activeSessionId.value ? (logsBySession[activeSessionId.value] ?? []) : [],
  );
  const activeDevtools = computed(
    () =>
      (activeSessionId.value ? devtoolsBySession[activeSessionId.value] : null) ??
      emptyDevToolsState,
  );

  const runningSessions = computed(() =>
    sessions.value.filter((session) =>
      ["preparing", "starting", "running", "paused", "stopping"].includes(session.state),
    ),
  );

  function mergeSession(snapshot: SessionSnapshot) {
    const next = sessions.value.filter((session) => session.sessionId !== snapshot.sessionId);
    next.push(snapshot);
    next.sort((left, right) => right.startedMs - left.startedMs);
    sessions.value = next;
  }

  function parseToolArgs(value: string): string[] {
    return value
      .split(/\r?\n/)
      .map((item) => item.trim())
      .filter(Boolean);
  }

  function appendLines(sessionId: string, lines: RunLine[], droppedBefore: number, cursor: number) {
    const current = logsBySession[sessionId] ?? [];
    const previousCursor = cursors.get(sessionId) ?? 0;
    if (droppedBefore > previousCursor) {
      current.push({ stream: "stderr", text: "… 较早日志已由宿主裁剪 …" });
    }
    current.push(...lines);
    if (current.length > 5000) current.splice(0, current.length - 5000);
    logsBySession[sessionId] = current;
    cursors.set(sessionId, cursor);
  }

  async function loadDevices(silent = false, force = false) {
    const project = options.getProject();
    if (!project || project.kind === "workspace") return;
    const request = ++deviceRequest;
    const sdkPath = store.sdkPathByProject[project.path] ?? "";
    devicesLoading.value = true;
    devices.value = [];
    try {
      const response = await api.listDevices(project.path, sdkPath, force);
      if (
        request !== deviceRequest ||
        options.getProject()?.path !== project.path ||
        (store.sdkPathByProject[project.path] ?? "") !== sdkPath
      ) return;
      devices.value = response.devices;
      const current = selectedDeviceId.value;
      if (!response.devices.some((device) => device.id === current)) {
        const preferred =
          response.devices.find((device) => device.isSupported) ?? response.devices[0];
        if (preferred) store.selectedDeviceByProject[project.path] = preferred.id;
        else delete store.selectedDeviceByProject[project.path];
      }
      if (!silent) {
        options.notify(
          response.devices.length
            ? `已发现 ${response.devices.length} 个 Flutter 设备`
            : "没有发现可用 Flutter 设备",
          response.devices.length ? "ok" : "muted",
        );
      }
    } catch (error) {
      if (request === deviceRequest && !silent) options.notify(`设备识别失败：${errorMessage(error)}`, "err", 7000);
    } finally {
      if (request === deviceRequest) devicesLoading.value = false;
    }
  }

  async function startSession() {
    const project = options.getProject();
    if (!project || project.kind === "workspace") {
      options.notify("请选择具体 Flutter 应用后再启动", "err");
      return null;
    }
    const request = sessionRequest.value;
    if (request === "attach" && !sessionAttachUri.value.trim()) {
      options.notify("Attach 配置缺少 VM Service URI", "err");
      return null;
    }
    if (request === "launch" && !selectedDeviceId.value) {
      await loadDevices(true);
    }
    if (request === "launch" && !selectedDeviceId.value) {
      options.notify("没有可用设备", "err");
      return null;
    }
    try {
      const snapshot = await api.sessionStart({
        projectPath: project.path,
        sdkPath: store.sdkPathByProject[project.path] || null,
        deviceId: selectedDeviceId.value || "attach",
        mode: sessionMode.value,
        program: effectiveSessionProgram.value || null,
        args: effectiveSessionArgs.value,
        programArgs: sessionProgramArgs.value
          .split(/\r?\n/)
          .map((item) => item.trim())
          .filter(Boolean),
        env: store.sessionEnvByProject[project.path] ?? {},
        noDebug: store.sessionNoDebugByProject[project.path] ?? null,
        stopOnEntry: store.sessionStopOnEntryByProject[project.path] ?? false,
        runViaFlutter: store.sessionRunViaFlutterByProject[project.path] ?? true,
        customTool: store.sessionCustomToolByProject[project.path] || null,
        autoHotReload: autoHotReload.value,
        attachUri: request === "attach" ? sessionAttachUri.value.trim() : null,
        environmentName: request === "launch" ? sessionEnvironmentName.value || null : null,
      });
      mergeSession(snapshot);
      activeSessionId.value = snapshot.sessionId;
      logsBySession[snapshot.sessionId] = [];
      cursors.set(snapshot.sessionId, 0);
      startPolling();
      options.notify(
        sessionEnvironmentName.value
          ? `Flutter 会话已启动 · ${sessionEnvironmentName.value}`
          : "Flutter 会话已启动",
        "ok",
      );
      return snapshot;
    } catch (error) {
      options.notify(`启动会话失败：${errorMessage(error)}`, "err", 8000);
      return null;
    }
  }

  async function refreshSessions() {
    try {
      const response = await api.sessionList();
      sessions.value = response.sessions;
      if (!activeSessionId.value && sessions.value[0]) {
        activeSessionId.value = sessions.value[0].sessionId;
      }
    } catch {
      // Session polling reports the actionable error; list refresh is best effort.
    }
  }

  async function pollSessions() {
    if (polling || !sessions.value.length) return;
    const pollable = sessions.value.filter(
      (session) =>
        ["preparing", "starting", "running", "paused", "stopping"].includes(session.state) ||
        (session.sessionId === activeSessionId.value &&
          (cursors.get(session.sessionId) ?? 0) === 0),
    );
    if (!pollable.length) {
      if (pollTimer) window.clearInterval(pollTimer);
      pollTimer = undefined;
      return;
    }
    polling = true;
    try {
      const results = await Promise.allSettled(
        pollable.map((session) =>
          api.sessionPoll(
            session.sessionId,
            cursors.get(session.sessionId) ?? 0,
            2000,
          ),
        ),
      );
      for (const result of results) {
        if (result.status !== "fulfilled") continue;
        const page = result.value;
        mergeSession(page.snapshot);
        appendLines(
          page.snapshot.sessionId,
          page.lines,
          page.droppedBefore,
          page.nextCursor,
        );
      }
    } finally {
      polling = false;
    }
  }

  function startPolling() {
    if (pollTimer) return;
    pollTimer = window.setInterval(() => void pollSessions(), 800);
  }

  async function action(actionName: string, threadId?: number | null) {
    const session = activeSession.value;
    if (!session) return;
    try {
      const response = await api.sessionAction(session.sessionId, actionName, threadId);
      mergeSession(response.snapshot);
      if (actionName === "hotReload" || actionName === "hotRestart") {
        options.notify(actionName === "hotReload" ? "热重载完成" : "热重启完成", "ok");
      }
    } catch (error) {
      options.notify(`会话操作失败：${errorMessage(error)}`, "err", 7000);
    }
  }

  async function request(command: string, argumentsValue: Record<string, unknown> = {}) {
    const session = activeSession.value;
    if (!session) return null;
    try {
      const response = await api.sessionRequest(session.sessionId, command, argumentsValue);
      mergeSession(response.snapshot);
      return response.response;
    } catch (error) {
      options.notify(`调试请求失败：${errorMessage(error)}`, "err", 7000);
      return null;
    }
  }

  async function removeSession(session: SessionSnapshot) {
    try {
      await api.sessionRemove(session.sessionId);
    } finally {
      sessions.value = sessions.value.filter((item) => item.sessionId !== session.sessionId);
      delete logsBySession[session.sessionId];
      delete devtoolsBySession[session.sessionId];
      cursors.delete(session.sessionId);
      if (activeSessionId.value === session.sessionId) {
        activeSessionId.value = sessions.value[0]?.sessionId ?? "";
      }
    }
  }

  function selectSession(sessionId: string) {
    activeSessionId.value = sessionId;
    startPolling();
  }

  function clearActiveLogs() {
    if (activeSessionId.value) {
      logsBySession[activeSessionId.value] = [];
    }
  }

  function devtoolsState(sessionId: string): DevToolsState {
    if (!devtoolsBySession[sessionId]) {
      devtoolsBySession[sessionId] = { ...emptyDevToolsState };
    }
    return devtoolsBySession[sessionId];
  }

  async function ensureDevtools(external: boolean): Promise<DevToolsInfo | null> {
    const session = activeSession.value;
    if (!session) return null;
    const state = devtoolsState(session.sessionId);
    state.loading = true;
    state.error = "";
    try {
      const info = external
        ? await api.sessionOpenDevtoolsExternal(session.sessionId)
        : await api.sessionOpenDevtools(session.sessionId);
      state.url = info.url;
      state.port = info.port;
      if (external) options.notify("已在外部浏览器打开 DevTools", "ok");
      return info;
    } catch (error) {
      const message = errorMessage(error);
      state.error = message;
      options.notify(
        `${external ? "外部打开" : "启动内嵌"} DevTools 失败：${message}`,
        "err",
        7000,
      );
      return null;
    } finally {
      state.loading = false;
    }
  }

  async function openDevtools(): Promise<DevToolsInfo | null> {
    return ensureDevtools(false);
  }

  async function openDevtoolsExternal(): Promise<DevToolsInfo | null> {
    return ensureDevtools(true);
  }

  function selectDevice(id: string) {
    const project = options.getProject();
    if (project) store.selectedDeviceByProject[project.path] = id;
  }

  onBeforeUnmount(() => {
    if (pollTimer) window.clearInterval(pollTimer);
    for (const session of runningSessions.value) {
      void api.sessionRemove(session.sessionId).catch(() => undefined);
    }
  });

  return {
    devices,
    devicesLoading,
    sessions,
    activeSessionId,
    activeSession,
    activeLines,
    activeDevtools,
    runningSessions,
    selectedDeviceId,
    selectedDevice,
    sessionMode,
    sessionProgram,
    sessionArgs,
    sessionProgramArgs,
    sessionRequest,
    sessionEnvironmentProfiles,
    sessionEnvironmentName,
    sessionEnvironment,
    effectiveSessionProgram,
    effectiveSessionArgs,
    sessionAttachUri,
    autoHotReload,
    loadDevices,
    refreshSessions,
    startSession,
    pollSessions,
    startPolling,
    action,
    request,
    removeSession,
    selectSession,
    selectDevice,
    clearActiveLogs,
    openDevtools,
    openDevtoolsExternal,
  };
}
