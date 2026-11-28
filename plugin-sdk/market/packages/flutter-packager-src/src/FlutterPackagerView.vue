<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import CommandsTab from "./components/CommandsTab.vue";
import GitTab from "./components/GitTab.vue";
import BuildTaskCenter from "./components/workbench/BuildTaskCenter.vue";
import PackagingWorkspace from "./components/workbench/PackagingWorkspace.vue";
import ProjectWorkspace from "./components/workbench/ProjectWorkspace.vue";
import SessionWorkspace from "./components/workbench/SessionWorkspace.vue";
import TestWorkspace from "./components/workbench/TestWorkspace.vue";
import WorkbenchSidebar from "./components/workbench/WorkbenchSidebar.vue";
import WorkspaceToolbar from "./components/workbench/WorkspaceToolbar.vue";
import { useFlutterPackager } from "./composables/useFlutterPackager";
import { useCompletedBuildSync } from "./composables/useCompletedBuildSync";
import { packagingArgs, packagingArtifactPrefix, packagingTarget } from "./lib/model";
import {
  resolvePrimaryAction,
  type WorkspaceAction,
} from "./lib/workbenchActions";
import type {
  PackagerTab,
  SessionSnapshot,
  TaskSnapshot,
} from "./types";

const win = getCurrentWindow();
const kit = useFlutterPackager();
const completedBuildSync = useCompletedBuildSync({
  getTasks: () => kit.tasks.tasks.value,
  refreshProject: kit.refreshProject,
  packageInstaller: kit.packageInstaller,
});

const viewLabels: Record<PackagerTab, string> = {
  project: "项目配置",
  build: "构建任务",
  run: "运行与调试",
  tests: "测试",
  installer: "打包",
  git: "Git",
  commands: "自定义命令",
};

function normalizePath(path: string): string {
  return path.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLocaleLowerCase();
}

