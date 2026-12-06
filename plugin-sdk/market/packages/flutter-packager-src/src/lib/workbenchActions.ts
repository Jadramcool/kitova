import type { DebugView, PackagingPlatform, PackagerTab } from "../types";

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
  debugView: DebugView;
  isWorkspace: boolean;
  isApp: boolean;
  sessionActive: boolean;
  sessionStopping: boolean;
  taskRunning: boolean;
  packaging: boolean;
  projectVersion: string;
  platform: PackagingPlatform;
  platformAvailable: boolean;
  hostSupportsPlatform: boolean;
}

export function resolvePrimaryAction(input: PrimaryActionInput): WorkspaceAction | null {
  if (input.tab === "debug") {
    if (input.debugView === "tests") return null;
    if (input.sessionActive) {
      return {
        label: input.sessionStopping ? "停止中" : "停止调试",
        tone: "danger",
        busy: input.sessionStopping,
        disabled: input.isWorkspace,
        title: "结束当前 Flutter 调试会话",
      };
    }
    return {
      label: "开始调试",
      disabled: input.isWorkspace,
      title: input.isWorkspace ? "请选择具体 Flutter 应用" : "启动 Flutter 调试会话",
    };
  }

  if (input.tab === "package") {
    return {
      label: input.packaging ? "生成安装包" : input.taskRunning ? "打包中" : "开始打包",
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
                ? "构建 Windows Release，并按配置生成 NSIS 安装包"
                : `构建 ${input.platform} 打包产物`
              : `当前工程未包含 ${input.platform} 平台目录`,
    };
  }

  return null;
}
