import { computed, onBeforeUnmount, reactive, ref, watch } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import type {
  FlutterProject,
  ImportedRootInfo,
  InstallerConfig,
  PackagerStore,
  PackagerTab,
} from "../types";
import {
  defaultInstallerConfig,
  defaultStore,
  generateTimestampBuildNumber,
  normalizeInstallerConfig,
  normalizeRootPath,
  normalizeStore,
  resolveEffectiveVersion,
  rootDisplayName,
  rootPathKey,
} from "../lib/model";
import { pickChildForRoot, selectableOptions } from "../lib/navigation";
import { buildProjectTree } from "../lib/tree";
import { useFlutterSessions } from "./useFlutterSessions";
import { useFlutterAdb } from "./useFlutterAdb";
import { useFlutterSdks } from "./useFlutterSdks";
import { useFlutterTasks } from "./useFlutterTasks";
import { useFlutterDebugger } from "./useFlutterDebugger";
import { useFlutterNetwork } from "./useFlutterNetwork";
import { useFlutterTests } from "./useFlutterTests";
import { useFlutterCommands } from "./useFlutterCommands";
import { useFlutterGit } from "./useFlutterGit";
import { useFlutterLaunchConfigs } from "./useFlutterLaunchConfigs";
import { useFlutterPackaging } from "./useFlutterPackaging";
import { useFlutterArtifacts } from "./useFlutterArtifacts";

type NoticeTone = "ok" | "err" | "muted";