function projectLeaf(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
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
const contextLabel = computed(() => viewLabels[kit.activeTab.value]);
const kindLabel = computed(() => {
  if (selectedProject.value?.kind === "workspace") return "工作区";
  if (selectedProject.value?.kind === "library") return "库";
  if (selectedProject.value?.kind === "app") return "应用";
  return "未选择";
});
const branchLabel = computed(() =>
  selectedProject.value?.git.isRepo ? selectedProject.value.git.branch || "detached" : "",
);
const sdkLabel = computed(() => {
  const explicitPath = selectedProject.value
    ? kit.store.sdkPathByProject[selectedProject.value.path]
    : "";
  if (explicitPath) {
    const sdk = kit.sdks.available.value.find((item) => normalizePath(item.path) === normalizePath(explicitPath));
    return sdk && sdk.version !== "unknown" ? sdk.version : projectLeaf(explicitPath);
  }
  return "自动解析";
});
const deviceLabel = computed(
  () =>
    kit.sessions.selectedDevice.value?.name ??
    kit.sessions.activeSession.value?.deviceId ??
    "未选择",
);
const packagingOutputLines = computed(() =>
  kit.packageLines.value.length || kit.packageTask.value || kit.packageError.value
    ? kit.packageLines.value
    : kit.tasks.activeLines.value,
);
const showingPackagingOutput = computed(
  () =>
    Boolean(kit.packageLines.value.length || kit.packageTask.value || kit.packageError.value),
);

const sessionActive = computed(() =>
  kit.sessions.activeSession.value
    ? ["preparing", "starting", "running", "paused", "stopping"].includes(
        kit.sessions.activeSession.value.state,
      )
    : false,
);

const testRunning = computed(() => Boolean(kit.tasks.activeTask.value?.running));
const primaryAction = computed<WorkspaceAction | null>(() => {
  const project = selectedProject.value;
  if (!project) return null;
  const platform = kit.installerConfig.value.platform;
  return resolvePrimaryAction({
    tab: kit.activeTab.value,
    isWorkspace: project.kind === "workspace",
    isApp: project.kind === "app",
    sessionActive: sessionActive.value,
    sessionStopping: kit.sessions.activeSession.value?.state === "stopping",
    taskRunning: Boolean(kit.tasks.activeTask.value?.running),
    packaging: kit.packaging.value,
    defaultBuildName: kit.defaultBuildCommand.value?.name ?? null,
    testRunning: testRunning.value,
    testLoading: kit.tests.loading.value,
    testFileCount: kit.tests.files.value.length,
    gitRepo: project.git.isRepo,
    gitBusy: kit.gitBusy.value,
    selectedCommandName: kit.selectedCommand.value?.name ?? null,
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

const statusLabel = computed(() => {
  if (kit.scanning.value) return "读取项目中";
  if (kit.sessions.activeSession.value?.error) return "会话失败";
  if (kit.sessions.runningSessions.value.length) {
    return `${kit.sessions.runningSessions.value.length} 个会话运行中`;
  }
  if (kit.tasks.runningTasks.value.length) {
    return `${kit.tasks.runningTasks.value.length} 个任务运行中`;
  }
  if (selectedProject.value?.git.dirty) {
    return `${selectedProject.value.git.dirty} 个未提交变更`;
  }
  if (selectedProject.value) return "工作台就绪";
  if (kit.hasImportedRoot.value) return "等待读取项目";
  return "未选择项目";
});

const statusTone = computed<"idle" | "running" | "success" | "warning" | "error">(() => {
  if (kit.sessions.activeSession.value?.error) return "error";
  if (kit.sessions.runningSessions.value.length || kit.tasks.runningTasks.value.length) {
    return "running";
  }
  if (selectedProject.value?.git.dirty) return "warning";
  if (selectedProject.value) return "success";
  return "idle";
});

const footerStatus = computed(() => {
  if (kit.scanning.value) return "正在扫描 Flutter 工程";
  if (kit.sessions.runningSessions.value.length) {
    return `${kit.sessions.runningSessions.value.length} 个 Flutter 会话运行中`;
  }
  if (kit.tasks.runningTasks.value.length) {
    return `${kit.tasks.runningTasks.value.length} 个后台任务运行中`;
  }
  if (kit.packaging.value) return "正在生成 Windows NSIS 安装包";
  if (selectedProject.value?.git.dirty) {
    return `${selectedName.value} · ${selectedProject.value.git.dirty} 个未提交变更`;
  }
  if (selectedProject.value) return `${selectedName.value} · ${selectedProject.value.version}`;
  if (kit.hasImportedRoot.value) return `${kit.importedRoots.value.length} 个导入项目 · 待读取`;
  return "未选择工程";
});

const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (kit.sessions.activeSession.value?.error) return "err";
  if (selectedProject.value) return "ok";
  return "muted";
});

function syncChrome(): void {
  window.KitovaChrome?.setState({
    title: "Flutter 调试工作台",
    badge: "DAP 工作台",
    footerItems: [
      { keys: ["F5"], label: "启动 / 继续" },
      { keys: ["Shift", "F5"], label: "停止会话" },
      { keys: ["Ctrl", "R"], label: "热重载" },
      { keys: ["Ctrl", "Shift", "B"], label: "构建项目" },
      { keys: ["Ctrl", "I"], label: "打包" },
    ],
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

watch(
  [
    kit.selectedProject,
    kit.packaging,
    kit.scanning,
    () => kit.importedRoots.value.length,
    kit.activeRootPath,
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
  kit.setTab("project");
}

function selectProject(path: string): void {
  kit.switchProject(path);
  kit.setTab("project");
}

async function selectSession(session: SessionSnapshot): Promise<void> {
  await focusProject(session.projectPath);
  kit.sessions.selectSession(session.sessionId);
  kit.setTab("run");
}

async function selectTask(task: TaskSnapshot): Promise<void> {
  await focusProject(task.projectPath);
  kit.tasks.selectTask(task.id);
  kit.setTab(task.kind === "test" ? "tests" : "build");
}

function openView(view: PackagerTab): void {
  kit.setTab(view);
}

function openProjectConfig(): void {
  kit.setTab("project");
}

async function refreshCurrent(): Promise<void> {
  await kit.scanProjects();
  if (kit.activeTab.value === "git") await kit.loadGit();
}

function defaultBuildTarget(commandId?: string): string | null {
  return (
    {
      "android-apk": "apk",
      "android-aab": "appbundle",
      "web-release": "web",
      "windows-release": "windows",
      "windows-debug": "windows",
    }[commandId ?? ""] ?? null
  );
}

async function startDefaultBuild(): Promise<void> {
  const project = selectedProject.value;
  const command = kit.defaultBuildCommand.value;
  if (!project || project.kind === "workspace" || !command) return;
  kit.resetPackagingJob();
  const sdkPath = kit.store.sdkPathByProject[project.path] || null;
  const refreshed = await kit.refreshProject(project.path);
  if (!refreshed) return;
  const target = defaultBuildTarget(command.id);
  if (target) {
    const debug = command.id === "windows-debug";
    await kit.tasks.startBuild({
      projectPath: project.path,
      sdkPath,
      target,
      args: [debug ? "--debug" : "--release"],
    });
  } else {
    await kit.tasks.startCommand({
      projectPath: project.path,
      sdkPath,
      command: command.command,
    });
  }
  kit.setTab("build");
}

async function handleBuildStart(payload: {
  target: string;
  args: string[];
  outputDirectory: string;
}): Promise<void> {
  const project = selectedProject.value;
  if (!project) return;
  kit.resetPackagingJob();
  const sdkPath = kit.store.sdkPathByProject[project.path] || null;
  const refreshed = await kit.refreshProject(project.path);
  if (!refreshed) return;
  await kit.tasks.startBuild({
    projectPath: project.path,
    sdkPath,
    target: payload.target,
    args: payload.args,
    outputDirectory: payload.outputDirectory,
  });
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
  kit.resetPackagingJob();
  const sdkPath = kit.store.sdkPathByProject[project.path] || null;
  const refreshed = await kit.refreshProject(project.path);
  if (!refreshed || !refreshed.version.trim()) return;
  const snapshot = await kit.tasks.startBuild({
    projectPath: project.path,
    sdkPath,
    target: packagingTarget(config),
    args: packagingArgs(config, refreshed.version),
    outputDirectory: config.outputDirectory.trim(),
    artifactPrefix: packagingArtifactPrefix(config),
  });
  if (
    snapshot &&
    config.platform === "windows" &&
    config.createWindowsInstaller
  ) {
    completedBuildSync.trackPackagingTask(snapshot, project.path, config);
  }
}

async function refreshPackagingArtifacts(): Promise<void> {
  const project = selectedProject.value;
  if (project) await kit.refreshProject(project.path);
}

function clearPackagingOutput(): void {
  if (showingPackagingOutput.value) {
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
  kit.setTab("build");
}

async function handlePrimaryAction(): Promise<void> {
  if (kit.activeTab.value === "project" || kit.activeTab.value === "run") {
    const active = kit.sessions.activeSession.value;
    if (kit.activeTab.value === "run" && sessionActive.value && active) {
      await kit.sessions.removeSession(active);
      return;
    }
    await kit.sessions.startSession();
    kit.setTab("run");
    return;
  }

  if (kit.activeTab.value === "build") {
    await startDefaultBuild();
  } else if (kit.activeTab.value === "tests") {
    await kit.tests.runAll();
  } else if (kit.activeTab.value === "installer") {
    await startPackaging();
  } else if (kit.activeTab.value === "git") {
    await kit.runGitAction("push");
  } else if (kit.activeTab.value === "commands") {
    await runCommand();
  }
}

async function handleSessionAction(action: string): Promise<void> {
  await kit.sessions.action(action);
}

function onKeydown(event: KeyboardEvent): void {
  const command = event.ctrlKey || event.metaKey;
  if (event.key === "F5" && event.shiftKey) {
    event.preventDefault();
    const session = kit.sessions.activeSession.value;
    if (session) void kit.sessions.removeSession(session);
  } else if (event.key === "F5") {
    event.preventDefault();
    if (kit.sessions.activeSession.value?.state === "paused") {
      void handleSessionAction("continue");
    } else {
      void kit.sessions.startSession();
      kit.setTab("run");
    }
  } else if (command && event.key.toLocaleLowerCase() === "r") {
    event.preventDefault();
    void handleSessionAction(event.shiftKey ? "hotRestart" : "hotReload");
  } else if (command && event.shiftKey && event.key.toLocaleLowerCase() === "b") {
    event.preventDefault();
    void startDefaultBuild();
  } else if (command && event.key.toLocaleLowerCase() === "i") {
    event.preventDefault();
    kit.setTab("installer");
  } else if (event.key === "Escape") {
    closeWindow();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  syncChrome();
  void kit.hydrate().then(syncChrome);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <div class="flutter-packager">
    <div class="workbench-shell">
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
        :active-view="kit.activeTab.value"
        :scanning="kit.scanning.value"
        @choose-root="kit.chooseRoot"
        @scan="kit.scanProjects()"
        @remove-root="kit.removeRoot"
        @select-root="selectRoot"
        @select-project="selectProject"
        @select-session="selectSession"
        @select-task="selectTask"
        @open-view="openView"
      />

      <main class="workspace-stage">
        <WorkspaceToolbar
          :project-name="selectedName"
          :context-label="contextLabel"
          :project-path="selectedProject?.path || kit.activeRootPath.value"
          :kind-label="kindLabel"
          :branch="branchLabel"
          :sdk-label="sdkLabel"
          :device-label="deviceLabel"
          :status-label="statusLabel"
          :status-tone="statusTone"
          :primary-action="primaryAction"
          @primary="handlePrimaryAction"
          @refresh="refreshCurrent"
        />

        <div class="workspace-content">
          <template v-if="selectedProject && selectedProject.kind !== 'workspace'">
            <ProjectWorkspace
              v-if="kit.activeTab.value === 'project'"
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
              @refresh-devices="kit.sessions.loadDevices"
              @select-device="kit.sessions.selectDevice"
              @import-launch="kit.importLaunchConfig"
              @apply-launch="kit.applyLaunchConfig"
              @reveal-launch="kit.revealLaunchConfig"
              @copy-text="kit.copyText"
            />

            <BuildTaskCenter
              v-else-if="kit.activeTab.value === 'build'"
              :project="selectedProject"
              :active-task="kit.tasks.activeTask.value"
              :lines="kit.tasks.activeLines.value"
              :sdk-path="kit.store.sdkPathByProject[selectedProject.path] ?? ''"
              :project-version="selectedProject.version"
              @start="handleBuildStart"
              @cancel="kit.tasks.cancelActive"
              @remove="kit.tasks.removeTask"
              @reveal="kit.tasks.openArtifact"
              @clear-logs="kit.tasks.clearActiveLogs"
            />

            <SessionWorkspace
              v-else-if="kit.activeTab.value === 'run'"
              :project="selectedProject"
              :active-session="kit.sessions.activeSession.value"
              :lines="kit.sessions.activeLines.value"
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
              @open-config="openProjectConfig"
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
              v-else-if="kit.activeTab.value === 'tests'"
              :project="selectedProject"
              :files="kit.tests.files.value"
              :loading="kit.tests.loading.value"
              :active-task="kit.tasks.activeTask.value"
              :lines="kit.tasks.activeLines.value"
              @refresh="kit.tests.discover"
              @run-all="kit.tests.runAll"
              @run-file="kit.tests.runFile"
              @cancel="kit.tasks.cancelActive"
              @clear-logs="kit.tasks.clearActiveLogs"
            />

            <PackagingWorkspace
              v-else-if="kit.activeTab.value === 'installer'"
              :project="selectedProject"
              :config="kit.installerConfig.value"
              :active-task="kit.tasks.activeTask.value"
              :lines="packagingOutputLines"
              :artifacts="kit.artifacts.value"
              :packaging="kit.packaging.value"
              :package-task="kit.packageTask.value"
              :package-error="kit.packageError.value"
              :artifact-busy="kit.artifactBusy.value"
              :artifact-busy-path="kit.artifactBusyPath.value"
              :sdk-path="kit.store.sdkPathByProject[selectedProject.path] ?? ''"
              :project-version="selectedProject.version"
              :sdks="kit.sdks.available.value"
              :adding-sdk="kit.sdks.adding.value"
              @update:sdk-path="kit.store.sdkPathByProject[selectedProject.path] = $event"
              @add-sdk="kit.sdks.add"
              @update-config="kit.updateInstallerConfig"
              @package-windows="kit.packageInstaller({ config: kit.installerConfig.value })"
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

            <GitTab
              v-else-if="kit.activeTab.value === 'git'"
              v-model:commit-message="kit.commitMessage.value"
              :project="selectedProject"
              :details="kit.gitDetails.value"
              :loading="kit.gitLoading.value"
              :busy="kit.gitBusy.value"
              @refresh="kit.loadGit"
              @fetch="kit.runGitAction('fetch')"
              @pull="kit.runGitAction('pull')"
              @commit="kit.commitChanges"
              @checkout="kit.runGitAction('checkout', { branch: $event })"
            />

            <CommandsTab
              v-else-if="kit.activeTab.value === 'commands'"
              :project="selectedProject"
              :commands="kit.commands.value"
              :selected-command="kit.selectedCommand.value"
              @select="kit.selectCommand"
              @update-command="kit.updateCommand"
              @add="kit.addCommand"
              @delete="kit.deleteCommand"
              @reset="kit.resetCommands"
            />
          </template>

          <section v-else-if="selectedProject?.kind === 'workspace'" class="workspace-empty">
            <span aria-hidden="true">WS</span>
            <strong>这是项目根目录</strong>
            <p>从左侧子工程中选择 Flutter 应用或库，再进入运行、调试和构建。</p>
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
                  ? "从左侧项目树选择应用或库；每个项目会保留自己的设备、SDK、会话和断点。"
                  : "支持单个 Flutter 应用，也支持包含多个应用和共享库的 monorepo。"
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
}
</style>

<style scoped>
.flutter-packager {
  position: relative;
  height: 100vh;
  min-height: 0;
  padding: 9px;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-bg);
}

.workbench-shell {
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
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
