// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { WorkspaceAction } from "../../lib/workbenchActions";
import WorkflowBar from "./WorkflowBar.vue";

const roots: HTMLElement[] = [];
const apps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  for (const root of roots.splice(0)) root.remove();
});

describe("WorkflowBar", () => {
  it("keeps the three primary workflows visible and marks the active one", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onSelectWorkflow = vi.fn();
    const app = createApp(WorkflowBar, {
      activeWorkflow: "package",
      projectName: "app_kds",
      projectPath: "D:\\work\\app_kds",
      kindLabel: "应用",
      branch: "ft_upgrade",
      statusLabel: "12 个未提交变更",
      statusTone: "warning",
      primaryAction: null,
      onSelectWorkflow,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    const options = [...root.querySelectorAll<HTMLButtonElement>(".workflow-option")];
    expect(options.map((button) => button.textContent?.trim())).toEqual([
      "调试",
      "打包",
      "Git",
    ]);
    expect(options[1].classList.contains("active")).toBe(true);
    expect(options[1].getAttribute("aria-selected")).toBe("true");
    expect(root.querySelector("h1")?.textContent).toBe("app_kds");
    expect(root.textContent).toContain("应用 · ft_upgrade");
    expect(root.textContent).toContain("12 个未提交变更");

    const projectContext = root.querySelector(".project-context");
    const workflowSwitch = root.querySelector(".workflow-switch");
    const barChildren = [...root.querySelector(".workflow-bar")!.children];
    expect(barChildren.indexOf(projectContext!)).toBeLessThan(
      barChildren.indexOf(workflowSwitch!),
    );

    options[0].click();
    expect(onSelectWorkflow).toHaveBeenCalledWith("debug");
  });

  it("keeps refresh and the current primary action in stable positions", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onRefresh = vi.fn();
    const onPrimary = vi.fn();
    const primaryAction: WorkspaceAction = {
      label: "开始打包",
      title: "构建 Windows Release",
    };
    const app = createApp(WorkflowBar, {
      activeWorkflow: "package",
      projectName: "app_kds",
      projectPath: "D:\\work\\app_kds",
      kindLabel: "应用",
      branch: "",
      statusLabel: "工作台就绪",
      statusTone: "success",
      primaryAction,
      onRefresh,
      onPrimary,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    [...root.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "刷新")
      ?.click();
    [...root.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "开始打包")
      ?.click();

    expect(onRefresh).toHaveBeenCalledOnce();
    expect(onPrimary).toHaveBeenCalledOnce();
  });

  it("leaves the global primary action empty on Git when none is requested", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const app = createApp(WorkflowBar, {
      activeWorkflow: "git",
      projectName: "app_kds",
      projectPath: "D:\\work\\app_kds",
      kindLabel: "应用",
      branch: "main",
      statusLabel: "工作台就绪",
      statusTone: "success",
      primaryAction: null,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    expect(root.querySelector(".primary-action")).toBeNull();
    expect(root.querySelector(".refresh-action")).not.toBeNull();
  });
});
