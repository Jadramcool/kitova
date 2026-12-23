<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import CommandsTab from "./components/CommandsTab.vue";
import GitTab from "./components/GitTab.vue";
import CaptureWorkspace from "./components/workbench/CaptureWorkspace.vue";
import PackagingWorkspace from "./components/workbench/PackagingWorkspace.vue";
import ProjectWorkspace from "./components/workbench/ProjectWorkspace.vue";
import SessionWorkspace from "./components/workbench/SessionWorkspace.vue";
import TestWorkspace from "./components/workbench/TestWorkspace.vue";
import WorkbenchSidebar from "./components/workbench/WorkbenchSidebar.vue";
import WorkflowBar from "./components/workbench/WorkflowBar.vue";
import { useCompletedBuildSync } from "./composables/useCompletedBuildSync";
import { useDeviceCapture } from "./composables/useDeviceCapture";
import { useFlutterPackager } from "./composables/useFlutterPackager";
import {
  packagingArgs,
  packagingArtifactPrefix,
  packagingTarget,
  resolveEffectiveVersion,
} from "./lib/model";
import {
  resolvePrimaryAction,
  type WorkspaceAction,
} from "./lib/workbenchActions";
import type {
  DebugView,
  HostView,
  PackagerTab,
  RepositoryView,
  SessionSnapshot,
  TaskSnapshot,
} from "./types";

const win = getCurrentWindow();
const kit = useFlutterPackager();
const hostView = shallowRef<HostView>("workbench");
const captureMounted = shallowRef(false);
const captureWorkspaceRef = useTemplateRef<InstanceType<typeof CaptureWorkspace>>("captureWorkspaceRef");
const capture = useDeviceCapture({
  notify: kit.showNotice,
  onPreferencesChange: (prefs) => {
    kit.store.captureMode = prefs.mode;
    kit.store.capturePort = prefs.port;
    kit.store.captureExportRedact = prefs.exportRedact;
  },
});
const completedBuildSync = useCompletedBuildSync({
  getTasks: () => kit.tasks.tasks.value,
  refreshProject: kit.refreshProject,
  packageInstaller: kit.packageInstaller,
});

const debugView = shallowRef<DebugView>("config");
const repositoryView = shallowRef<RepositoryView>("git");
// Lazily mount heavy workflow panels on first visit and keep them alive with v-show.
const mountedTabs = ref<Record<PackagerTab, boolean>>({
  debug: false,
  package: false,
  git: false,
});

watch(
  kit.activeTab,
  (tab) => {
    mountedTabs.value[tab] = true;
  },
  { immediate: true },
);

function normalizePath(path: string): string {
  return path.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLocaleLowerCase();
}

function owningRoot(path: string): string {
  const candidate = normalizePath(path);
  return (
    [...kit.store.roots]
      .sort((left, right) => right.length - left.length)
      .find((root) => {
        const key = normalizePath(root);
        return candidate === key || candidate.startsWith(`${key}/`);
      }) ?? ""
  );
}

const selectedProject = computed(() => kit.selectedProject.value);
const selectedName = computed(() => selectedProject.value?.name ?? "未选择工程");
const kindLabel = computed(() => {
  if (selectedProject.value?.kind === "workspace") return "工作区";
  if (selectedProject.value?.kind === "library") return "库";
  if (selectedProject.value?.kind === "app") return "应用";
  return "未选择";
});
const branchLabel = computed(() =>
  selectedProject.value?.git.isRepo ? selectedProject.value.git.branch || "detached" : "",
);
const selectedSession = computed(() => {
  const session = kit.sessions.activeSession.value;
  const project = selectedProject.value;
  if (!session || !project) return null;
  return normalizePath(session.projectPath) === normalizePath(project.path) ? session : null;
});
const selectedSessionLines = computed(() =>
  selectedSession.value ? kit.sessions.activeLines.value : [],
);
const selectedRunningSessions = computed(() => {
  const project = selectedProject.value;
  if (!project) return [];
  return kit.sessions.runningSessions.value.filter(
    (session) => normalizePath(session.projectPath) === normalizePath(project.path),
  );
});
const currentTask = computed(() => kit.tasks.activeTask.value);
const currentProjectTask = computed(() => {
  const task = currentTask.value;
  const project = selectedProject.value;
  if (!task || !project) return null;
  return normalizePath(task.projectPath) === normalizePath(project.path) ? task : null;
});
const activePackageTask = computed(() =>
  currentProjectTask.value?.kind === "build" ? currentProjectTask.value : null,
);
const activeTestTask = computed(() =>
  currentProjectTask.value?.kind === "test" ? currentProjectTask.value : null,
);
const activeCommandTask = computed(() =>
  currentProjectTask.value?.kind === "command" ? currentProjectTask.value : null,
);
const activeTestLines = computed(() =>
  activeTestTask.value ? kit.tasks.activeLines.value : [],
);
const activeCommandLines = computed(() =>
  activeCommandTask.value ? kit.tasks.activeLines.value : [],
);
const packageJobVisible = computed(() =>
  Boolean(kit.packageLines.value.length || kit.packageTask.value || kit.packageError.value),
);
const packagingOutputLines = computed(() => {
  if (packageJobVisible.value) return kit.packageLines.value;
  return activePackageTask.value ? kit.tasks.activeLines.value : [];
});

