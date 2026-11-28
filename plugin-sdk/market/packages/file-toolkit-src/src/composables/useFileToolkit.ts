import { computed, reactive, ref } from "vue";
import { api } from "../api";
import type {
  DuplicateResponse,
  FileEntry,
  FileMode,
  HashAlgorithm,
  HashResult,
  RenameMove,
  RenameSettings,
} from "../types";
import {
  buildRenamePlan,
  fileExtension,
  fileStem,
  renameRuleError as getRenameRuleError,
} from "../lib/rename";

type NoticeTone = "ok" | "err" | "muted";
interface ScanState {
  skipped: number;
  truncated: boolean;
}

const DEFAULT_RENAME: RenameSettings = {
  template: "{name}-{index}",
  startIndex: 1,
  padding: 2,
  find: "",
  replace: "",
  useRegex: false,
  caseMode: "keep",
};

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function parseExtensions(value: string): string[] {
  return value
    .split(/[\s,;]+/)
    .map((item) => item.trim().replace(/^\./, "").toLocaleLowerCase())
    .filter(Boolean);
}

export function useFileToolkit() {
  const mode = ref<FileMode>("rename");
  const files = ref<FileEntry[]>([]);
  const roots = ref<string[]>([]);
  const selectedPaths = ref<Set<string>>(new Set());
  const recursive = ref(true);
  const extensionFilter = ref("");
  const busy = ref(false);
  const busyLabel = ref("");
  const scanState = ref<ScanState | null>(null);
  const notice = ref("");
  const noticeTone = ref<NoticeTone>("muted");
  const renameSettings = reactive<RenameSettings>({ ...DEFAULT_RENAME });
  const hashAlgorithm = ref<HashAlgorithm>("sha256");
  const hashResults = ref<HashResult[]>([]);
  const duplicateData = ref<DuplicateResponse | null>(null);
  const lastMoves = ref<RenameMove[]>([]);
  let noticeTimer: number | undefined;

  const selectedFiles = computed(() =>
    files.value.filter((file) => selectedPaths.value.has(file.path)),
  );
  const selectedTotalSize = computed(() =>
    selectedFiles.value.reduce((sum, file) => sum + file.size, 0),
  );
  const selectedCount = computed(() => selectedFiles.value.length);
  const renameRuleError = computed(() => getRenameRuleError(renameSettings));
  const conflictCount = computed(
    () => renamePlan.value.filter((item) => item.conflict).length,
  );
  const renamePlan = computed(() =>
    buildRenamePlan(files.value, selectedPaths.value, renameSettings),
  );
  const dirtyRenameCount = computed(
    () => renamePlan.value.filter((item) => !item.unchanged && !item.conflict).length,
  );
  const hashErrorCount = computed(() => hashResults.value.filter((item) => !item.ok).length);
  const allSelected = computed(
    () => files.value.length > 0 && selectedCount.value === files.value.length,
  );

  function showNotice(text: string, tone: NoticeTone = "muted", timeout = 3600) {
    notice.value = text;
    noticeTone.value = tone;
    if (noticeTimer) window.clearTimeout(noticeTimer);
    noticeTimer = window.setTimeout(() => {
      notice.value = "";
    }, timeout);
  }

  function invalidateResults() {
    hashResults.value = [];
    duplicateData.value = null;
  }

  function mergeFiles(entries: FileEntry[]): number {
    const known = new Set(files.value.map((file) => file.path.toLocaleLowerCase()));
    let added = 0;
    for (const entry of entries) {
      const key = entry.path.toLocaleLowerCase();
      if (known.has(key)) continue;
      known.add(key);
      files.value.push(entry);
      selectedPaths.value.add(entry.path);
      added += 1;
    }
    return added;
  }

  async function addFiles() {
    if (busy.value) return;
    busy.value = true;
    busyLabel.value = "选择文件";
    try {
      const result = await api.pickFiles();
      if (!result.files.length) {
        showNotice("已取消选择", "muted");
        return;
      }
      const added = mergeFiles(result.files);
      scanState.value = null;
      invalidateResults();
      showNotice(`已添加 ${added} 个文件`, "ok");
    } catch (error) {
      showNotice(`选择文件失败：${messageOf(error)}`, "err", 5000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  async function addFolder() {
    if (busy.value) return;
    busy.value = true;
    busyLabel.value = "选择文件夹";
    try {
      const picked = await api.pickFolder();
      if (!picked.path) {
        showNotice("已取消选择", "muted");
        return;
      }
      if (!roots.value.some((root) => root.toLocaleLowerCase() === picked.path!.toLocaleLowerCase())) {
        roots.value.push(picked.path);
      }
      busyLabel.value = "扫描文件";
      const result = await api.scanFiles({
        paths: [picked.path],
        recursive: recursive.value,
        extensions: parseExtensions(extensionFilter.value),
      });
      const added = mergeFiles(result.files);
      scanState.value = {
        skipped: result.skipped,
        truncated: result.truncated,
      };
      invalidateResults();
      const suffix = result.truncated ? "，已达到扫描上限" : "";
      showNotice(`已从文件夹添加 ${added} 个文件${suffix}`, result.truncated ? "muted" : "ok");
    } catch (error) {
      showNotice(`扫描文件夹失败：${messageOf(error)}`, "err", 5000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  async function rescan() {
    if (busy.value) return;
    const paths = roots.value.length ? roots.value : files.value.map((file) => file.path);
    if (!paths.length) {
      showNotice("请先选择文件或文件夹", "err");
      return;
    }
    busy.value = true;
    busyLabel.value = "重新扫描";
    try {
      const result = await api.scanFiles({
        paths,
        recursive: recursive.value,
        extensions: parseExtensions(extensionFilter.value),
      });
      const previous = new Set(selectedPaths.value);
      files.value = result.files;
      selectedPaths.value = new Set(
        result.files.filter((file) => previous.has(file.path)).map((file) => file.path),
      );
      if (!selectedPaths.value.size) {
        for (const file of result.files) selectedPaths.value.add(file.path);
      }
      scanState.value = {
        skipped: result.skipped,
        truncated: result.truncated,
      };
      invalidateResults();
      lastMoves.value = [];
      showNotice(
        `已刷新 ${result.files.length} 个文件${result.truncated ? "（已截断）" : ""}`,
        result.truncated ? "muted" : "ok",
      );
    } catch (error) {
      showNotice(`刷新失败：${messageOf(error)}`, "err", 5000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  function toggle(path: string) {
    if (busy.value) return;
    const next = new Set(selectedPaths.value);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    selectedPaths.value = next;
  }

  function selectAll(value: boolean) {
    if (busy.value) return;
    selectedPaths.value = value
      ? new Set(files.value.map((file) => file.path))
      : new Set();
  }

  function removeSelected() {
    if (busy.value) return;
    if (!selectedCount.value) return;
    const removing = new Set(selectedPaths.value);
    files.value = files.value.filter((file) => !removing.has(file.path));
    selectedPaths.value = new Set();
    invalidateResults();
    lastMoves.value = [];
    showNotice(`已从队列移除 ${removing.size} 个文件`, "muted");
  }

  function clearAll() {
    if (busy.value) return;
    files.value = [];
    roots.value = [];
    selectedPaths.value = new Set();
    scanState.value = null;
    hashResults.value = [];
    duplicateData.value = null;
    lastMoves.value = [];
    showNotice("文件队列已清空", "muted");
  }

  function setMode(next: FileMode) {
    if (busy.value) return;
    mode.value = next;
  }

  function applyAction(featureId: string) {
    if (featureId === "batch-rename") setMode("rename");
    else if (featureId === "hash-files") setMode("hash");
    else if (featureId === "duplicate-files") setMode("duplicates");
  }

  async function renameSelected() {
    if (busy.value) return;
    if (renameRuleError.value) {
      showNotice(`${renameRuleError.value}，请先修正查找规则`, "err");
      return;
    }
    if (!selectedCount.value) {
      showNotice("请先选择要重命名的文件", "err");
      return;
    }
    if (conflictCount.value) {
      showNotice(`有 ${conflictCount.value} 个命名冲突，请先修正模板`, "err");
      return;
    }
    const actionable = renamePlan.value.filter((item) => !item.unchanged);
    if (!actionable.length) {
      showNotice("新文件名与原文件名相同", "muted");
      return;
    }
    busy.value = true;
    busyLabel.value = "批量重命名";
    try {
      const result = await api.renameFiles(
        actionable.map((item) => ({ path: item.sourcePath, newName: item.newName })),
      );
      const previousSelected = new Set(selectedPaths.value);
      const bySource = new Map(result.moves.map((move) => [move.from, move]));
      files.value = files.value.map((file) => {
        const move = bySource.get(file.path);
        if (!move) return file;
        const name = move.to.split(/[\\/]/).pop() ?? file.name;
        return {
          ...file,
          path: move.to,
          name,
          extension: fileExtension(name).replace(/^\./, "").toLocaleLowerCase(),
        };
      });
      selectedPaths.value = new Set(
        [...previousSelected].map((path) => bySource.get(path)?.to ?? path),
      );
      lastMoves.value = result.moves;
      invalidateResults();
      showNotice(`已重命名 ${result.moves.length} 个文件`, "ok");
    } catch (error) {
      showNotice(`重命名失败：${messageOf(error)}`, "err", 6000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  async function undoRename() {
    if (busy.value || !lastMoves.value.length) return;
    busy.value = true;
    busyLabel.value = "撤销重命名";
    try {
      const moves = lastMoves.value;
      const previousSelected = new Set(selectedPaths.value);
      const result = await api.undoRename(moves);
      const byCurrent = new Map(moves.map((move) => [move.to, move]));
      files.value = files.value.map((file) => {
        const move = byCurrent.get(file.path);
        if (!move) return file;
        const name = move.from.split(/[\\/]/).pop() ?? file.name;
        return {
          ...file,
          path: move.from,
          name,
          extension: fileExtension(name).replace(/^\./, "").toLocaleLowerCase(),
        };
      });
      selectedPaths.value = new Set(
        [...previousSelected].map((path) => byCurrent.get(path)?.from ?? path),
      );
      lastMoves.value = [];
      invalidateResults();
      showNotice(`已撤销 ${result.restored} 个重命名`, "ok");
    } catch (error) {
      showNotice(`撤销失败：${messageOf(error)}`, "err", 6000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  async function computeHashes() {
    if (busy.value) return;
    if (!selectedCount.value) {
      showNotice("请先选择要计算哈希的文件", "err");
      return;
    }
    busy.value = true;
    busyLabel.value = "计算哈希";
    hashResults.value = [];
    try {
      const response = await api.hashFiles(
        selectedFiles.value.map((file) => file.path),
        hashAlgorithm.value,
      );
      hashResults.value = response.results;
      const failed = response.results.filter((item) => !item.ok).length;
      showNotice(
        failed
          ? `哈希完成：${response.results.length - failed} 成功，${failed} 失败`
          : `已计算 ${response.results.length} 个文件的哈希`,
        failed ? "err" : "ok",
      );
    } catch (error) {
      showNotice(`计算哈希失败：${messageOf(error)}`, "err", 5000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  async function copyHashes() {
    if (!hashResults.value.length) return;
    const text = hashResults.value
      .map((item) =>
        item.ok
          ? `${item.hash}  ${item.path}`
          : `ERROR: ${item.error ?? "unknown"}  ${item.path}`,
      )
      .join("\n");
    try {
      await api.copyText(text);
      showNotice("哈希结果已复制", "ok");
    } catch (error) {
      showNotice(`复制失败：${messageOf(error)}`, "err");
    }
  }

  async function scanDuplicates() {
    if (busy.value) return;
    const paths = roots.value.length ? roots.value : files.value.map((file) => file.path);
    if (!paths.length) {
      showNotice("请先选择文件夹或文件", "err");
      return;
    }
    busy.value = true;
    busyLabel.value = "查找重复文件";
    duplicateData.value = null;
    try {
      const response = await api.findDuplicates({
        paths,
        recursive: recursive.value,
        extensions: parseExtensions(extensionFilter.value),
      });
      duplicateData.value = response;
      showNotice(
        response.groups.length
          ? `发现 ${response.groups.length} 组重复文件`
          : `未发现重复文件，已扫描 ${response.scanned} 个`,
        response.groups.length ? "ok" : "muted",
        4600,
      );
    } catch (error) {
      showNotice(`重复文件扫描失败：${messageOf(error)}`, "err", 6000);
    } finally {
      busy.value = false;
      busyLabel.value = "";
    }
  }

  async function reveal(path: string) {
    try {
      await api.revealPath(path);
    } catch (error) {
      showNotice(`无法定位文件：${messageOf(error)}`, "err");
    }
  }

  async function copyText(text: string, label = "已复制") {
    try {
      await api.copyText(text);
      showNotice(label, "ok");
    } catch (error) {
      showNotice(`复制失败：${messageOf(error)}`, "err");
    }
  }

  function resetRenameSettings() {
    Object.assign(renameSettings, DEFAULT_RENAME);
    showNotice("已恢复默认命名规则", "muted");
  }

  return {
    mode,
    files,
    roots,
    selectedPaths,
    recursive,
    extensionFilter,
    busy,
    busyLabel,
    scanState,
    notice,
    showNotice,
    noticeTone,
    renameSettings,
    renamePlan,
    conflictCount,
    dirtyRenameCount,
    lastMoves,
    hashAlgorithm,
    hashResults,
    hashErrorCount,
    duplicateData,
    selectedFiles,
    selectedCount,
    selectedTotalSize,
    allSelected,
    renameRuleError,
    addFiles,
    addFolder,
    rescan,
    toggle,
    selectAll,
    removeSelected,
    clearAll,
    setMode,
    applyAction,
    renameSelected,
    undoRename,
    computeHashes,
    copyHashes,
    scanDuplicates,
    reveal,
    copyText,
    resetRenameSettings,
    fileStem,
  };
}
