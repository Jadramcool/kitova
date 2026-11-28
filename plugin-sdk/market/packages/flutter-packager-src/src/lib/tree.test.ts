import { describe, expect, it } from "vitest";
import type { FlutterProject } from "../types";
import { buildProjectTree, type ProjectNode } from "./tree";

function project(
  path: string,
  kind: FlutterProject["kind"],
  overrides: Partial<FlutterProject> = {},
): FlutterProject {
  const parts = path.split(/[\\/]/).filter(Boolean);
  const name = parts[parts.length - 1] ?? path;
  return {
    path,
    kind,
    name,
    version: kind === "workspace" ? "" : "1.0.0",
    description: "",
    hasWindows: kind === "app",
    releaseDir: null,
    exePath: null,
    installerScript: null,
    installerKind: "none",
    installers: [],
    artifacts: [],
    git: { isRepo: false, repoRoot: null, branch: null, dirty: 0, lastCommit: null },
    ...overrides,
  };
}

function flatten(nodes: ProjectNode[]): Array<{ name: string; kind: string; depth: number }> {
  const result: Array<{ name: string; kind: string; depth: number }> = [];
  const visit = (node: ProjectNode) => {
    result.push({ name: node.project.name, kind: node.project.kind, depth: node.depth });
    node.children.forEach(visit);
  };
  nodes.forEach(visit);
  return result;
}

function descendantCount(node: ProjectNode): number {
  return node.children.reduce((total, child) => total + 1 + descendantCount(child), 0);
}

describe("buildProjectTree", () => {
  const root = "D:\\00Development\\02xiaochengProject";
  const realProjects = [
    project(root, "workspace"),
    project(root + "\\flutter_application_1", "app"),
    project(root + "\\lark-flutter", "app"),
    project(root + "\\lark-flutter-clerk", "app"),
    project(root + "\\lark-flutter-clerk-platform", "workspace"),
    project(root + "\\lark-flutter-clerk-platform\\app_kds", "app"),
    project(root + "\\lark-flutter-clerk-platform\\app_pad", "app"),
    project(root + "\\lark-flutter-clerk-platform\\app_phone_assistant", "app"),
    project(root + "\\lark-flutter-clerk-platform\\app_pos", "app"),
    project(root + "\\lark-flutter-clerk-platform\\core", "library"),
    project(root + "\\lark-flutter-clerk-platform\\shared_dependencies", "library"),
    project(
      root + "\\lark-flutter-clerk-platform\\shared_dependencies\\legacy_tdesign_ui",
      "library",
    ),
  ];

  it("builds the real 12-project workspace tree with depths and sorting", () => {
    const tree = buildProjectTree(realProjects);

    expect(tree).toHaveLength(1);
    expect(tree[0].project.name).toBe("02xiaochengProject");
    expect(tree[0].depth).toBe(0);
    expect(descendantCount(tree[0])).toBe(11);
    expect(descendantCount(tree[0].children[0])).toBe(7);
    expect(flatten(tree)).toEqual([
      { name: "02xiaochengProject", kind: "workspace", depth: 0 },
      { name: "lark-flutter-clerk-platform", kind: "workspace", depth: 1 },
      { name: "app_kds", kind: "app", depth: 2 },
      { name: "app_pad", kind: "app", depth: 2 },
      { name: "app_phone_assistant", kind: "app", depth: 2 },
      { name: "app_pos", kind: "app", depth: 2 },
      { name: "core", kind: "library", depth: 2 },
      { name: "shared_dependencies", kind: "library", depth: 2 },
      { name: "legacy_tdesign_ui", kind: "library", depth: 3 },
      { name: "flutter_application_1", kind: "app", depth: 1 },
      { name: "lark-flutter", kind: "app", depth: 1 },
      { name: "lark-flutter-clerk", kind: "app", depth: 1 },
    ]);
  });

  it("does not treat a name prefix as a directory ancestor", () => {
    const tree = buildProjectTree([
      project("D:\\work\\app_pos", "app"),
      project("D:\\work\\app_pos2", "app"),
    ]);

    expect(tree.map((node) => node.project.name)).toEqual(["app_pos", "app_pos2"]);
    expect(tree.every((node) => node.children.length === 0)).toBe(true);
  });

  it("normalizes Windows case and slash styles before finding the nearest ancestor", () => {
    const tree = buildProjectTree([
      project("D:\\Work\\Repo", "workspace"),
      project("d:/work/repo/App", "app"),
      project("D:\\WORK\\REPO\\APP\\feature", "library"),
    ]);

    expect(flatten(tree)).toEqual([
      { name: "Repo", kind: "workspace", depth: 0 },
      { name: "App", kind: "app", depth: 1 },
      { name: "feature", kind: "library", depth: 2 },
    ]);
  });

  it("deduplicates the same path after normalization", () => {
    const duplicatePath = "D:\\work\\repo\\nested_app";
    const tree = buildProjectTree([
      project("D:\\work\\repo", "workspace"),
      project(duplicatePath, "app", { name: "standalone_copy" }),
      project("d:/WORK/REPO/NESTED_APP", "app", { name: "nested_copy" }),
    ]);

    expect(flatten(tree)).toEqual([
      { name: "repo", kind: "workspace", depth: 0 },
      { name: "nested_copy", kind: "app", depth: 1 },
    ]);
  });

  it("returns one root for a single project without ancestors", () => {
    const tree = buildProjectTree([project("D:\\work\\single_app", "app")]);

    expect(tree).toHaveLength(1);
    expect(tree[0]).toMatchObject({ depth: 0, children: [] });
    expect(tree[0].project.name).toBe("single_app");
  });

  it("keeps matching children, their ancestors, and no unrelated branches", () => {
    const tree = buildProjectTree(realProjects, { query: "LEGACY_TDESIGN_UI" });

    expect(flatten(tree)).toEqual([
      { name: "02xiaochengProject", kind: "workspace", depth: 0 },
      { name: "lark-flutter-clerk-platform", kind: "workspace", depth: 1 },
      { name: "shared_dependencies", kind: "library", depth: 2 },
      { name: "legacy_tdesign_ui", kind: "library", depth: 3 },
    ]);
  });

  it("shows the full subtree when a parent project matches", () => {
    const tree = buildProjectTree(realProjects, { query: "lark-flutter-clerk-platform" });
    const platform = tree[0]?.children[0];

    expect(platform?.project.name).toBe("lark-flutter-clerk-platform");
    expect(descendantCount(platform!)).toBe(7);
    expect(flatten(tree).map((row) => row.name)).toEqual([
      "02xiaochengProject",
      "lark-flutter-clerk-platform",
      "app_kds",
      "app_pad",
      "app_phone_assistant",
      "app_pos",
      "core",
      "shared_dependencies",
      "legacy_tdesign_ui",
    ]);
  });
});