const sessionActive = computed(() =>
  selectedSession.value
    ? ["preparing", "starting", "running", "paused", "stopping"].includes(
        selectedSession.value.state,
      )
    : false,
);

const primaryAction = computed<WorkspaceAction | null>(() => {
  const project = selectedProject.value;
  if (!project) return null;
  const platform = kit.installerConfig.value.platform;
  return resolvePrimaryAction({
    tab: kit.activeTab.value,
    debugView: debugView.value,
    isWorkspace: project.kind === "workspace",
    isApp: project.kind === "app",
    sessionActive: sessionActive.value,
    sessionStopping: selectedSession.value?.state === "stopping",
    taskRunning: Boolean(activePackageTask.value?.running),
    packaging: kit.packaging.value,
    projectVersion: project.version,
    platform,
    platformAvailable:
      platform === "android"
        ? project.hasAndroid !== false
        : platform === "ios"
          ? project.hasIos !== false
          : project.hasWindows,
    hostSupportsPlatform:
      platform !== "ios" || /Macintosh|Mac OS X/i.test(navigator.userAgent),
  });
});

const operationStatus = computed<{
  label: string;
  detail: string;
  tone: "idle" | "running" | "success" | "warning" | "error";
}>(() => {
  if (kit.scanning.value) {
    return { label: "读取项目中", detail: "正在扫描 Flutter 工程", tone: "running" };
  }
  if (kit.packaging.value) {
    return {
      label: "生成安装包中",
      detail: `${selectedName.value} · 正在生成安装包`,
      tone: "running",
    };
  }
  if (activePackageTask.value?.running) {
    return {
      label: "打包中",
      detail: `${selectedName.value} · ${activePackageTask.value.command ?? "打包任务运行中"}`,
      tone: "running",
    };
  }
  if (selectedSession.value?.error) {
    return {
      label: "调试失败",
      detail: `${selectedName.value} · ${selectedSession.value.error}`,
      tone: "error",
    };
  }
  if (selectedRunningSessions.value.length) {
    return {
      label: `${selectedRunningSessions.value.length} 个调试会话`,
      detail: `${selectedName.value} · Flutter 调试会话运行中`,
      tone: "running",
    };
  }
  if (kit.tasks.runningTasks.value.length) {
    return {
      label: `${kit.tasks.runningTasks.value.length} 个后台任务`,
      detail: `${selectedName.value} · 后台任务运行中`,
      tone: "running",
    };
  }
  if (selectedProject.value?.git.dirty) {
    return {
      label: `${selectedProject.value.git.dirty} 个未提交变更`,
      detail: `${selectedName.value} · ${selectedProject.value.git.dirty} 个未提交变更`,
      tone: "warning",
    };
  }
  if (selectedProject.value) {
    return {
      label: "工作台就绪",
      detail: `${selectedName.value} · ${selectedProject.value.version || "未声明版本"}`,
      tone: "success",
    };
  }
  if (kit.hasImportedRoot.value) {
    return { label: "等待读取项目", detail: "已导入项目，等待读取工程信息", tone: "idle" };
  }
  return { label: "未选择项目", detail: "请先从左侧导入并选择 Flutter 工程", tone: "idle" };
});
const statusLabel = computed(() => operationStatus.value.label);
const statusTone = computed(() => operationStatus.value.tone);
const footerStatus = computed(() => operationStatus.value.detail);
const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (operationStatus.value.tone === "error") return "err";
  if (operationStatus.value.tone === "warning" || operationStatus.value.tone === "idle") {
    return "muted";
  }
  return selectedProject.value ? "ok" : "muted";
});

function setHostView(view: HostView): void {
  if (view !== "workbench" && view !== "capture") return;
  hostView.value = view;
  if (view === "capture") {
    if (!captureMounted.value) {
      captureMounted.value = true;
      void capture.activate();
    } else {
      void capture.refreshStatus();
    }
  }
  syncChrome();
}

const chromeBadge = computed(() => {
  if (capture.hasDirty.value) return "代理残留 · 需恢复";
  if (capture.running.value) return `抓包中 · ${capture.flows.value.length} 条`;
  return hostView.value === "capture" ? "独立抓包模式" : "本地开发工具";
});

const captureFooterStatus = computed(() => {
  if (capture.hasDirty.value) {
    return `${capture.dirtyDevices.value.length} 台设备有代理残留，请及时恢复网络`;
  }
  if (capture.running.value) {
    return capture.status.value?.transparentOn
      ? `Root 透明抓包运行中 · :${capture.status.value.port}`
      : `USB 代理抓包运行中 · :${capture.status.value?.port ?? capture.port.value}`;
  }
  return capture.selectedSerial.value ? `抓包就绪 · ${capture.selectedSerial.value}` : "抓包待机";
});

