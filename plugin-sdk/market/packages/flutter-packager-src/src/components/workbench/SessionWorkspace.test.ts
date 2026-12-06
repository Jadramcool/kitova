// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FlutterProject, SessionSnapshot } from "../../types";
import SessionWorkspace from "./SessionWorkspace.vue";

const roots: HTMLElement[] = [];
const apps: ReturnType<typeof createApp>[] = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  for (const root of roots.splice(0)) root.remove();
});

function project(): FlutterProject {
  return {
    path: "D:\\work\\demo",
    kind: "app",
    name: "demo",
    version: "1.0.0",
    description: "",
    hasWindows: true,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: false, repoRoot: null, branch: null, dirty: 0, lastCommit: null },
  };
}

function session(state: SessionSnapshot["state"] = "running"): SessionSnapshot {
  return {
    sessionId: "session-1",
    projectPath: "D:\\work\\demo",
    sdkPath: "C:\\flutter",
    sdkSource: "PATH",
    sdkVersion: "3.38.3",
    deviceId: "windows",
    mode: "debug",
    environmentName: "qa",
    state,
    operation: null,
    error: null,
    exitCode: null,
    startedMs: 1,
    elapsedMs: 1000,
    serviceUri: "ws://127.0.0.1:1234/token/ws",
    capabilities: {},
    threads: [{ id: 1, name: "main" }],
    attached: false,
    autoHotReload: false,
  };
}

function mountSession(
  activeSession: SessionSnapshot | null,
  handlers: {
    onStartNetwork?: () => void;
    onStopNetwork?: () => void;
    onOpenConfig?: () => void;
  } = {},
): HTMLElement {
  const root = document.createElement("div");
  document.body.append(root);
  const app = createApp(SessionWorkspace, {
    project: project(),
    activeSession,
    lines: [],
    devtoolsLoading: false,
    devtoolsError: "",
    devtoolsUrl: "",
    networkRequests: [],
    networkSelectedId: "",
    networkDetail: null,
    networkLoading: false,
    networkDetailLoading: false,
    networkDetailTruncated: false,
    networkError: "",
    networkDetailError: "",
    networkRecording: false,
    debuggerPaused: false,
    debuggerLoading: false,
    debuggerError: "",
    frames: [],
    selectedFrame: null,
    scopes: [],
    variables: [],
    evaluation: null,
    source: null,
    breakpoints: {},
    onStartNetwork: handlers.onStartNetwork,
    onStopNetwork: handlers.onStopNetwork,
    onOpenConfig: handlers.onOpenConfig,
  });
  app.mount(root);
  roots.push(root);
  apps.push(app);
  return root;
}

describe("SessionWorkspace", () => {
  it("starts network recording when the network detail tab opens", async () => {
    const onStartNetwork = vi.fn();
    const onStopNetwork = vi.fn();
    const root = mountSession(session(), { onStartNetwork, onStopNetwork });
    await nextTick();

    const networkTab = [...root.querySelectorAll<HTMLButtonElement>(".detail-tabs button")].find(
      (button) => button.textContent?.includes("网络"),
    );
    networkTab?.click();
    await nextTick();
    expect(onStartNetwork).toHaveBeenCalled();
  });

  it.each([
    ["stopped", null],
    ["ended", session("ended")],
    ["failed", session("failed")],
  ])("offers a return to project configuration when the session is %s", async (_, activeSession) => {
    const onOpenConfig = vi.fn();
    const root = mountSession(activeSession, { onOpenConfig });
    await nextTick();

    const configButton = [...root.querySelectorAll<HTMLButtonElement>("button")].find(
      (button) => button.textContent?.includes("返回配置"),
    );
    expect(configButton?.title).toContain("返回启动配置");

    configButton?.click();
    await nextTick();
    expect(onOpenConfig).toHaveBeenCalledOnce();
  });

  it("does not offer configuration navigation while the session is running", async () => {
    const root = mountSession(session());
    await nextTick();

    expect(
      [...root.querySelectorAll<HTMLButtonElement>("button")].some((button) =>
        button.textContent?.includes("返回配置"),
      ),
    ).toBe(false);
  });
});
