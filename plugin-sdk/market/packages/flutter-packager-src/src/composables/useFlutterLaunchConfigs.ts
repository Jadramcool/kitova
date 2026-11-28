import { computed, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import { rootPathKey } from "../lib/model";
import type {
  FlutterProject,
  LaunchConfigImport,
  LaunchConfiguration,
  PackagerStore,
} from "../types";

interface Options {
  store: PackagerStore;
  getProject: () => FlutterProject | null;
  getProjects: () => FlutterProject[];
  getActiveRootPath: () => string;
  selectProject: (path: string, rootPath?: string) => void;
  revealPath: (path: string) => Promise<void>;
  notify: (message: string, tone?: "ok" | "err" | "muted", timeout?: number) => void;
}

export function useFlutterLaunchConfigs(options: Options) {
  const loading = shallowRef(false);
  const error = shallowRef("");
  const importData = computed<LaunchConfigImport | null>(() => {
    const project = options.getProject();
    return project ? (options.store.launchImportsByProject[project.path] ?? null) : null;
  });
  const selectedId = computed(() => {
    const project = options.getProject();
    return project
      ? (options.store.selectedLaunchConfigByProject[project.path] ?? "")
      : "";
  });
  const selectedConfig = computed<LaunchConfiguration | null>(() => {
    const imported = importData.value;
    if (!imported) return null;
    return (
      imported.configurations.find((item) => item.id === selectedId.value) ??
      imported.configurations[0] ??
      null
    );
  });

  async function importFromProject(): Promise<void> {
    const project = options.getProject();
    if (!project || loading.value) return;
    loading.value = true;
    error.value = "";
    try {
      const imported = await api.importLaunchConfig(
        project.path,
        options.getActiveRootPath(),
      );
      options.store.launchImportsByProject[project.path] = imported;
      const current = options.store.selectedLaunchConfigByProject[project.path];
      if (current && !imported.configurations.some((item) => item.id === current)) {
        delete options.store.selectedLaunchConfigByProject[project.path];
      }
      options.notify(
        imported.configurations.length
          ? `已导入 ${imported.configurations.length} 个 launch 配置`
          : "launch.json 中没有配置",
        imported.configurations.length ? "ok" : "muted",
      );
    } catch (caught) {
      error.value = errorMessage(caught);
      options.notify(`导入 launch.json 失败：${error.value}`, "err", 7000);
    } finally {
      loading.value = false;
    }
  }

  function apply(id: string): void {
    const imported = importData.value;
    const config = imported?.configurations.find((item) => item.id === id);
    let project = options.getProject();
    if (!project || !config) return;
    if (!config.applicable) {
      options.notify("该配置不是可执行的 Dart/Flutter launch/attach 配置", "err");
      return;
    }

    const cwdProject = options
      .getProjects()
      .find((item) => rootPathKey(item.path) === rootPathKey(config.cwd));
    if (cwdProject && rootPathKey(cwdProject.path) !== rootPathKey(project.path)) {
      const ownerRoot = options.store.roots.find((root) => {
        const normalizedRoot = `${rootPathKey(root)}\\`;
        return (
          rootPathKey(cwdProject.path) === rootPathKey(root) ||
          rootPathKey(cwdProject.path).startsWith(normalizedRoot)
        );
      });
      if (ownerRoot) {
        if (imported) options.store.launchImportsByProject[cwdProject.path] = imported;
        options.selectProject(cwdProject.path, ownerRoot);
        project = cwdProject;
      }
    }

    options.store.selectedLaunchConfigByProject[project.path] = config.id;
    options.store.sessionModeByProject[project.path] = config.mode;
    options.store.sessionProgramByProject[project.path] = config.program;
    options.store.sessionArgsByProject[project.path] = config.toolArgs.join("\n");
    options.store.sessionProgramArgsByProject[project.path] = [...config.args];
    options.store.sessionEnvByProject[project.path] = { ...config.env };
    delete options.store.sessionEnvironmentNameByProject[project.path];
    options.store.sessionAttachUriByProject[project.path] = config.vmServiceUri ?? "";
    options.store.sessionRequestByProject[project.path] =
      config.request === "attach" ? "attach" : "launch";
    options.store.sessionNoDebugByProject[project.path] = config.noDebug;
    options.store.sessionStopOnEntryByProject[project.path] = config.stopOnEntry;
    options.store.sessionRunViaFlutterByProject[project.path] = config.runViaFlutter;
    options.store.sessionCustomToolByProject[project.path] = config.customTool ?? "";
    if (config.sdkPath) options.store.sdkPathByProject[project.path] = config.sdkPath;
    if (config.deviceId) {
      options.store.selectedDeviceByProject[project.path] = config.deviceId;
    }
    options.notify(`已应用启动配置：${config.name}`, "ok");
  }

  async function reveal(): Promise<void> {
    const imported = importData.value;
    if (imported) await options.revealPath(imported.path);
  }

  function clearError(): void {
    error.value = "";
  }

  return {
    importData,
    selectedId,
    selectedConfig,
    loading,
    error,
    importFromProject,
    apply,
    reveal,
    clearError,
  };
}
