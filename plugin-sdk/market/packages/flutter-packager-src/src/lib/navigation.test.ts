import { describe, expect, it } from "vitest";
import type { FlutterProject } from "../types";
import { buildProjectTree } from "./tree";
import {
  activeRootPath,
  pickChildForRoot,
  rootMatchesQuery,
  rootNodes,
  selectableOptions,
} from "./navigation";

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

const rootPath = "D:\\00Development\\02xiaochengProject";
const platformPath = rootPath + "\\lark-flutter-clerk-platform";
const realProjects = [
  project(rootPath, "workspace"),
  project(rootPath + "\\flutter_application_1", "app"),
  project(rootPath + "\\lark-flutter", "app"),
  project(rootPath + "\\lark-flutter-clerk", "app"),
  project(platformPath, "workspace"),
  project(platformPath + "\\app_kds", "app"),
  project(platformPath + "\\app_pad", "app"),
  project(platformPath + "\\app_phone_assistant", "app"),
  project(platformPath + "\\app_pos", "app"),
  project(platformPath + "\\core", "library"),
  project(platformPath + "\\shared_dependencies", "library"),
  project(platformPath + "\\shared_dependencies\\legacy_tdesign_ui", "library"),
];

describe("project navigation", () => {
  it("keeps only the imported workspace as the navigation root", () => {
    const roots = rootNodes(buildProjectTree(realProjects));

    expect(roots).toHaveLength(1);
    expect(roots[0].project.name).toBe("02xiaochengProject");
  });

  it("lists all ten selectable projects and excludes workspace nodes", () => {
    const root = rootNodes(buildProjectTree(realProjects))[0];
    const options = selectableOptions(root);

    expect(options).toHaveLength(10);
    expect(options.map((option) => option.path)).not.toContain(rootPath);
    expect(options.map((option) => option.path)).not.toContain(platformPath);
    expect(options).toEqual(
      expect.arrayContaining([
        { path: rootPath + "\\flutter_application_1", label: "flutter_application_1", kind: "app" },
        { path: rootPath + "\\lark-flutter", label: "lark-flutter", kind: "app" },
        { path: rootPath + "\\lark-flutter-clerk", label: "lark-flutter-clerk", kind: "app" },
        { path: platformPath + "\\app_kds", label: "app_kds", kind: "app" },
        { path: platformPath + "\\app_pad", label: "app_pad", kind: "app" },
        {
          path: platformPath + "\\app_phone_assistant",
          label: "app_phone_assistant",
          kind: "app",
        },
        { path: platformPath + "\\app_pos", label: "app_pos", kind: "app" },
        { path: platformPath + "\\core", label: "core", kind: "library" },
        { path: platformPath + "\\shared_dependencies", label: "shared_dependencies", kind: "library" },
        {
          path: platformPath + "\\shared_dependencies\\legacy_tdesign_ui",
          label: "shared_dependencies / legacy_tdesign_ui",
          kind: "library",
        },
      ]),
    );
  });

  it("returns a non-workspace root as its only selectable option", () => {
    const root = buildProjectTree([project("D:\\work\\single_library", "library")])[0];

    expect(selectableOptions(root)).toEqual([
      { path: "D:\\work\\single_library", label: "single_library", kind: "library" },
    ]);
  });

  it("prefers a remembered child, then the first app, then any project", () => {
    const root = rootNodes(buildProjectTree(realProjects))[0];
    const appOptions = selectableOptions(root).filter((option) => option.kind === "app");

    expect(pickChildForRoot(root, platformPath + "\\app_pos")).toBe(platformPath + "\\app_pos");
    expect(pickChildForRoot(root, "D:\\missing\\app")).toBe(appOptions[0].path);

    const libraryRoot = buildProjectTree([
      project("D:\\work\\libs", "workspace"),
      project("D:\\work\\libs\\core", "library"),
      project("D:\\work\\libs\\shared", "library"),
    ])[0];
    expect(pickChildForRoot(libraryRoot)).toBe("D:\\work\\libs\\core");
  });

  it("falls back to the root when there are no selectable descendants", () => {
    const root = buildProjectTree([project("D:\\work\\empty_workspace", "workspace")])[0];

    expect(selectableOptions(root)).toEqual([]);
    expect(pickChildForRoot(root)).toBe("D:\\work\\empty_workspace");
  });

  it("finds the root for deep paths with mixed case and slash styles", () => {
    const tree = buildProjectTree(realProjects);

    expect(
      activeRootPath(tree, "d:/00development/02XIAOCHENGPROJECT/lark-flutter-clerk-platform/shared_dependencies/LEGACY_TDESIGN_UI"),
    ).toBe(rootPath);
  });

  it("matches a root by any descendant and rejects unrelated queries", () => {
    const root = rootNodes(buildProjectTree(realProjects))[0];

    expect(rootMatchesQuery(root, "app_pos")).toBe(true);
    expect(rootMatchesQuery(root, "no-such-project")).toBe(false);
  });
});
