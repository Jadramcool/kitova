import { describe, expect, it, vi } from "vitest";
import type { FlutterProject } from "../types";

const apiMocks = vi.hoisted(() => ({
  archiveArtifacts: vi.fn(),
  deleteArtifact: vi.fn(),
}));

vi.mock("../api", () => ({ api: apiMocks }));

import { useFlutterArtifacts } from "./useFlutterArtifacts";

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

describe("useFlutterArtifacts", () => {
  it("archives, refreshes the project, and reveals the archive directory", async () => {
    const refreshProject = vi.fn().mockResolvedValue(project());
    const notify = vi.fn();
    const revealPath = vi.fn().mockResolvedValue(undefined);
    apiMocks.archiveArtifacts.mockResolvedValue({
      action: "archive",
      archivedDir: "D:\\work\\demo\\artifacts-archive\\archive-1",
      moved: ["D:\\work\\demo\\artifacts-archive\\archive-1\\app.apk"],
      deleted: [],
    });
    const artifacts = useFlutterArtifacts({
      getProject: project,
      refreshProject,
      notify,
      revealPath,
    });

    await artifacts.archiveArtifacts(["D:\\work\\demo\\build\\app.apk"]);

    expect(refreshProject).toHaveBeenCalledWith(project().path);
    expect(revealPath).toHaveBeenCalledWith(
      "D:\\work\\demo\\artifacts-archive\\archive-1",
    );
    expect(notify).toHaveBeenCalledWith(expect.stringContaining("已归档 1 个产物"), "ok", 6000);
  });

  it("surfaces delete failures without clearing the busy state incorrectly", async () => {
    apiMocks.deleteArtifact.mockRejectedValue(new Error("文件被占用"));
    const notify = vi.fn();
    const artifacts = useFlutterArtifacts({
      getProject: project,
      refreshProject: vi.fn().mockResolvedValue(project()),
      notify,
      revealPath: vi.fn().mockResolvedValue(undefined),
    });

    await artifacts.deleteArtifact("D:\\work\\demo\\build\\app.apk");

    expect(artifacts.busy.value).toBe(false);
    expect(artifacts.busyPath.value).toBe("");
    expect(notify).toHaveBeenCalledWith("删除产物失败：文件被占用", "err", 8000);
  });
});
