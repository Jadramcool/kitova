import { shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import type {
  FlutterProject,
  GitStatusResponse,
} from "../types";

interface Options {
  getProject: () => FlutterProject | null;
  refreshProjects: () => Promise<void>;
  notify: (message: string, tone?: "ok" | "err" | "muted", timeout?: number) => void;
}

export function useFlutterGit(options: Options) {
  const loading = shallowRef(false);
  const busy = shallowRef(false);
  const details = shallowRef<GitStatusResponse | null>(null);
  const commitMessage = shallowRef("");

  async function load(): Promise<void> {
    const project = options.getProject();
    if (!project) return;
    loading.value = true;
    try {
      details.value = await api.gitStatus(project.path);
    } catch (error) {
      options.notify(`读取 Git 状态失败：${errorMessage(error)}`, "err", 5000);
    } finally {
      loading.value = false;
    }
  }

  async function runAction(
    action: string,
    actionOptions: { message?: string; branch?: string; stageAll?: boolean } = {},
  ): Promise<void> {
    const project = options.getProject();
    if (!project || busy.value) return;
    busy.value = true;
    try {
      const result = await api.gitAction({
        projectPath: project.path,
        action,
        ...actionOptions,
      });
      details.value = result.status;
      if (result.ok) {
        options.notify(`Git ${action} 完成`, "ok");
        if (action === "commit") commitMessage.value = "";
        await options.refreshProjects();
      } else {
        options.notify(`Git ${action} 失败：${result.output}`, "err", 7000);
      }
    } catch (error) {
      options.notify(`Git 操作失败：${errorMessage(error)}`, "err", 6000);
    } finally {
      busy.value = false;
    }
  }

  function commit(): void {
    const message = commitMessage.value.trim();
    if (!message) {
      options.notify("请填写提交信息", "err");
      return;
    }
    void runAction("commit", { message, stageAll: true });
  }

  function clearDetails(): void {
    details.value = null;
  }

  return {
    loading,
    busy,
    details,
    commitMessage,
    load,
    runAction,
    commit,
    clearDetails,
  };
}