export function useFlutterPackager() {
  const store = reactive<PackagerStore>(defaultStore());
  const rootProjects = reactive<Record<string, FlutterProject[]>>({});
  const rootErrors = reactive<Record<string, string>>({});
  const projects = computed(() => {
    const seen = new Set<string>();
    const flattened: FlutterProject[] = [];
    for (const root of store.roots) {
      for (const project of rootProjects[rootPathKey(root)] ?? []) {
        const key = rootPathKey(project.path);
        if (seen.has(key)) continue;
        seen.add(key);
        flattened.push(project);
      }
    }
    return flattened;
  });
  const selectedPath = ref("");
  const search = ref("");
  const activeTab = ref<PackagerTab>("debug");
  /** Non-persistent per-project buildNumber overrides; never written to disk or pubspec.yaml. */
  const buildNumberOverrideByProject = reactive<Record<string, string>>({});
  const scanning = ref(false);
  const notice = ref("");
  const noticeTone = ref<NoticeTone>("muted");
  let noticeTimer: number | undefined;
  let persistTimer: number | undefined;
  let hydrating = true;

  const selectedProject = computed(
    () =>
      projects.value.find(
        (project) => rootPathKey(project.path) === rootPathKey(selectedPath.value),
      ) ?? null,
  );
  const sdks = useFlutterSdks(store, () => selectedProject.value, showNotice);
  const commandsState = useFlutterCommands({
    store,
    getProject: () => selectedProject.value,
    notify: showNotice,
  });
  const git = useFlutterGit({
    getProject: () => selectedProject.value,
    refreshProjects: () => refreshProjects(),
    notify: showNotice,
  });
  const launchConfigs = useFlutterLaunchConfigs({
    store,
    getProject: () => selectedProject.value,
    getProjects: () => projects.value,
    getActiveRootPath: () => store.selectedRoot,
    selectProject: (path, rootPath) => selectProject(path, rootPath),
    revealPath: (path) => reveal(path),
    notify: showNotice,
  });
  const packagingState = useFlutterPackaging({
    store,
    getSelectedProject: () => selectedProject.value,
    getProjects: () => projects.value,
    refreshProject: (path) => refreshProject(path),
    refreshArtifacts: (path) => refreshArtifacts(path),
    notify: showNotice,
    openPackagingTab: () => setTab("package"),
  });
  const artifactsState = useFlutterArtifacts({
    getProject: () => selectedProject.value,
    refreshProject: (path) => refreshArtifacts(path),
    notify: showNotice,
    revealPath: (path) => reveal(path),
  });
  const sessions = useFlutterSessions(store, {
    getProject: () => selectedProject.value,
    notify: showNotice,
  });
  const adb = useFlutterAdb({
    getProject: () => selectedProject.value,
    notify: showNotice,
    onDevicesChanged: async (preferredDeviceId) => {
      await sessions.loadDevices(true, true);
      const preferred = preferredDeviceId
        ? sessions.devices.value.find((device) => device.id === preferredDeviceId)
        : null;
      const networkAndroid = sessions.devices.value.find(
        (device) =>
          device.isSupported &&
          device.platform.startsWith("android") &&
          device.id.includes(":"),
      );
      const target = preferred ?? networkAndroid;
      if (target) sessions.selectDevice(target.id);
    },
  });
  watch(
    () => {
      const path = selectedProject.value?.path;
      return [path, path && store.sdkPathByProject[path]] as const;
    },
    ([project, sdk], [previousProject, previousSdk]) => {
      if (project && project === previousProject && sdk !== previousSdk) void sessions.loadDevices(true);
    },
  );
  const network = useFlutterNetwork({
    getSession: () => sessions.activeSession.value,
    notify: showNotice,
  });
  const debuggerState = useFlutterDebugger({
    store,
    getProject: () => selectedProject.value,
    getSession: () => sessions.activeSession.value,
    request: sessions.request,
  });
  const tasks = useFlutterTasks({
    notify: showNotice,
    getSdkPath: (path) => store.sdkPathByProject[path] || null,
  });
  const tests = useFlutterTests({
    getProject: () => selectedProject.value,
    startTest: tasks.startTest,
    notify: showNotice,
  });
  const hasImportedRoot = computed(() => store.roots.length > 0);
  const activeRootPath = computed(() => store.selectedRoot);
  const activeRoot = computed(() => rootNodeForPath(store.selectedRoot));
  const projectOptions = computed(() =>
    activeRoot.value ? selectableOptions(activeRoot.value) : [],
  );
  const importedRoots = computed<ImportedRootInfo[]>(() =>
    store.roots.map((path) => {
      const key = rootPathKey(path);
      const list = rootProjects[key] ?? [];
      const root = rootNodeForPath(path, list);
      const options = root ? selectableOptions(root) : [];
      const error = rootErrors[key] ?? "";
      const name = root?.project.name ?? rootDisplayName(path);
      return {
        path,
        name,
        kind: root?.project.kind ?? null,
        childCount:
          root?.project.kind === "workspace" ? options.length : Math.max(0, options.length - 1),
        status: error ? "error" : list.length ? "ready" : "idle",
        error,
        searchText: [
          name,
          path,
          ...list.flatMap((project) => [project.name, project.path, project.description]),
        ].join(" "),
      };
    }),
  );

  const installerConfig = computed(() => {
    if (!selectedProject.value) return defaultInstallerConfig(null);
    return normalizeInstallerConfig(
      store.installerConfigByProject[selectedProject.value.path],
      selectedProject.value,
    );
  });
  const dirtyProjects = computed(
    () => projects.value.filter((project) => project.kind !== "workspace" && project.git.dirty > 0).length,
  );
  const installers = computed(() => selectedProject.value?.installers ?? []);
  const artifacts = computed(() => selectedProject.value?.artifacts ?? []);
  const buildNumberOverride = computed({
    get() {
      const project = selectedProject.value;
      return project ? (buildNumberOverrideByProject[project.path] ?? "") : "";
    },
    set(value: string) {
      const project = selectedProject.value;
      if (!project) return;
      const cleaned = value.trim();
      if (cleaned) buildNumberOverrideByProject[project.path] = cleaned;
      else delete buildNumberOverrideByProject[project.path];
    },
  });
  const effectiveProjectVersion = computed(() => {
    const project = selectedProject.value;
    if (!project) return "";
    return resolveEffectiveVersion(project.version, buildNumberOverride.value);
  });

  function generateBuildNumber(): string {
    const value = generateTimestampBuildNumber();
    buildNumberOverride.value = value;
    return value;
  }

  function resetBuildNumberOverride(): void {
    buildNumberOverride.value = "";
  }
  function showNotice(message: string, tone: NoticeTone = "muted", timeout = 3600) {
    notice.value = message;
    noticeTone.value = tone;
    if (noticeTimer) window.clearTimeout(noticeTimer);
    noticeTimer = window.setTimeout(() => {
      notice.value = "";
    }, timeout);
  }

  function ensureProjectState(project: FlutterProject) {
    commandsState.ensureProjectCommands(project);
    if (!store.installerConfigByProject[project.path]) {
      store.installerConfigByProject[project.path] = defaultInstallerConfig(project);
    }
  }

  function projectsForRoot(path: string): FlutterProject[] {
    return rootProjects[rootPathKey(path)] ?? [];
  }

  function rootNodeForPath(path: string, list = projectsForRoot(path)) {
    if (!path.trim()) return null;
    const tree = buildProjectTree(list);
    return (
      tree.find((node) => rootPathKey(node.project.path) === rootPathKey(path)) ?? tree[0] ?? null
    );
  }

  function rememberSelectedProject(project: FlutterProject, rootPath = store.selectedRoot) {
    if (rootPath) store.selectedChildByRoot[rootPath] = project.path;
  }

  function selectProject(path: string, rootPath = store.selectedRoot) {
    if (!packagingState.packaging.value) packagingState.resetPackagingJob();
    if (rootPath) store.selectedRoot = rootPath;
    selectedPath.value = path;
    const project = projects.value.find(
      (item) => rootPathKey(item.path) === rootPathKey(path),
    );
    if (project) {
      ensureProjectState(project);
      rememberSelectedProject(project, rootPath);
    }
    git.clearDetails();
    launchConfigs.clearError();
    if (activeTab.value === "git") void git.load();
  }

  function selectRoot(path: string) {
    const selectedRoot = store.roots.find((root) => rootPathKey(root) === rootPathKey(path));
    if (!selectedRoot) return;
    store.selectedRoot = selectedRoot;
    selectedPath.value = "";
    const root = rootNodeForPath(selectedRoot);
    if (!root) {
      void scanRoots([selectedRoot], selectedRoot);
      return;
    }
    selectProject(
      pickChildForRoot(root, store.selectedChildByRoot[root.project.path]),
      selectedRoot,
    );
  }

  function switchProject(path: string) {
    selectProject(path, store.selectedRoot);
  }

  async function scanRoots(
    paths: string[] = [...store.roots],
    selectAfter = "",
    notify = true,
  ) {
    if (scanning.value) return;
    const targets = [...new Set(paths.map(normalizeRootPath).filter(Boolean))];
    if (!targets.length) {
      showNotice("请先导入项目文件夹", "muted");
      return;
    }

    scanning.value = true;
    let totalProjects = 0;
    let failedRoots = 0;
    try {
      for (const path of targets) {
        const key = rootPathKey(path);
        try {
          const result = await api.scanProjects(path);
          rootProjects[key] = result.projects;
          delete rootErrors[key];
          totalProjects += result.projects.length;
        } catch (error) {
          rootProjects[key] = rootProjects[key] ?? [];
          rootErrors[key] = errorMessage(error);
          failedRoots++;
        }
      }

      if (selectAfter) {
        const root = rootNodeForPath(selectAfter);
        if (root) {
          selectProject(
            pickChildForRoot(root, store.selectedChildByRoot[root.project.path]),
            selectAfter,
          );
        }
      } else {
        if (!rootNodeForPath(store.selectedRoot)) {
          store.selectedRoot = store.roots[0] ?? "";
        }
        const root = rootNodeForPath(store.selectedRoot);
        if (root) {
          const selectedExists = projects.value.some(
            (project) => rootPathKey(project.path) === rootPathKey(selectedPath.value),
          );
          selectProject(
            selectedExists
              ? selectedPath.value
              : pickChildForRoot(root, store.selectedChildByRoot[root.project.path]),
            store.selectedRoot,
          );
        }
      }

      if (notify) {
        const summary =
          failedRoots > 0
            ? `已刷新 ${targets.length - failedRoots}/${targets.length} 个项目，${failedRoots} 个失败`
            : `已刷新 ${targets.length} 个项目，共 ${totalProjects} 个 Flutter 工程`;
        showNotice(summary, failedRoots ? "err" : "ok", failedRoots ? 6000 : 3600);
      }
    } finally {
      scanning.value = false;
    }
  }

  async function scanProjects() {
    await scanRoots([...store.roots]);
  }

  async function chooseRoot() {
    try {
      const picked = await api.pickFolder();
      if (!picked.path) return;
      const path = normalizeRootPath(picked.path);
      const existing = store.roots.find((root) => rootPathKey(root) === rootPathKey(path));
      if (!existing) store.roots.push(path);
      const selected = existing ?? path;
      store.selectedRoot = selected;
      selectedPath.value = "";
      await scanRoots([selected], selected);
    } catch (error) {
      showNotice("选择目录失败：" + errorMessage(error), "err", 5000);
    }
  }

  function removeRoot(path: string) {
    const key = rootPathKey(path);
    const removed = store.roots.find((root) => rootPathKey(root) === key);
    if (!removed) return;
    store.roots = store.roots.filter((root) => rootPathKey(root) !== key);
    delete rootProjects[key];
    delete rootErrors[key];

    if (rootPathKey(store.selectedRoot) === key) {
      store.selectedRoot = store.roots[0] ?? "";
      selectedPath.value = "";
      if (store.selectedRoot) selectRoot(store.selectedRoot);
    }
    showNotice(`已从列表移除 ${rootDisplayName(removed)}，不会删除磁盘文件`, "ok");
  }

  async function refreshProjects() {
    await scanProjects();
  }

  async function refreshProject(path: string): Promise<FlutterProject | null> {
    try {
      const result = await api.scanProjects(normalizeRootPath(path));
      const refreshed =
        result.projects.find(
          (project) => rootPathKey(project.path) === rootPathKey(path),
        ) ?? null;
      if (!refreshed) {
        showNotice("无法从 pubspec.yaml 读取当前工程信息", "err", 6000);
        return null;
      }
      for (const [rootKey, list] of Object.entries(rootProjects)) {
        const index = list.findIndex(
          (project) => rootPathKey(project.path) === rootPathKey(path),
        );
        if (index < 0) continue;
        const next = [...list];
        next[index] = refreshed;
        rootProjects[rootKey] = next;
        break;
      }
      ensureProjectState(refreshed);
      return refreshed;
    } catch (error) {
      showNotice(`刷新 pubspec.yaml 失败：${errorMessage(error)}`, "err", 8000);
      return null;
    }
  }

  async function refreshArtifacts(path: string): Promise<FlutterProject | null> {
    try {
      const target = normalizeRootPath(path);
      const data = await api.refreshArtifacts(target);
      for (const [rootKey, list] of Object.entries(rootProjects)) {
        const index = list.findIndex(
          (project) => rootPathKey(project.path) === rootPathKey(target),
        );
        if (index < 0) continue;
        const updated: FlutterProject = {
          ...list[index],
          name: data.name,
          version: data.version,
          description: data.description,
          releaseDir: data.releaseDir,
          exePath: data.exePath,
          installerScript: data.installerScript,
          installerKind: data.installerKind,
          installers: data.installers,
          artifacts: data.artifacts,
        };
        const next = [...list];
        next[index] = updated;
        rootProjects[rootKey] = next;
        ensureProjectState(updated);
        return updated;
      }
      return refreshProject(target);
    } catch (error) {
      showNotice(`刷新产物失败：${errorMessage(error)}`, "err", 8000);
      return null;
    }
  }

  function setTab(tab: PackagerTab) {
    activeTab.value = tab;
    store.activeTab = tab;
    if (tab === "debug") {
      void sessions.loadDevices(true);
      sessions.startPolling();
      tasks.startPolling();
    }
    if (tab === "package") {
      tasks.startPolling();
    }
    if (tab === "git" && !git.details.value) void git.load();
  }

  function updateInstallerConfig(patch: Partial<InstallerConfig>) {
    if (!selectedProject.value) return;
    const legacyPatch = patch as Partial<InstallerConfig> & { version?: unknown };
    const safePatch = { ...legacyPatch };
    delete safePatch.version;
    const base = normalizeInstallerConfig(
      store.installerConfigByProject[selectedProject.value.path],
      selectedProject.value,
    );
    store.installerConfigByProject[selectedProject.value.path] = normalizeInstallerConfig(
      { ...base, ...safePatch },
      selectedProject.value,
    );
  }

  async function reveal(path: string) {
    try {
      await api.revealPath(path);
    } catch (error) {
      showNotice("无法定位文件：" + errorMessage(error), "err");
    }
  }

  async function copyText(text: string, label = "已复制") {
    try {
      await api.copyText(text);
      showNotice(label, "ok");
    } catch (error) {
      showNotice("复制失败：" + errorMessage(error), "err");
    }
  }

  async function hydrate() {
    hydrating = true;
    try {
      const stored = await api.loadStore<PackagerStore>();
      Object.assign(store, normalizeStore(stored));
    } catch (error) {
      Object.assign(store, defaultStore());
      showNotice(`读取工作台配置失败：${errorMessage(error)}`, "err", 8000);
    } finally {
      hydrating = false;
    }
    for (const key of Object.keys(rootProjects)) delete rootProjects[key];
    for (const key of Object.keys(rootErrors)) delete rootErrors[key];
    selectedPath.value = "";
    activeTab.value = store.activeTab ?? "debug";
    if (!store.roots.some((root) => rootPathKey(root) === rootPathKey(store.selectedRoot))) {
      store.selectedRoot = store.roots[0] ?? "";
    }
    if (store.selectedRoot) {
      await scanRoots([store.selectedRoot], store.selectedRoot, false);
    }
    // Kick off non-critical startup queries in the background so the restored
    // tab and project become interactive immediately. Only probe Flutter devices
    // up front when the user lands on the debug tab.
    void Promise.all([
      sessions.refreshSessions(),
      tasks.refreshTasks(),
      sdks.discover(),
      activeTab.value === "debug" ? sessions.loadDevices(true) : Promise.resolve(),
    ]).finally(() => {
      sessions.startPolling();
      tasks.startPolling();
    });
  }

  watch(
    store,
    () => {
      if (hydrating) return;
      if (persistTimer) window.clearTimeout(persistTimer);
      persistTimer = window.setTimeout(() => {
        void api
          .saveStore(store)
          .catch((error) =>
            showNotice(`保存工作台配置失败：${errorMessage(error)}`, "err", 8000),
          );
      }, 500);
    },
    { deep: true },
  );

  onBeforeUnmount(() => {
    if (noticeTimer) window.clearTimeout(noticeTimer);
    if (persistTimer) window.clearTimeout(persistTimer);
    void api.saveStore(store).catch(() => undefined);
  });

  return {
    store,
    sessions,
    adb,
    sdks,
    debugger: debuggerState,
    network,
    tasks,
    tests,
    projects,
    selectedPath,
    selectedProject,
    hasImportedRoot,
    importedRoots,
    activeRoot,
    activeRootPath,
    projectOptions,
    search,
    activeTab,
    scanning,
    packaging: packagingState.packaging,
    packageTask: packagingState.packageTask,
    packageLines: packagingState.packageLines,
    packageError: packagingState.packageError,
    artifactBusy: artifactsState.busy,
    artifactBusyPath: artifactsState.busyPath,
    gitLoading: git.loading,
    gitBusy: git.busy,
    gitDetails: git.details,
    launchImport: launchConfigs.importData,
    launchImportLoading: launchConfigs.loading,
    launchImportError: launchConfigs.error,
    selectedLaunchConfigId: launchConfigs.selectedId,
    selectedLaunchConfig: launchConfigs.selectedConfig,
    commitMessage: git.commitMessage,
    notice,
    noticeTone,
    showNotice,
    commands: commandsState.commands,
    selectedCommand: commandsState.selectedCommand,
    defaultBuildCommand: commandsState.defaultCommand,
    installerConfig,
    buildNumberOverride,
    effectiveProjectVersion,
    generateBuildNumber,
    resetBuildNumberOverride,
    installers,
    artifacts,
    dirtyProjects,
    hydrate,
    scanProjects,
    chooseRoot,
    refreshProjects,
    refreshProject,
    refreshArtifacts,
    selectProject,
    selectRoot,
    switchProject,
    removeRoot,
    setTab,
    ensureProjectState,
    selectCommand: commandsState.selectCommand,
    setDefaultCommand: commandsState.setDefaultCommand,
    updateCommand: commandsState.updateCommand,
    updateInstallerConfig,
    importLaunchConfig: launchConfigs.importFromProject,
    applyLaunchConfig: launchConfigs.apply,
    revealLaunchConfig: launchConfigs.reveal,
    addCommand: commandsState.addCommand,
    deleteCommand: commandsState.deleteCommand,
    resetCommands: commandsState.resetCommands,
    loadGit: git.load,
    runGitAction: git.runAction,
    commitChanges: git.commit,
    packageInstaller: packagingState.packageInstaller,
    cancelPackaging: packagingState.cancelPackaging,
    resetPackagingJob: packagingState.resetPackagingJob,
    clearPackagingLines: packagingState.clearPackagingLines,
    archiveArtifacts: artifactsState.archiveArtifacts,
    deleteArtifact: artifactsState.deleteArtifact,
    reveal,
    copyText,
  };
}
