import { shallowRef, watch } from "vue";
import type { FlutterProject, InstallerConfig, TaskSnapshot } from "../types";

interface Options {
  getTasks: () => TaskSnapshot[];
  refreshProject: (path: string) => Promise<FlutterProject | null>;
  packageInstaller: (options: {
    projectPath: string;
    config: InstallerConfig;
    buildNumber?: string | null;
  }) => Promise<void>;
}

export function useCompletedBuildSync(options: Options) {
  const pendingWindowsInstaller = shallowRef<{
    taskId: string;
    projectPath: string;
    config: InstallerConfig;
    buildNumber?: string | null;
  } | null>(null);
  const handledTaskIds = new Set<string>();
  let runningSynchronize: Promise<void> | null = null;
  let synchronizeAgain = false;

  function trackPackagingTask(
    task: TaskSnapshot,
    projectPath: string,
    config: InstallerConfig | null,
    buildNumber?: string | null,
  ): void {
    if (config) {
      pendingWindowsInstaller.value = { taskId: task.id, projectPath, config, buildNumber };
    }
  }

  async function completePendingWindowsInstaller(): Promise<void> {
    const pending = pendingWindowsInstaller.value;
    if (!pending) return;
    const task = options.getTasks().find((item) => item.id === pending.taskId);
    if (!task || task.running) return;
    pendingWindowsInstaller.value = null;
    if (task.state === "succeeded") {
      await options.packageInstaller({
        projectPath: pending.projectPath,
        config: pending.config,
        ...(pending.buildNumber ? { buildNumber: pending.buildNumber } : {}),
      });
    }
  }

  async function synchronizeOnce(): Promise<void> {
    const completed = options
      .getTasks()
      .filter(
        (task) =>
          task.kind === "build" && !task.running && !handledTaskIds.has(task.id),
      );
    for (const task of completed) {
      handledTaskIds.add(task.id);
      if (task.state !== "succeeded") continue;
      if (pendingWindowsInstaller.value?.taskId === task.id) continue;
      await options.refreshProject(task.projectPath);
    }
    await completePendingWindowsInstaller();
  }

  async function synchronize(): Promise<void> {
    if (runningSynchronize) {
      synchronizeAgain = true;
      return runningSynchronize;
    }
    runningSynchronize = (async () => {
      do {
        synchronizeAgain = false;
        await synchronizeOnce();
      } while (synchronizeAgain);
    })().finally(() => {
      runningSynchronize = null;
      if (synchronizeAgain) void synchronize();
    });
    return runningSynchronize;
  }

  watch(
    () =>
      options
        .getTasks()
        .map((task) => `${task.id}:${task.state}:${task.running}`)
        .join("|"),
    () => void synchronize(),
  );

  return {
    trackPackagingTask,
    synchronize,
  };
}
