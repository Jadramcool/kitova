import { shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import type { FlutterProject, FlutterTestFile } from "../types";

interface Options {
  getProject: () => FlutterProject | null;
  startTest: (params: {
    projectPath: string;
    args: string[];
  }) => Promise<unknown>;
  notify: (message: string, tone?: "ok" | "err" | "muted", timeout?: number) => void;
}

export function useFlutterTests(options: Options) {
  const files = shallowRef<FlutterTestFile[]>([]);
  const loading = shallowRef(false);

  async function discover() {
    const project = options.getProject();
    if (!project || project.kind === "workspace") {
      files.value = [];
      return;
    }
    loading.value = true;
    try {
      const response = await api.discoverTests(project.path);
      files.value = response.tests;
    } catch (error) {
      options.notify(`测试文件发现失败：${errorMessage(error)}`, "err", 7000);
    } finally {
      loading.value = false;
    }
  }

  async function run(args: string[]) {
    const project = options.getProject();
    if (!project || project.kind === "workspace") return;
    await options.startTest({
      projectPath: project.path,
      args,
    });
  }

  return {
    files,
    loading,
    discover,
    runAll: () => run([]),
    runFile: (file: FlutterTestFile) => run([file.path]),
  };
}
