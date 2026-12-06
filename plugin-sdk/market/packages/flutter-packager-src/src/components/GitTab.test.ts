// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { FlutterProject, GitStatusResponse } from "../types";
import GitTab from "./GitTab.vue";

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
    version: "2.0.0+42",
    description: "",
    hasWindows: true,
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: true, repoRoot: "D:\\work\\demo", branch: "main", dirty: 0, lastCommit: null },
  };
}

describe("GitTab", () => {
  it("keeps Push inside the Git workspace action row", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const onPush = vi.fn();
    const details: GitStatusResponse = {
      summary: {
        isRepo: true,
        repoRoot: "D:\\work\\demo",
        branch: "main",
        dirty: 0,
        lastCommit: "abc1234",
      },
      files: [],
      branches: ["main", "release"],
      upstream: "origin/main",
      aheadBehind: "0 / 0",
    };
    const app = createApp(GitTab, {
      project: project(),
      details,
      loading: false,
      busy: false,
      commitMessage: "",
      onPush,
    });
    app.mount(root);
    roots.push(root);
    apps.push(app);
    await nextTick();

    expect(root.textContent).toContain("Fetch");
    expect(root.textContent).toContain("Pull --ff-only");
    expect(root.textContent).toContain("Push");
    [...root.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "Push")
      ?.click();
    expect(onPush).toHaveBeenCalledOnce();
  });
});
