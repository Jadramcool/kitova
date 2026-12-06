export type SearchKind = "all" | "file" | "folder";
export type SearchItemKind = "file" | "folder";
export type SearchCategory =
  | "all"
  | "folder"
  | "excel"
  | "word"
  | "ppt"
  | "pdf"
  | "image"
  | "video"
  | "audio"
  | "archive";
export type SearchSort = "relevance" | "modified_desc" | "name_asc" | "size_desc";
export type EverythingState =
  | "ready"
  | "notInstalled"
  | "sdkMissing"
  | "clientUnavailable"
  | "databaseLoading";

export interface EverythingHealth {
  state: EverythingState;
  installed: boolean;
  clientPath: string | null;
  sdkLoaded: boolean;
  sdkApiVersion: number;
  clientVersion: string | null;
  dbLoaded: boolean;
  ipcReady: boolean;
  isAdmin: boolean | null;
  errorCode: number;
  message: string;
}

export interface SearchItem {
  id: string;
  name: string;
  path: string;
  parentPath: string;
  kind: SearchItemKind;
  extension: string;
  size: number;
  modifiedAt: number;
  available: boolean;
}

export interface SearchParams {
  query: string;
  matchPath: boolean;
  kind: SearchKind;
  extensions: string[];
  limit?: number;
}

export interface SearchResponse {
  items: SearchItem[];
  total: number;
  truncated: boolean;
  elapsedMs: number;
}

export type FilePreviewKind = "text" | "image" | "unsupported";

export interface FilePreview {
  kind: FilePreviewKind;
  mime: string;
  text: string | null;
  dataUrl: string | null;
  size: number;
  truncated: boolean;
  message: string | null;
}

export interface SearchPreferences {
  version: 2;
  category: SearchCategory;
  sortMode: SearchSort;
  previewEnabled: boolean;
  matchPath: boolean;
  recentQueries: string[];
}