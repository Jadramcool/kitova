export type FileMode = "rename" | "hash" | "duplicates";
export type HashAlgorithm = "sha256" | "sha512";
export type CaseMode = "keep" | "lower" | "upper";

export interface FileEntry {
  path: string;
  name: string;
  extension: string;
  size: number;
  modifiedMs: number;
}

export interface ScanResponse {
  files: FileEntry[];
  skipped: number;
  truncated: boolean;
}

export interface RenameSettings {
  template: string;
  startIndex: number;
  padding: number;
  find: string;
  replace: string;
  useRegex: boolean;
  caseMode: CaseMode;
}

export interface RenamePlanItem {
  sourcePath: string;
  oldName: string;
  newName: string;
  conflict: string;
  unchanged: boolean;
}

export interface RenameMove {
  from: string;
  to: string;
}

export interface HashResult {
  ok: boolean;
  path: string;
  hash?: string;
  size?: number;
  error?: string;
}

export interface HashResponse {
  algorithm: HashAlgorithm;
  results: HashResult[];
}

export interface DuplicateGroup {
  hash: string;
  size: number;
  wastedBytes: number;
  files: FileEntry[];
}

export interface DuplicateResponse {
  groups: DuplicateGroup[];
  totalWastedBytes: number;
  scanned: number;
  skipped: number;
  truncated: boolean;
}
