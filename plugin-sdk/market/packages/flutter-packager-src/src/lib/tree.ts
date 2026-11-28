import type { FlutterProject } from "../types";

export type ProjectNode = {
  project: FlutterProject;
  depth: number;
  children: ProjectNode[];
};

export type BuildProjectTreeOptions = {
  query?: string;
};

const KIND_ORDER: Record<FlutterProject["kind"], number> = {
  workspace: 0,
  app: 1,
  library: 2,
};

function normalizeProjectPath(path: string): string {
  return path
    .trim()
    .replaceAll("\\", "/")
    .replace(/\/+/g, "/")
    .replace(/\/+$/, "")
    .toLocaleLowerCase();
}

function isStrictAncestor(parent: string, child: string): boolean {
  return Boolean(parent) && child.startsWith(parent + "/");
}

function compareProjects(left: FlutterProject, right: FlutterProject): number {
  const kind = KIND_ORDER[left.kind] - KIND_ORDER[right.kind];
  if (kind !== 0) return kind;
  const name = left.name.localeCompare(right.name, undefined, {
    numeric: true,
    sensitivity: "base",
  });
  if (name !== 0) return name;
  return normalizeProjectPath(left.path).localeCompare(normalizeProjectPath(right.path));
}

function sortTree(nodes: ProjectNode[]): void {
  nodes.sort((left, right) => compareProjects(left.project, right.project));
  for (const node of nodes) sortTree(node.children);
}

function setDepth(nodes: ProjectNode[], depth: number): void {
  for (const node of nodes) {
    node.depth = depth;
    setDepth(node.children, depth + 1);
  }
}

function matchesQuery(project: FlutterProject, query: string): boolean {
  return [project.name, project.path, project.description]
    .join(" ")
    .toLocaleLowerCase()
    .includes(query);
}

function filterTree(nodes: ProjectNode[], query: string): ProjectNode[] {
  const result: ProjectNode[] = [];
  for (const node of nodes) {
    const selfMatches = matchesQuery(node.project, query);
    const filteredChildren = filterTree(node.children, query);
    if (!selfMatches && filteredChildren.length === 0) continue;
    result.push({
      project: node.project,
      depth: node.depth,
      children: selfMatches ? node.children : filteredChildren,
    });
  }
  return result;
}

/**
 * Builds a directory tree from the flat scan result.
 *
 * Paths are compared like Windows directories: case-insensitive and with both
 * slash styles normalized. When a path appears more than once, the later scan
 * entry wins so a project found inside its workspace is not promoted again as
 * a separate top-level entry.
 */
export function buildProjectTree(
  projects: FlutterProject[],
  options: BuildProjectTreeOptions = {},
): ProjectNode[] {
  const byPath = new Map<string, FlutterProject>();
  for (const project of projects) {
    const path = normalizeProjectPath(project.path);
    if (path) byPath.set(path, project);
  }

  const entries = [...byPath.entries()];
  const nodes = new Map<string, ProjectNode>();
  for (const [path, project] of entries) {
    nodes.set(path, { project, depth: 0, children: [] });
  }

  const roots: ProjectNode[] = [];
  for (const [path] of entries) {
    let parentPath = "";
    for (const [candidate] of entries) {
      if (
        candidate !== path &&
        candidate.length > parentPath.length &&
        isStrictAncestor(candidate, path)
      ) {
        parentPath = candidate;
      }
    }

    const node = nodes.get(path);
    if (!node) continue;
    if (parentPath) nodes.get(parentPath)?.children.push(node);
    else roots.push(node);
  }

  sortTree(roots);
  setDepth(roots, 0);

  const query = options.query?.trim().toLocaleLowerCase() ?? "";
  return query ? filterTree(roots, query) : roots;
}
