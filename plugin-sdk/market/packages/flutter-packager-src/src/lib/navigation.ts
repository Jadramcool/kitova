import type { FlutterProject } from "../types";
import type { ProjectNode } from "./tree";

export type ProjectOption = {
  path: string;
  label: string;
  kind: FlutterProject["kind"];
};

function pathWithSeparators(path: string): string {
  return path.trim().replaceAll("\\", "/").replace(/\/+/g, "/").replace(/\/+$/, "");
}

function normalizeProjectPath(path: string): string {
  return pathWithSeparators(path).toLocaleLowerCase();
}

function isSameOrAncestor(ancestor: string, candidate: string): boolean {
  const parent = normalizeProjectPath(ancestor);
  const child = normalizeProjectPath(candidate);
  return Boolean(parent) && (child === parent || child.startsWith(parent + "/"));
}

/** Returns the top-level project nodes. */
export function rootNodes(tree: ProjectNode[]): ProjectNode[] {
  return tree;
}

/**
 * Lists selectable projects below a root. Workspace nodes are structural only
 * and are omitted, while their descendants remain selectable.
 */
export function selectableOptions(root: ProjectNode): ProjectOption[] {
  const options: ProjectOption[] = [];

  if (root.project.kind !== "workspace") {
    options.push({
      path: root.project.path,
      label: root.project.name,
      kind: root.project.kind,
    });
  }

  const visitChildren = (node: ProjectNode, segments: string[]) => {
    for (const child of node.children) {
      if (child.project.kind === "workspace") {
        visitChildren(child, segments);
        continue;
      }

      const childSegments = [...segments, child.project.name];
      options.push({
        path: child.project.path,
        label: childSegments.join(" / "),
        kind: child.project.kind,
      });
      visitChildren(child, childSegments);
    }
  };

  visitChildren(root, []);
  return options;
}

/** Picks a remembered project when valid, otherwise the first app, then any project. */
export function pickChildForRoot(root: ProjectNode, remembered?: string): string {
  const options = selectableOptions(root);
  if (remembered) {
    const normalizedRemembered = normalizeProjectPath(remembered);
    const match = options.find(
      (option) => normalizeProjectPath(option.path) === normalizedRemembered,
    );
    if (match) return match.path;
  }

  return options.find((option) => option.kind === "app")?.path ?? options[0]?.path ?? root.project.path;
}

/** Finds the top-level root containing a concrete project path. */
export function activeRootPath(tree: ProjectNode[], selectedPath: string): string {
  if (!selectedPath.trim()) return "";
  return tree.find((root) => isSameOrAncestor(root.project.path, selectedPath))?.project.path ?? "";
}

/**
 * Matches a root when its own metadata or any descendant matches the query.
 * Paths use Windows semantics so case and slash style do not affect matches.
 */
export function rootMatchesQuery(root: ProjectNode, query: string): boolean {
  const normalizedQuery = pathWithSeparators(query).toLocaleLowerCase();
  if (!normalizedQuery) return true;

  const visit = (node: ProjectNode): boolean => {
    const haystack = [node.project.name, pathWithSeparators(node.project.path), node.project.description]
      .join(" ")
      .toLocaleLowerCase();
    return haystack.includes(normalizedQuery) || node.children.some(visit);
  };

  return visit(root);
}
