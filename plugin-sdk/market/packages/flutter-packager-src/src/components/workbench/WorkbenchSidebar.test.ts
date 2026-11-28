// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import type { FlutterProject, ImportedRootInfo } from "../../types";
import WorkbenchSidebar from "./WorkbenchSidebar.vue";

const roots: HTMLElement[] = [];
const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  for (const root of roots.splice(0)) root.remove();
});

function project(): FlutterProject {
  return {
    path: "D:\\work\\demo",
    kind: "app",
    name: "demo",
    version: "1.0.0+1",
    description: "",
    hasAndroid: true,
    hasIos: false,
    hasWindows: true,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: true, repoRoot: null, branch: "main", dirty: 0, lastCommit: null },
  };
}

describe("WorkbenchSidebar", () => {
  it("keeps the tool rail outside the scrolling content region", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const demo = project();
    const rootInfo: ImportedRootInfo = {
      path: demo.path,
      name: demo.name,
      kind: "app",
      childCount: 0,
      status: "ready",
      error: "",
      searchText: demo.name,
    };
    const app = createApp(WorkbenchSidebar, {
      search: "",
      roots: [rootInfo],
      activeRootPath: demo.path,
      activeProjectPath: demo.path,
      projectOptions: [{ path: demo.path, label: demo.name, kind: "app" }],
      projects: [demo],
      sessions: [],
      activeSessionId: "",
      tasks: [],
      activeTaskId: "",
      activeView: "project",
      scanning: false,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    const scroll = root.querySelector(".sidebar-scroll");
    const tools = root.querySelector(".tools-section");
    expect(scroll).not.toBeNull();
    expect(tools).not.toBeNull();
    expect(scroll?.contains(tools!)).toBe(false);
    expect(tools?.parentElement?.classList.contains("workbench-sidebar")).toBe(true);
    expect(tools?.querySelectorAll(".tool-list button")).toHaveLength(5);
  });
});