function syncChrome(): void {
  const isCapture = hostView.value === "capture";
  window.KitovaChrome?.setState({
    title: "Flutter 调试工作台",
    badge: chromeBadge.value,
    tabs: [
      { id: "workbench", label: "工作台" },
      { id: "capture", label: "抓包" },
    ],
    activeTab: hostView.value,
    footerItems: isCapture
      ? [
          { keys: ["F5"], label: "开始 / 停止抓包" },
          { keys: ["Ctrl", "K"], label: "搜索" },
          { keys: ["Ctrl", "E"], label: "导出 HAR" },
          { keys: ["Ctrl", "L"], label: "清空" },
        ]
      : [
          { keys: ["Ctrl", "1/2/3"], label: "切换工作流" },
          { keys: ["F5"], label: "启动 / 继续调试" },
          { keys: ["Shift", "F5"], label: "停止调试" },
          { keys: ["Ctrl", "R"], label: "热重载" },
          { keys: ["Ctrl", "Shift", "B"], label: "打开打包" },
        ],
    footerStatus: isCapture ? captureFooterStatus.value : footerStatus.value,
    footerTone: isCapture
      ? capture.hasDirty.value
        ? "err"
        : capture.running.value
          ? "ok"
          : "muted"
      : footerTone.value,
  });
}

watch(
  [
    hostView,
    kit.activeTab,
    kit.selectedProject,
    kit.packaging,
    kit.scanning,
    capture.running,
    capture.hasDirty,
    () => capture.flows.value.length,
    capture.selectedSerial,
    () => kit.importedRoots.value.length,
    () => kit.sessions.runningSessions.value.length,
    () => kit.tasks.runningTasks.value.length,
    kit.sessions.activeSession,
  ],
  syncChrome,
  { deep: true, immediate: true, flush: "post" },
);

function closeWindow(): void {
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => {});
}

function setDebugView(view: DebugView): void {
  debugView.value = view;
  if (view === "tests") void kit.tests.discover();
  if (view === "session") kit.sessions.startPolling();
}

function setRepositoryView(view: RepositoryView): void {
  repositoryView.value = view;
  if (view === "git") void kit.loadGit();
  else kit.tasks.startPolling();
}

function openWorkflow(tab: PackagerTab): void {
  kit.setTab(tab);
  if (tab === "debug") {
    setDebugView(selectedSession.value ? "session" : "config");
  }
  if (tab === "git") setRepositoryView("git");
}

async function focusProject(path: string): Promise<void> {
  const rootPath = owningRoot(path);
  if (!rootPath) return;
  const loaded = kit.projects.value.some(
    (project) => normalizePath(project.path) === normalizePath(path),
  );
  if (!loaded) await kit.scanProjects();
  kit.selectProject(path, rootPath);
}

async function selectRoot(path: string): Promise<void> {
  kit.selectRoot(path);
  openWorkflow("debug");
  setDebugView("config");
}

function selectProject(path: string): void {
  kit.switchProject(path);
  openWorkflow("debug");
  setDebugView("config");
}

async function selectSession(session: SessionSnapshot): Promise<void> {
  await focusProject(session.projectPath);
  kit.sessions.selectSession(session.sessionId);
  openWorkflow("debug");
  setDebugView("session");
}

async function selectTask(task: TaskSnapshot): Promise<void> {
  await focusProject(task.projectPath);
  kit.tasks.selectTask(task.id);
  if (task.kind === "test") {
    openWorkflow("debug");
    setDebugView("tests");
  } else if (task.kind === "command") {
    openWorkflow("git");
    setRepositoryView("commands");
  } else {
    openWorkflow("package");
  }
}

async function refreshCurrent(): Promise<void> {
  if (kit.activeTab.value === "git") {
    await kit.loadGit();
    return;
  }
  const project = selectedProject.value;
  if (project) await kit.refreshProject(project.path);
  if (kit.activeTab.value === "debug") await kit.sessions.loadDevices(true);
  if (kit.activeTab.value === "package") await kit.tasks.refreshTasks();
}

function platformAvailable(): boolean {
  const project = selectedProject.value;
  if (!project) return false;
  const platform = kit.installerConfig.value.platform;
  if (platform === "android") return project.hasAndroid !== false;
  if (platform === "ios") return project.hasIos !== false;
  return project.hasWindows;
}

async function startPackaging(): Promise<void> {
  const project = selectedProject.value;
  if (!project || project.kind !== "app" || !platformAvailable()) return;
  const config = kit.installerConfig.value;
  if (
    config.platform === "ios" &&
    !/Macintosh|Mac OS X/i.test(navigator.userAgent)
  ) {
    return;
  }
  const buildNumberOverride = kit.buildNumberOverride.value.trim();
  if (buildNumberOverride && !/^\d+$/.test(buildNumberOverride)) {
    kit.showNotice("构建号（buildNumber）只能包含纯数字", "err", 5000);
    return;
  }
  kit.resetPackagingJob();
  const sdkPath = kit.store.sdkPathByProject[project.path] || null;
  const refreshed = await kit.refreshArtifacts(project.path);
  if (!refreshed || !refreshed.version.trim()) return;
  const effectiveVersion = resolveEffectiveVersion(refreshed.version, buildNumberOverride);
  const snapshot = await kit.tasks.startBuild({
    projectPath: project.path,
    sdkPath,
    target: packagingTarget(config),
    args: packagingArgs(config, effectiveVersion),
    outputDirectory: config.outputDirectory.trim(),
    artifactPrefix: packagingArtifactPrefix(config),
    buildNumber: buildNumberOverride || null,
  });
  if (
    snapshot &&
    config.platform === "windows" &&
    config.createWindowsInstaller
  ) {
    completedBuildSync.trackPackagingTask(
      snapshot,
      project.path,
      config,
      buildNumberOverride || null,
    );
  }
  kit.setTab("package");
}

