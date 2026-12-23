import { computed, onBeforeUnmount, reactive, shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import { stripPackageVersionOverrides } from "../lib/model";
import type { RunLine, TaskSnapshot } from "../types";

type NoticeTone = "ok" | "err" | "muted";

interface Options {
  getSdkPath: (projectPath: string) => string | null;
  notify: (message: string, tone?: NoticeTone, timeout?: number) => void;
}

export function useFlutterTasks(options: Options) {
  const tasks = shallowRef<TaskSnapshot[]>([]);
  const activeTaskId = shallowRef("");
  const logsByTask = reactive<Record<string, RunLine[]>>({});
  const cursors = new Map<string, number>();
  let pollTimer: number | undefined;
  let polling = false;

  const activeTask = computed(
    () => tasks.value.find((task) => task.id === activeTaskId.value) ?? null,
  );
  const activeLines = computed(() =>
    activeTaskId.value ? (logsByTask[activeTaskId.value] ?? []) : [],
  );
  const runningTasks = computed(() => tasks.value.filter((task) => task.running));

  function mergeTask(snapshot: TaskSnapshot) {
    const next = tasks.value.filter((task) => task.id !== snapshot.id);
    next.push(snapshot);
    next.sort((left, right) => right.startedMs - left.startedMs);
    tasks.value = next;
  }

  function appendLines(taskId: string, lines: RunLine[], droppedBefore: number, cursor: number) {
    const current = logsByTask[taskId] ?? [];
    const previous = cursors.get(taskId) ?? 0;
    if (droppedBefore > previous) {
      current.push({ stream: "stderr", text: "… 较早日志已由宿主裁剪 …" });
    }
    current.push(...lines);
    if (current.length > 5000) current.splice(0, current.length - 5000);
    logsByTask[taskId] = current;
    cursors.set(taskId, cursor);
  }

  async function refreshTasks() {
    try {
      const response = await api.taskList();
      tasks.value = response.tasks;
      if (!activeTaskId.value && response.tasks[0]) {
        activeTaskId.value = response.tasks[0].id;
      }
    } catch {
      // Individual task polling reports errors when the user is viewing a task.
    }
  }

  async function startBuild(params: {
    projectPath: string;
    sdkPath: string | null;
    target: string;
    args: string[];
    outputDirectory?: string;
    artifactPrefix?: string;
    buildNumber?: string | null;
  }) {
    try {
      const snapshot = await api.taskStart({
        projectPath: params.projectPath,
        sdkPath: params.sdkPath,
        kind: "build",
        target: params.target,
        args: stripPackageVersionOverrides(params.args),
        outputDirectory: params.outputDirectory || null,
        artifactPrefix: params.artifactPrefix || null,
        buildNumber: params.buildNumber?.trim() || null,
      });
      mergeTask(snapshot);
      activeTaskId.value = snapshot.id;
      logsByTask[snapshot.id] = [];
      cursors.set(snapshot.id, 0);
      startPolling();
      options.notify(`已启动 ${snapshot.command ?? "构建任务"}`, "ok");
      return snapshot;
    } catch (error) {
      options.notify(`构建启动失败：${errorMessage(error)}`, "err", 8000);
      return null;
    }
  }

  async function startCommand(params: {
    projectPath: string;
    command: string;
    sdkPath?: string | null;
    kind?: "command" | "test";
  }) {
    try {
      const snapshot = await api.taskStart({
        projectPath: params.projectPath,
        sdkPath: params.sdkPath === undefined ? options.getSdkPath(params.projectPath) : params.sdkPath,
        kind: params.kind ?? "command",
        command: params.command,
      });
      mergeTask(snapshot);
      activeTaskId.value = snapshot.id;
      logsByTask[snapshot.id] = [];
      cursors.set(snapshot.id, 0);
      startPolling();
      return snapshot;
    } catch (error) {
      options.notify(`任务启动失败：${errorMessage(error)}`, "err", 8000);
      return null;
    }
  }

  async function startTest(params: {
    projectPath: string;
    args: string[];
  }) {
    try {
      const snapshot = await api.taskStart({
        projectPath: params.projectPath,
        sdkPath: options.getSdkPath(params.projectPath),
        kind: "test",
        args: params.args,
      });
      mergeTask(snapshot);
      activeTaskId.value = snapshot.id;
      logsByTask[snapshot.id] = [];
      cursors.set(snapshot.id, 0);
      startPolling();
      return snapshot;
    } catch (error) {
      options.notify(`测试启动失败：${errorMessage(error)}`, "err", 8000);
      return null;
    }
  }

  async function pollTasks() {
    if (polling || !tasks.value.length) return;
    const pollable = tasks.value.filter(
      (task) => task.running || (cursors.get(task.id) ?? 0) === 0,
    );
    if (!pollable.length) {
      if (pollTimer) window.clearInterval(pollTimer);
      pollTimer = undefined;
      return;
    }
    polling = true;
    try {
      const results = await Promise.allSettled(
        pollable.map((task) =>
          api.taskPoll(task.id, cursors.get(task.id) ?? 0, 2000),
        ),
      );
      for (const result of results) {
        if (result.status !== "fulfilled") continue;
        const page = result.value;
        mergeTask(page.snapshot);
        appendLines(page.snapshot.id, page.lines, page.droppedBefore, page.nextCursor);
      }
    } finally {
      polling = false;
    }
  }

  function startPolling() {
    if (pollTimer) return;
    pollTimer = window.setInterval(() => void pollTasks(), 650);
  }

  async function cancelActive() {
    if (!activeTask.value?.running) return;
    try {
      await api.taskCancel(activeTask.value.id);
      options.notify("已请求停止任务", "muted");
    } catch (error) {
      options.notify(`停止任务失败：${errorMessage(error)}`, "err", 7000);
    }
  }

  async function removeTask(task: TaskSnapshot) {
    if (task.running) {
      options.notify("运行中的任务不能移除", "err");
      return;
    }
    try {
      await api.taskRemove(task.id);
      tasks.value = tasks.value.filter((item) => item.id !== task.id);
      delete logsByTask[task.id];
      cursors.delete(task.id);
      if (activeTaskId.value === task.id) {
        activeTaskId.value = tasks.value[0]?.id ?? "";
      }
    } catch (error) {
      options.notify(`移除任务失败：${errorMessage(error)}`, "err", 7000);
    }
  }

  async function openArtifact(path?: string | null) {
    if (!path) return;
    try {
      await api.revealPath(path);
    } catch (error) {
      options.notify(`无法打开产物：${errorMessage(error)}`, "err", 7000);
    }
  }

  function selectTask(id: string) {
    activeTaskId.value = id;
    startPolling();
  }

  function clearActiveLogs() {
    if (activeTaskId.value) {
      logsByTask[activeTaskId.value] = [];
    }
  }

  onBeforeUnmount(() => {
    if (pollTimer) window.clearInterval(pollTimer);
    for (const task of runningTasks.value) {
      void api.taskCancel(task.id).catch(() => undefined);
    }
  });

  return {
    tasks,
    activeTaskId,
    activeTask,
    activeLines,
    runningTasks,
    refreshTasks,
    startBuild,
    startCommand,
    startTest,
    pollTasks,
    startPolling,
    cancelActive,
    removeTask,
    openArtifact,
    selectTask,
    clearActiveLogs,
  };
}
