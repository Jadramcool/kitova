import type { PackagingPlatform, PackagerTab } from "../types";

export interface WorkspaceAction {
  label: string;
  busyLabel?: string;
  disabled?: boolean;
  busy?: boolean;
  title?: string;
  tone?: "accent" | "danger";
}

export interface PrimaryActionInput {
  tab: PackagerTab;
  isWorkspace: boolean;
  isApp: boolean;
  sessionActive: boolean;
  sessionStopping: boolean;
  taskRunning: boolean;
  packaging: boolean;
  defaultBuildName: string | null;
  testRunning: boolean;
  testLoading: boolean;
  testFileCount: number;
  gitRepo: boolean;
  gitBusy: boolean;
  selectedCommandName: string | null;
  projectVersion: string;
  platform: PackagingPlatform;
  platformAvailable: boolean;
  hostSupportsPlatform: boolean;
}

export function resolvePrimaryAction(input: PrimaryActionInput): WorkspaceAction | null {
  if (input.tab === "project") {
    return {
      label: "启动调试",
      disabled: input.isWorkspace,
      title: input.isWorkspace ? "请选择具体 Flutter 应用" : "启动 Flutter Debug 会话",
    };
  }

  if (input.tab === "run") {
    if (input.sessionActive) {
      return {
        label: input.sessionStopping ? "停止中" : "停止会话",
        tone: "danger",
        busy: input.sessionStopping,
        disabled: input.isWorkspace,
        title: "结束当前 Flutter 会话",
      };
    }
    return {
      label: "启动会话",
      disabled: input.isWorkspace,
      title: input.isWorkspace ? "请选择具体 Flutter 应用" : "启动新的 Flutter 会话",
    };
  }

  if (input.tab === "build") {
    return {
      label: "默认构建",
      disabled: input.isWorkspace || !input.defaultBuildName,
      busy: input.taskRunning,
      busyLabel: "任务运行中",
      title: input.defaultBuildName
        ? `使用默认预设：${input.defaultBuildName}`
        : "当前项目没有可用的默认构建命令",
    };
  }

  if (input.tab === "tests") {
    return {
      label: "运行全部测试",
      disabled: input.isWorkspace || input.testLoading || !input.testFileCount,
      busy: input.testRunning,
      busyLabel: "测试运行中",
      title: input.testFileCount
        ? `运行 ${input.testFileCount} 个测试文件`
        : "尚未发现测试文件",
    };
  }

  if (input.tab === "installer") {
    return {
      label: input.packaging ? "生成 NSIS" : input.taskRunning ? "打包中" : "开始打包",
      disabled:
        !input.isApp ||
        !input.platformAvailable ||
        !input.hostSupportsPlatform ||
        !input.projectVersion.trim(),
      busy: input.taskRunning || input.packaging,
      busyLabel: input.packaging ? "生成安装包" : "任务运行中",
      title: !input.isApp
        ? "只有 Flutter 应用可以执行平台打包"
        : !input.hostSupportsPlatform
          ? "iOS 构建需要 macOS、Xcode 和 CocoaPods"
          : !input.projectVersion.trim()
            ? "请先在 pubspec.yaml 中声明 version"
            : input.platformAvailable
              ? input.platform === "windows"
                ? "构建 Windows Release，并自动生成 NSIS 安装包"
                : `构建 ${input.platform} 打包产物`
              : `当前工程未包含 ${input.platform} 平台目录`,
    };
  }

  if (input.tab === "git") {
    return {
      label: "Push",
      disabled: !input.gitRepo,
      busy: input.gitBusy,
      busyLabel: "执行中",
      title: input.gitRepo ? "推送当前分支" : "当前工程不在 Git 仓库中",
    };
  }

  return {
    label: "运行命令",
    disabled: !input.selectedCommandName,
    title: input.selectedCommandName
      ? `运行 ${input.selectedCommandName}`
      : "当前项目没有可用命令",
  };
}
