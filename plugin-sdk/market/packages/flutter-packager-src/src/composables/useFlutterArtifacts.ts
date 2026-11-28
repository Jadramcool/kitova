import { shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import type { FlutterProject } from "../types";

interface Options {
  getProject: () => FlutterProject | null;
  refreshProject: (path: string) => Promise<FlutterProject | null>;
  notify: (message: string, tone?: "ok" | "err" | "muted", timeout?: number) => void;
  revealPath: (path: string) => Promise<void>;
}

function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

export function useFlutterArtifacts(options: Options) {
  const busy = shallowRef(false);
  const busyPath = shallowRef("");

  async function archiveArtifacts(paths: string[]): Promise<void> {
    const project = options.getProject();
    if (!project || !paths.length || busy.value) return;
    busy.value = true;
    busyPath.value = paths.length === 1 ? paths[0] : "";
    try {
      const result = await api.archiveArtifacts(project.path, paths);
      await options.refreshProject(project.path);
      options.notify(
        `已归档 ${result.moved.length} 个产物到 ${result.archivedDir ?? "归档目录"}`,
        "ok",
        6000,
      );
      if (result.archivedDir) await options.revealPath(result.archivedDir);
    } catch (error) {
      options.notify(`归档产物失败：${errorMessage(error)}`, "err", 8000);
    } finally {
      busy.value = false;
      busyPath.value = "";
    }
  }

  async function deleteArtifact(path: string): Promise<void> {
    const project = options.getProject();
    if (!project || !path.trim() || busy.value) return;
    busy.value = true;
    busyPath.value = path;
    try {
      await api.deleteArtifact(project.path, path);
      await options.refreshProject(project.path);
      options.notify(`已删除 ${fileName(path)}`, "ok", 5000);
    } catch (error) {
      options.notify(`删除产物失败：${errorMessage(error)}`, "err", 8000);
    } finally {
      busy.value = false;
      busyPath.value = "";
    }
  }

  return {
    busy,
    busyPath,
    archiveArtifacts,
    deleteArtifact,
  };
}