async function refreshPackagingArtifacts(): Promise<void> {
  const project = selectedProject.value;
  if (project) await kit.refreshArtifacts(project.path);
}

function clearPackagingOutput(): void {
  if (packageJobVisible.value) {
    kit.clearPackagingLines();
  } else {
    kit.tasks.clearActiveLogs();
  }
}

async function runCommand(): Promise<void> {
  const project = selectedProject.value;
  const command = kit.selectedCommand.value;
  if (!project || !command) return;
  await kit.tasks.startCommand({
    projectPath: project.path,
    command: command.command,
  });
  openWorkflow("git");
  setRepositoryView("commands");
}

async function handlePrimaryAction(): Promise<void> {
  if (kit.activeTab.value === "debug") {
    const active = selectedSession.value;
    if (sessionActive.value && active) {
      await kit.sessions.removeSession(active);
      return;
    }
    await kit.sessions.startSession();
    setDebugView("session");
    return;
  }
  if (kit.activeTab.value === "package") {
    await startPackaging();
  }
}

async function handleSessionAction(action: string): Promise<void> {
  await kit.sessions.action(action);
}

function onKeydown(event: KeyboardEvent): void {
  const command = event.ctrlKey || event.metaKey;
  if (hostView.value === "capture") {
    if (event.key === "F5") {
      event.preventDefault();
      void capture.toggleCapture();
    } else if (command && event.key.toLocaleLowerCase() === "k") {
      event.preventDefault();
      captureWorkspaceRef.value?.focusSearch();
    } else if (command && event.key.toLocaleLowerCase() === "e") {
      event.preventDefault();
      captureWorkspaceRef.value?.triggerQuickExport();
    } else if (command && event.key.toLocaleLowerCase() === "l") {
      event.preventDefault();
      void capture.clearFlows();
    } else if (event.key === "Escape") {
      closeWindow();
    }
    return;
  }
  if (command && ["1", "2", "3"].includes(event.key)) {
    event.preventDefault();
    openWorkflow(event.key === "1" ? "debug" : event.key === "2" ? "package" : "git");
  } else if (event.key === "F5" && event.shiftKey) {
    event.preventDefault();
    const session = selectedSession.value;
    if (session) void kit.sessions.removeSession(session);
  } else if (event.key === "F5") {
    event.preventDefault();
    openWorkflow("debug");
    if (selectedSession.value?.state === "paused") {
      void handleSessionAction("continue");
    } else {
      void kit.sessions.startSession();
      setDebugView("session");
    }
  } else if (command && event.key.toLocaleLowerCase() === "r") {
    event.preventDefault();
    void handleSessionAction(event.shiftKey ? "hotRestart" : "hotReload");
  } else if (command && event.shiftKey && event.key.toLocaleLowerCase() === "b") {
    event.preventDefault();
    openWorkflow("package");
  } else if (command && event.key.toLocaleLowerCase() === "i") {
    event.preventDefault();
    openWorkflow("package");
  } else if (event.key === "Escape") {
    closeWindow();
  }
}

let chromeMounted = true;

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.KitovaChrome?.onTab((id) => {
    if (!chromeMounted) return;
    if (id === "workbench" || id === "capture") setHostView(id);
  });
  syncChrome();
  void kit.hydrate().then(() => {
    capture.applyPreferences({
      mode: kit.store.captureMode,
      port: kit.store.capturePort,
      exportRedact: kit.store.captureExportRedact,
    });
    void capture.refreshStatus();
    syncChrome();
  });
});

