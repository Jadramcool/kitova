import type {
  DuplicateResponse,
  FileEntry,
  HashAlgorithm,
  HashResponse,
  RenameMove,
  ScanResponse,
} from "./types";

interface TauriGlobal {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
}

declare global {
  interface Window {
    __TAURI__?: TauriGlobal;
  }
}

function tauri(): TauriGlobal {
  const bridge = window.__TAURI__;
  if (!bridge) throw new Error("宿主桥未注入（__TAURI__ 不存在）");
  return bridge;
}

function call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return tauri().core.invoke<T>("native_call", { method, params });
}

export const api = {
  pickFiles(): Promise<{ files: FileEntry[] }> {
    return call("pick_files");
  },

  pickFolder(): Promise<{ path: string | null }> {
    return call("pick_folder");
  },

  scanFiles(params: {
    paths: string[];
    recursive: boolean;
    extensions: string[];
    maxFiles?: number;
  }): Promise<ScanResponse> {
    return call("scan_files", params);
  },

  hashFiles(paths: string[], algorithm: HashAlgorithm): Promise<HashResponse> {
    return call("hash_files", { paths, algorithm });
  },

  renameFiles(items: { path: string; newName: string }[]): Promise<{ moves: RenameMove[] }> {
    return call("rename_files", { items });
  },

  undoRename(moves: RenameMove[]): Promise<{ restored: number }> {
    return call("undo_rename", { moves });
  },

  findDuplicates(params: {
    paths: string[];
    recursive: boolean;
    extensions: string[];
    maxFiles?: number;
  }): Promise<DuplicateResponse> {
    return call("find_duplicates", params);
  },

  async copyText(text: string): Promise<void> {
    try {
      await tauri().core.invoke("clipboard_write", { text });
    } catch {
      await navigator.clipboard.writeText(text);
    }
  },

  revealPath(path: string): Promise<void> {
    return call("reveal_path", { path });
  },
};
