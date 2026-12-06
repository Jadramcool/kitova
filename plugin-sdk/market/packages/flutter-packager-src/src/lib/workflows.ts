import type { PackagerTab } from "../types";

export interface PrimaryWorkflow {
  id: PackagerTab;
  label: string;
}

export const primaryWorkflows = [
  { id: "debug", label: "调试" },
  { id: "package", label: "打包" },
  { id: "git", label: "Git" },
] as const satisfies ReadonlyArray<PrimaryWorkflow>;

export function isPackagerTab(value: string): value is PackagerTab {
  return primaryWorkflows.some((workflow) => workflow.id === value);
}