onBeforeUnmount(() => {
  chromeMounted = false;
  window.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <div class="flutter-packager">
    <WorkflowBar
      v-show="hostView === 'workbench'"
      :active-workflow="kit.activeTab.value"
      :project-name="selectedName"
      :project-path="selectedProject?.path || kit.activeRootPath.value"
      :kind-label="kindLabel"
      :branch="branchLabel"
      :status-label="statusLabel"
      :status-tone="statusTone"
      :primary-action="primaryAction"
      @select-workflow="openWorkflow"
      @primary="handlePrimaryAction"
      @refresh="refreshCurrent"
    />

    <div v-show="hostView === 'workbench'" class="workbench-shell">
      <WorkbenchSidebar
        v-model:search="kit.search.value"
        :roots="kit.importedRoots.value"
        :active-root-path="kit.activeRootPath.value"
        :active-project-path="kit.selectedPath.value"
        :project-options="kit.projectOptions.value"
        :projects="kit.projects.value"
        :sessions="kit.sessions.sessions.value"
        :active-session-id="kit.sessions.activeSessionId.value"
        :tasks="kit.tasks.tasks.value"
        :active-task-id="kit.tasks.activeTaskId.value"
        :scanning="kit.scanning.value"
        @choose-root="kit.chooseRoot"
        @scan="kit.scanProjects()"
        @remove-root="kit.removeRoot"
        @select-root="selectRoot"
        @select-project="selectProject"
        @select-session="selectSession"
        @select-task="selectTask"
      />

      <main class="workspace-stage">
        <div class="workspace-content">
          <template v-if="selectedProject && selectedProject.kind !== 'workspace'">
            <section
              v-if="mountedTabs.debug"
              v-show="kit.activeTab.value === 'debug'"
              class="workflow-workspace"
            >
              <nav class="workflow-tabs" role="tablist" aria-label="调试视图">
                <button
                  type="button"
                  role="tab"
                  :aria-selected="debugView === 'config'"
                  :class="{ active: debugView === 'config' }"
                  @click="setDebugView('config')"
                >
                  启动配置
                </button>
                <button
                  type="button"
                  role="tab"
                  :aria-selected="debugView === 'session'"
                  :class="{ active: debugView === 'session' }"
                  @click="setDebugView('session')"
                >
                  运行会话
                  <span v-if="kit.sessions.runningSessions.value.length">
                    {{ selectedRunningSessions.length }}
                  </span>
                </button>
                <button
                  type="button"
                  role="tab"
                  :aria-selected="debugView === 'tests'"
                  :class="{ active: debugView === 'tests' }"
                  @click="setDebugView('tests')"
                >
                  测试
                </button>
              </nav>

              <div class="workflow-body">
                <ProjectWorkspace
                  v-if="debugView === 'config'"
                  v-model:mode="kit.sessions.sessionMode.value"
                  v-model:program="kit.sessions.sessionProgram.value"
                  v-model:args="kit.sessions.sessionArgs.value"
                  v-model:program-args="kit.sessions.sessionProgramArgs.value"
                  v-model:request="kit.sessions.sessionRequest.value"
                  v-model:attach-uri="kit.sessions.sessionAttachUri.value"
                  v-model:environment="kit.sessions.sessionEnvironmentName.value"
                  v-model:auto-hot-reload="kit.sessions.autoHotReload.value"
                  :sdk-path="kit.store.sdkPathByProject[selectedProject.path] ?? ''"
                  :sdks="kit.sdks.available.value"
                  :adding-sdk="kit.sdks.adding.value"
                  @update:sdk-path="kit.store.sdkPathByProject[selectedProject.path] = $event"
                  @add-sdk="kit.sdks.add"
                  :project="selectedProject"
                  :devices="kit.sessions.devices.value"
                  :loading="kit.sessions.devicesLoading.value"
                  :selected-device-id="kit.sessions.selectedDeviceId.value"
                  :selected-device="kit.sessions.selectedDevice.value"
                  :launch-import="kit.launchImport.value"
                  :launch-import-loading="kit.launchImportLoading.value"
                  :launch-import-error="kit.launchImportError.value"
                  :selected-launch-config-id="kit.selectedLaunchConfigId.value"
                  :environment-profiles="kit.sessions.sessionEnvironmentProfiles.value"
                  :session-env="kit.store.sessionEnvByProject[selectedProject.path] ?? {}"
                  :no-debug="kit.store.sessionNoDebugByProject[selectedProject.path] ?? false"
                  :stop-on-entry="
                    kit.store.sessionStopOnEntryByProject[selectedProject.path] ?? false
                  "
                  :run-via-flutter="
                    kit.store.sessionRunViaFlutterByProject[selectedProject.path] ?? true
                  "
                  :custom-tool="kit.store.sessionCustomToolByProject[selectedProject.path] ?? ''"
                  :adb-status="kit.adb.status.value"
                  :adb-busy="kit.adb.busy.value"
                  :adb-busy-action="kit.adb.busyAction.value"
                  :adb-error="kit.adb.error.value"
                  :adb-message="kit.adb.message.value"
                  :adb-output="kit.adb.output.value"
                  :adb-qr-session="kit.adb.qrSession.value"
                  :adb-qr-state="kit.adb.qrState.value"
                  :adb-qr-service="kit.adb.qrService.value"
                  @refresh-devices="kit.sessions.loadDevices"
                  @refresh-adb="kit.adb.refresh"
                  @pair-adb="kit.adb.pair"
                  @connect-adb="kit.adb.connect"
                  @disconnect-adb="kit.adb.disconnect"
                  @restart-adb="kit.adb.restart"
                  @enable-adb-tcpip="kit.adb.enableTcpip"
                  @start-adb-qr="kit.adb.startQrPairing"
                  @cancel-adb-qr="kit.adb.cancelQrPairing"
                  @select-device="kit.sessions.selectDevice"
                  @import-launch="kit.importLaunchConfig"
                  @apply-launch="kit.applyLaunchConfig"
                  @reveal-launch="kit.revealLaunchConfig"
                  @copy-text="kit.copyText"
                />

                <SessionWorkspace
                  v-else-if="debugView === 'session'"
                  :project="selectedProject"
                  :active-session="selectedSession"
                  :lines="selectedSessionLines"
                  :devtools-loading="kit.sessions.activeDevtools.value.loading"
                  :devtools-error="kit.sessions.activeDevtools.value.error"
                  :devtools-url="kit.sessions.activeDevtools.value.url"
                  :network-requests="kit.network.requests.value"
                  :network-selected-id="kit.network.selectedId.value"
                  :network-detail="kit.network.detail.value"
                  :network-loading="kit.network.loading.value"
                  :network-detail-loading="kit.network.detailLoading.value"
                  :network-detail-truncated="kit.network.detailTruncated.value"
                  :network-error="kit.network.error.value"
                  :network-detail-error="kit.network.detailError.value"
                  :network-recording="kit.network.recording.value"
                  :debugger-paused="kit.debugger.paused.value"
                  :debugger-loading="kit.debugger.loading.value"
                  :debugger-error="kit.debugger.error.value"
                  :frames="kit.debugger.frames.value"
                  :selected-frame="kit.debugger.selectedFrame.value"
                  :scopes="kit.debugger.scopes.value"
                  :variables="kit.debugger.variables.value"
                  :evaluation="kit.debugger.evaluation.value"
                  :source="kit.debugger.source.value"
                  :breakpoints="kit.debugger.breakpoints.value"
                  @action="handleSessionAction"
                  @clear-logs="kit.sessions.clearActiveLogs"
                  @open-config="setDebugView('config')"
                  @select-frame="kit.debugger.selectFrame"
                  @load-variables="kit.debugger.loadVariables"
                  @evaluate="kit.debugger.evaluate"
                  @open-devtools="kit.sessions.openDevtools"
                  @open-devtools-external="kit.sessions.openDevtoolsExternal"
                  @start-network="kit.network.start"
                  @stop-network="kit.network.stop"
                  @refresh-network="kit.network.refresh"
                  @clear-network="kit.network.clear"
                  @select-network-request="kit.network.selectRequest"
                  @copy-text="kit.copyText"
                  @toggle-breakpoint="kit.debugger.toggleBreakpoint"
                />

                <TestWorkspace
                  v-else
                  :project="selectedProject"
                  :files="kit.tests.files.value"
                  :loading="kit.tests.loading.value"
                  :active-task="activeTestTask"
                  :lines="activeTestLines"
                  @refresh="kit.tests.discover"
                  @run-all="kit.tests.runAll"
                  @run-file="kit.tests.runFile"
                  @cancel="kit.tasks.cancelActive"
                  @clear-logs="kit.tasks.clearActiveLogs"
                />
              </div>
            </section>

            <PackagingWorkspace
              v-if="mountedTabs.package"
              v-show="kit.activeTab.value === 'package'"
              :project="selectedProject"
              :config="kit.installerConfig.value"
              :active-task="activePackageTask"
              :lines="packagingOutputLines"
              :artifacts="kit.artifacts.value"
              :packaging="kit.packaging.value"
              :package-task="kit.packageTask.value"
              :package-error="kit.packageError.value"
              :artifact-busy="kit.artifactBusy.value"
              :artifact-busy-path="kit.artifactBusyPath.value"
              :sdk-path="kit.store.sdkPathByProject[selectedProject.path] ?? ''"
              :project-version="selectedProject.version"
              :build-number-override="kit.buildNumberOverride.value"
              :sdks="kit.sdks.available.value"
              :adding-sdk="kit.sdks.adding.value"
              @update:sdk-path="kit.store.sdkPathByProject[selectedProject.path] = $event"
              @update:build-number-override="kit.buildNumberOverride.value = $event"
              @generate-build-number="kit.generateBuildNumber"
              @reset-build-number="kit.resetBuildNumberOverride"
              @add-sdk="kit.sdks.add"
              @update-config="kit.updateInstallerConfig"
              @package-windows="
                kit.packageInstaller({
                  config: kit.installerConfig.value,
                  buildNumber: kit.buildNumberOverride.value.trim() || null,
                })
              "
              @refresh-artifacts="refreshPackagingArtifacts"
              @archive-artifact="kit.archiveArtifacts([$event])"
              @archive-artifacts="kit.archiveArtifacts"
              @delete-artifact="kit.deleteArtifact"
              @cancel="kit.tasks.cancelActive"
              @cancel-package="kit.cancelPackaging"
              @remove="kit.tasks.removeTask"
              @reveal="kit.reveal"
              @copy-path="kit.copyText($event, '产物路径已复制')"
              @clear-logs="clearPackagingOutput"
            />

            <section
              v-if="mountedTabs.git"
              v-show="kit.activeTab.value === 'git'"
              class="workflow-workspace"
            >
              <nav class="workflow-tabs" role="tablist" aria-label="仓库工具">
                <button
                  type="button"
                  role="tab"
                  :aria-selected="repositoryView === 'git'"
                  :class="{ active: repositoryView === 'git' }"
                  @click="setRepositoryView('git')"
                >
                  Git
                </button>
                <button
                  type="button"
                  role="tab"
                  :aria-selected="repositoryView === 'commands'"
                  :class="{ active: repositoryView === 'commands' }"
                  @click="setRepositoryView('commands')"
                >
                  自定义命令
                </button>
              </nav>

              <div class="workflow-body">
                <GitTab
                  v-if="repositoryView === 'git'"
                  v-model:commit-message="kit.commitMessage.value"
                  :project="selectedProject"
                  :details="kit.gitDetails.value"
                  :loading="kit.gitLoading.value"
                  :busy="kit.gitBusy.value"
                  @refresh="kit.loadGit"
                  @fetch="kit.runGitAction('fetch')"
                  @pull="kit.runGitAction('pull')"
                  @push="kit.runGitAction('push')"
                  @commit="kit.commitChanges"
                  @checkout="kit.runGitAction('checkout', { branch: $event })"
                />

                <CommandsTab
                  v-else
                  :project="selectedProject"
                  :commands="kit.commands.value"
                  :selected-command="kit.selectedCommand.value"
                  :active-task="activeCommandTask"
                  :lines="activeCommandLines"
                  @select="kit.selectCommand"
                  @update-command="kit.updateCommand"
                  @add="kit.addCommand"
                  @delete="kit.deleteCommand"
                  @reset="kit.resetCommands"
                  @run="runCommand"
                  @cancel="kit.tasks.cancelActive"
                  @clear-logs="kit.tasks.clearActiveLogs"
                />
              </div>
            </section>
          </template>

          <section v-else-if="selectedProject?.kind === 'workspace'" class="workspace-empty">
            <span aria-hidden="true">WS</span>
            <strong>这是项目根目录</strong>
            <p>从左侧子工程中选择 Flutter 应用或库，再进入调试、打包或 Git。</p>
            <button type="button" :disabled="kit.scanning.value" @click="kit.scanProjects()">
              {{ kit.scanning.value ? "正在读取" : "重新扫描子工程" }}
            </button>
          </section>

          <section v-else class="workspace-empty">
            <span aria-hidden="true">FLT</span>
            <strong>
              {{
                kit.scanning.value
                  ? "正在读取项目"
                  : kit.hasImportedRoot.value
                    ? "选择一个 Flutter 工程"
                    : "导入项目开始工作"
              }}
            </strong>
            <p>
              {{
                kit.hasImportedRoot.value
                  ? "从左侧项目树选择应用或库；调试、打包和 Git 会围绕当前工程展开。"
                  : "2.0 聚焦调试、打包和 Git，同时保留测试等按需工具。"
              }}
            </p>
            <button
              type="button"
              class="primary-empty-action"
              :disabled="kit.scanning.value"
              @click="kit.hasImportedRoot.value ? kit.scanProjects() : kit.chooseRoot()"
            >
              {{ kit.hasImportedRoot.value ? "刷新工程" : "导入项目文件夹" }}
            </button>
          </section>
        </div>
      </main>
    </div>

    <CaptureWorkspace
      v-if="captureMounted"
      v-show="hostView === 'capture'"
      ref="captureWorkspaceRef"
      :mode="capture.mode.value"
      :port="capture.port.value"
      :export-redact="capture.exportRedact.value"
      :devices="capture.devices.value"
      :recent-tcp-devices="capture.recentTcpDevices.value"
      :connecting-address="capture.connectingAddress.value"
      :connect-error="capture.connectError.value"
      :selected-serial="capture.selectedSerial.value"
      :devices-loading="capture.devicesLoading.value"
      :probe="capture.probe.value"
      :probing="capture.probing.value"
      :status="capture.status.value"
      :busy="capture.busy.value"
      :error="capture.error.value"
      :flows="capture.flows.value"
      :selected-id="capture.selectedId.value"
      :detail="capture.detail.value"
      :detail-loading="capture.detailLoading.value"
      :detail-error="capture.detailError.value"
      :paused="capture.paused.value"
      :pending-new-count="capture.pendingNewCount.value"
      :poll-error="capture.pollError.value"
      :ca-info="capture.caInfo.value"
      :cert-busy="capture.certBusy.value"
      :cert-message="capture.certMessage.value"
      :dirty-devices="capture.dirtyDevices.value"
      :diag-path="capture.diagPath.value"
      :diag-content="capture.diagContent.value"
      :projects="kit.projects.value"
      :project-hooks="capture.projectHooks.value"
      :running="capture.running.value"
      @set-mode="capture.setMode"
      @set-port="capture.setPort"
      @set-export-redact="capture.setExportRedact"
      @refresh-devices="() => capture.loadDevices({ autoReconnect: true })"
      @connect-device="(address) => capture.connectDevice(address)"
      @remove-recent-tcp-device="capture.removeRecentTcpDevice"
      @select-device="capture.selectDevice"
      @probe-device="capture.probeSelectedDevice"
      @toggle-capture="capture.toggleCapture"
      @toggle-paused="capture.togglePaused"
      @remove-flow="capture.removeFlowLocal"
      @select-flow="capture.selectFlow"
      @clear-flows="capture.clearFlows"
      @export-flows="(format, ids) => capture.exportFlows(format, ids)"
      @load-cert="capture.loadCert"
      @push-cert="capture.pushCert"
      @cleanup-device="capture.cleanupDevice"
      @load-diag-log="capture.loadDiagLog"
      @check-project-hooks="capture.checkProjectHooks"
      @copy-text="kit.copyText"
    />

    <transition name="toast-fade">
      <div
        v-if="kit.notice.value"
        class="toast"
        :class="kit.noticeTone.value"
        role="status"
        aria-live="polite"
      >
        {{ kit.notice.value }}
      </div>
    </transition>
  </div>
</template>

<style>
html,
body {
  overflow: hidden;
  background: transparent;
}

html[data-skin="acrylic"] .flutter-packager {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(
      in srgb,
      var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%),
      transparent
    );
}

html[data-skin="acrylic"] .flutter-packager .workflow-bar,
html[data-skin="acrylic"] .flutter-packager .workbench-sidebar,
html[data-skin="acrylic"] .flutter-packager .config-panel,
html[data-skin="acrylic"] .flutter-packager .task-panel,
html[data-skin="acrylic"] .flutter-packager .workflow-workspace {
  backdrop-filter: blur(18px) saturate(140%);
  -webkit-backdrop-filter: blur(18px) saturate(140%);
}

html[data-skin="liquid-glass"] .flutter-packager {
  background:
    var(--kt-lg-mesh, none),
    color-mix(
      in srgb,
      var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%),
      transparent
    );
}

