import { onBeforeUnmount, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import { normalizeInstallerConfig, rootPathKey } from "../lib/model";
import type {
  FlutterProject,
  InstallerConfig,
  PackageJobPoll,
  PackageResponse,
  PackagerStore,
  RunLine,
} from "../types";

const PACKAGE_TIMEOUT_MS = 30 * 60 * 1000;
const PACKAGE_POLL_INTERVAL_MS = 500;

interface Options {
  store: PackagerStore;
  getSelectedProject: () => FlutterProject | null;
  getProjects: () => FlutterProject[];
  refreshProject: (path: string) => Promise<FlutterProject | null>;
  refreshArtifacts?: (path: string) => Promise<FlutterProject | null>;
  notify: (message: string, tone?: "ok" | "err" | "muted", timeout?: number) => void;
  openPackagingTab: () => void;
}

interface WaitForPackageOptions {
  poll: () => Promise<PackageJobPoll>;
  onUpdate?: (job: PackageJobPoll) => void;
  cancel?: () => Promise<unknown>;
  timeoutMs?: number;
  intervalMs?: number;
  now?: () => number;
  sleep?: (ms: number) => Promise<void>;
  signal?: AbortSignal;
}

function defaultSleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

export async function waitForPackageResult({
  poll,
  onUpdate,
  cancel,
  timeoutMs = PACKAGE_TIMEOUT_MS,
  intervalMs = PACKAGE_POLL_INTERVAL_MS,
  now = Date.now,
  sleep = defaultSleep,
  signal,
}: WaitForPackageOptions): Promise<PackageResponse> {
  const startedAt = now();
  while (!signal?.aborted) {
    const job = await poll();
    onUpdate?.(job);
    if (job.error) throw new Error(job.error);
    if (job.result) return job.result;
    if (!job.running) throw new Error("安装包任务已结束，但没有返回安装包结果");
    if (job.elapsedMs >= timeoutMs || now() - startedAt >= timeoutMs) {
      try {
        await cancel?.();
      } catch {
        // Keep the timeout as the actionable failure; cancellation is best effort.
      }
      throw new Error("等待安装包生成超时，请检查 NSIS 输出或 sidecar 日志");
    }
    await sleep(intervalMs);
  }
  throw new Error("已停止等待安装包任务");
}

export function useFlutterPackaging(options: Options) {
  const packaging = shallowRef(false);
  const packageTask = shallowRef<PackageJobPoll | null>(null);
  const packageLines = shallowRef<RunLine[]>([]);
  const packageError = shallowRef("");
  let activeController: AbortController | null = null;
  let activePackageId = "";
  let packageCursor = 0;

  function updatePackageState(
    job: PackageJobPoll,
    state: PackageJobPoll["state"],
    error: string,
  ): PackageJobPoll {
    return {
      packageId: job.packageId,
      state,
      running: state === "running",
      result: job.result,
      error,
      elapsedMs: job.elapsedMs,
      command: job.command,
      exitCode: job.exitCode,
      lines: job.lines,
      nextCursor: job.nextCursor,
      droppedBefore: job.droppedBefore,
    };
  }

  function appendPackageLines(job: PackageJobPoll): void {
    const lines = [...packageLines.value];
    if (job.droppedBefore > packageCursor) {
      lines.push({ stream: "stderr", text: "… 较早安装包日志已被裁剪 …" });
    }
    lines.push(...job.lines);
    packageLines.value = lines.slice(-5000);
    packageCursor = job.nextCursor;
    packageTask.value = job;
  }

  function resetPackagingJob(): void {
    if (packaging.value) return;
    packageTask.value = null;
    packageLines.value = [];
    packageError.value = "";
    packageCursor = 0;
  }

  function clearPackagingLines(): void {
    packageLines.value = [];
  }

  async function cancelPackaging(): Promise<void> {
    const packageId = activePackageId;
    activeController?.abort();
    if (!packageId) return;
    try {
      await api.packageCancel(packageId);
      const job = packageTask.value;
      if (job?.packageId === packageId) {
        packageTask.value = updatePackageState(
          job,
          "cancelled",
          "安装包任务已停止",
        );
      }
      options.notify("已请求停止安装包任务", "muted");
    } catch (error) {
      options.notify(`停止安装包任务失败：${errorMessage(error)}`, "err", 7000);
    }
  }

  async function packageInstaller(
    packageOptions: {
      projectPath?: string;
      config?: InstallerConfig;
      buildNumber?: string | null;
    } = {},
  ) {
    if (packaging.value) return;
    packaging.value = true;
    packageTask.value = null;
    packageLines.value = [];
    packageError.value = "";
    packageCursor = 0;
    activeController?.abort();
    activeController = new AbortController();
    const controller = activeController;
    try {
      const targetPath =
        packageOptions.projectPath ?? options.getSelectedProject()?.path ?? "";
      const knownProject =
        options
          .getProjects()
          .find((project) => rootPathKey(project.path) === rootPathKey(targetPath)) ??
        null;
      if (knownProject?.kind === "workspace") {
        options.notify("请选择 Flutter 子工程后再生成 Windows 安装包", "err");
        return;
      }

      const lightRefresh = options.refreshArtifacts ?? options.refreshProject;
      const project = await lightRefresh(targetPath);
      if (!project || project.kind === "workspace") {
        options.notify("请选择 Flutter 子工程后再生成 Windows 安装包", "err");
        return;
      }
      if (!project.releaseDir) {
        options.notify("请先构建 Windows Release 产物", "err");
        options.openPackagingTab();
        return;
      }
      if (!project.version.trim()) {
        options.notify("pubspec.yaml 未声明 version，无法生成安装包", "err");
        options.openPackagingTab();
        return;
      }

      const config = normalizeInstallerConfig(
        packageOptions.config ??
          options.store.installerConfigByProject[project.path],
        project,
      );
      if (controller.signal.aborted) return;
      const { packageId } = await api.packageStart({
        projectPath: project.path,
        envName: config.envName,
        appName: config.appName,
        publisher: config.publisher,
        outputDirectory: config.installerOutputDirectory,
        buildNumber: packageOptions.buildNumber?.trim() || null,
        nsisCompression: config.windowsNsisCompression ?? "normal",
      });
      activePackageId = packageId;
      if (controller.signal.aborted) {
        await api.packageCancel(packageId).catch(() => undefined);
        return;
      }
      const result = await waitForPackageResult({
        poll: () => api.packagePoll(packageId, packageCursor),
        onUpdate: appendPackageLines,
        cancel: () => api.packageCancel(packageId),
        signal: controller.signal,
      });
      await lightRefresh(project.path);
      const currentProject = options
        .getProjects()
        .find((item) => rootPathKey(item.path) === rootPathKey(project.path));
      if (currentProject) {
        currentProject.releaseDir = result.releaseDir;
        currentProject.exePath = result.exePath;
        currentProject.installers = result.installers;
        currentProject.artifacts = [
          ...result.installers,
          ...currentProject.artifacts.filter(
            (artifact) =>
              !result.installers.some((installer) => installer.path === artifact.path),
          ),
        ].sort((left, right) => right.modifiedMs - left.modifiedMs);
      }
      options.notify(
        result.newest
          ? `安装包已生成：${result.newest.name}`
          : "安装包编译完成",
        "ok",
        6000,
      );
    } catch (error) {
      if (!controller.signal.aborted) {
        const message = errorMessage(error);
        packageError.value = message;
        const packageJob = packageTask.value;
        if (packageJob) {
          packageTask.value = updatePackageState(packageJob, "failed", message);
        }
        options.notify(`打包安装包失败：${message}`, "err", 8000);
      }
    } finally {
      if (activeController === controller) {
        activeController = null;
        activePackageId = "";
      }
      packaging.value = false;
    }
  }

  onBeforeUnmount(() => {
    activeController?.abort();
    if (activePackageId) void api.packageCancel(activePackageId).catch(() => undefined);
  });

  return {
    packaging,
    packageTask,
    packageLines,
    packageError,
    packageInstaller,
    cancelPackaging,
    resetPackagingJob,
    clearPackagingLines,
  };
}