html[data-skin="liquid-glass"] .flutter-packager .workflow-bar,
html[data-skin="liquid-glass"] .flutter-packager .workbench-sidebar,
html[data-skin="liquid-glass"] .flutter-packager .config-panel,
html[data-skin="liquid-glass"] .flutter-packager .task-panel {
  backdrop-filter: blur(22px) saturate(160%);
  -webkit-backdrop-filter: blur(22px) saturate(160%);
  border-color: var(--kt-lg-card-border, var(--kt-border));
  box-shadow: var(--kt-lg-rim-shadow, none), var(--kt-shadow-card, none);
}

html[data-skin="custom"] .flutter-packager {
  background: color-mix(
    in srgb,
    var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%),
    transparent
  );
}
</style>

<style scoped>
.flutter-packager {
  position: relative;
  height: 100vh;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 9px;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-bg);
}

.workbench-shell {
  width: 100%;
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: clamp(252px, 18rem, 292px) minmax(0, 1fr);
  gap: 8px;
  overflow: hidden;
}

.workspace-stage {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  overflow: hidden;
}

.workspace-content {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  overflow: hidden;
}

.workflow-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 8px;
  overflow: hidden;
}

.workflow-tabs {
  min-height: 34px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 3px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.workflow-tabs button {
  min-height: 27px;
  padding: 0 11px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.workflow-tabs button:hover {
  color: var(--kt-text-dim);
  background: var(--kt-surface-hover);
}

.workflow-tabs button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
  font-weight: 650;
}

.workflow-tabs button span {
  margin-left: 5px;
  padding: 0 5px;
  color: var(--kt-running);
  background: var(--kt-surface);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.workflow-body {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  overflow: hidden;
}

.workspace-empty {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px;
  color: var(--kt-text-muted);
  text-align: center;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.workspace-empty > span {
  width: 52px;
  height: 44px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 10px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
}

.workspace-empty strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-lg);
}

.workspace-empty p {
  max-width: 460px;
  margin: 0;
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
}

.workspace-empty button {
  min-height: 29px;
  margin-top: 4px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.workspace-empty .primary-empty-action {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: var(--kt-accent);
  font-weight: 650;
}

.workspace-empty button:disabled {
  cursor: default;
  opacity: 0.45;
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 18px;
  z-index: 60;
  max-width: min(580px, calc(100% - 40px));
  transform: translateX(-50%);
  padding: 7px 12px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-surface) 94%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  box-shadow: 0 8px 30px rgba(0, 0, 0, 0.16);
  font-size: var(--kt-fs-xs);
  text-align: center;
  backdrop-filter: blur(10px);
}

.toast.ok {
  border-color: color-mix(in srgb, var(--kt-success) 52%, var(--kt-border));
}

.toast.err {
  border-color: color-mix(in srgb, var(--kt-danger) 58%, var(--kt-border));
}

.toast-fade-enter-active,
.toast-fade-leave-active {
  transition: opacity 0.14s ease;
}

.toast-fade-enter-from,
.toast-fade-leave-to {
  opacity: 0;
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1080px) {
  .workbench-shell {
    grid-template-columns: 244px minmax(0, 1fr);
  }
}

@media (max-height: 680px) {
  .flutter-packager {
    padding: 7px;
  }

  .flutter-packager,
  .workbench-shell,
  .workspace-stage {
    gap: 6px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .toast-fade-enter-active,
  .toast-fade-leave-active {
    transition: none;
  }
}
</style>
