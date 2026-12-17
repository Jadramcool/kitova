<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import SystemToolShell from "./components/system-tools/SystemToolShell.vue";
import { api } from "./api";
import {
  markdownExcerpt,
  prefixMarkdownLines,
  renderMarkdown,
  wrapMarkdownSelection,
} from "./lib/markdown";
import { snapshotQuickNoteStore } from "./lib/quickNote";
import { EMPTY_QUICK_NOTE_STORE, type QuickNote, type QuickNoteStore } from "./types/quickNote";

const win = getCurrentWindow();
const store = ref<QuickNoteStore>(snapshotQuickNoteStore(EMPTY_QUICK_NOTE_STORE));
const search = ref("");
const titleInput = ref<HTMLInputElement | null>(null);
const textarea = ref<HTMLTextAreaElement | null>(null);
const fileInput = ref<HTMLInputElement | null>(null);
const saveState = ref<"idle" | "saving" | "saved" | "error">("idle");
const saveError = ref("");
const dictating = ref(false);
const dictationError = ref("");
const loading = ref(true);
const loadFailed = ref(false);
const loadError = ref("");
const dragActive = ref(false);
type ViewMode = "source" | "split" | "instant";
const viewMode = ref<ViewMode>("split");
const MarkdownWysiwyg = defineAsyncComponent(
  () => import("./components/system-tools/MarkdownWysiwyg.vue"),
);
const wysiwyg = ref<{ focus: () => void } | null>(null);

let saveTimer: number | undefined;
let saveSequence = 0;
let dirtyRevision = 0;
let savedRevision = 0;
let activeSave: Promise<boolean> | undefined;
let previewTimer: number | undefined;
let disposed = false;
let unlistenClose: (() => void) | undefined;
let unlistenFocus: (() => void) | undefined;

const selected = computed<QuickNote | null>(() => {
  const id = store.value.selectedId;
  return store.value.notes.find((note) => note.id === id) ?? store.value.notes[0] ?? null;
});

const filteredNotes = computed(() => {
  const q = search.value.trim().toLocaleLowerCase();
  const notes = [...store.value.notes].sort((a, b) => b.updatedAt - a.updatedAt);
  if (!q) return notes;
  return notes.filter(
    (note) =>
      note.title.toLocaleLowerCase().includes(q) || note.text.toLocaleLowerCase().includes(q),
  );
});

const saveLabel = computed(() => {
  if (saveState.value === "saving") return "保存中…";
  if (saveState.value === "error") return "保存失败";
  if (saveState.value === "saved") return "已保存";
  return "自动保存";
});

const charCount = computed(() => selected.value?.text.length ?? 0);
const imageCount = computed(() => selected.value?.images.length ?? 0);
const previewHtml = ref("");

interface NoteSummary {
  title: string;
  preview: string;
}

const MAX_NOTES = 200;
const MAX_TEXT_BYTES = 200 * 1024;
const MAX_TOTAL_IMAGE_BYTES = 48 * 1024 * 1024;
const utf8Encoder = new TextEncoder();

function utf8Bytes(text: string): number {
  return utf8Encoder.encode(text).length;
}

function totalStoreImageBytes(notes: QuickNote[]): number {
  let total = 0;
  for (const n of notes) {
    for (const img of n.images) total += img.length;
  }
  return total;
}

interface CachedNoteSummary {
  updatedAt: number;
  title: string;
  textLen: number;
  imgCount: number;
  summary: NoteSummary;
}

const noteSummaryCache = new WeakMap<QuickNote, CachedNoteSummary>();

watch(
  [() => selected.value?.id, () => selected.value?.text, viewMode],
  () => {
    window.clearTimeout(previewTimer);
    previewTimer = undefined;
    if (viewMode.value !== "split") return;
    const text = selected.value?.text ?? "";
    previewTimer = window.setTimeout(() => {
      previewTimer = undefined;
      if (!disposed) previewHtml.value = renderMarkdown(text);
    }, 90);
  },
  { immediate: true },
);

function makeId() {
  if (globalThis.crypto?.randomUUID) return globalThis.crypto.randomUUID();
  return `note-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
}

function now() {
  return Date.now();
}

function noteSummary(note: QuickNote): NoteSummary {
  const cached = noteSummaryCache.get(note);
  if (
    cached &&
    cached.updatedAt === note.updatedAt &&
    cached.title === note.title &&
    cached.textLen === note.text.length &&
    cached.imgCount === note.images.length
  ) {
    return cached.summary;
  }

  const explicit = note.title.trim();
  const title = explicit
    ? explicit.slice(0, 42)
    : markdownExcerpt(note.text, 42) ||
      (note.images.length ? `${note.images.length} 张贴图` : "空白速记");
  const excerpt = markdownExcerpt(note.text, 64);
  const preview = excerpt
    ? excerpt
    : note.images.length
      ? "仅包含贴图"
      : note.title.trim()
        ? "仅包含标题"
        : "等待输入";
  const summary = { title, preview };
  noteSummaryCache.set(note, {
    updatedAt: note.updatedAt,
    title: note.title,
    textLen: note.text.length,
    imgCount: note.images.length,
    summary,
  });
  return summary;
}

function noteTitle(note: QuickNote) {
  return noteSummary(note).title;
}

function notePreview(note: QuickNote) {
  return noteSummary(note).preview;
}

function formatTime(value: number) {
  if (!value) return "";
  const date = new Date(value);
  const today = new Date();
  const sameDay =
    date.getFullYear() === today.getFullYear() &&
    date.getMonth() === today.getMonth() &&
    date.getDate() === today.getDate();
  return sameDay
    ? date.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit" })
    : date.toLocaleDateString("zh-CN", { month: "2-digit", day: "2-digit" });
}

function touch(note: QuickNote) {
  if (utf8Bytes(note.text) > MAX_TEXT_BYTES) {
    dictationError.value = "单条速记正文不能超过 200 KB";
  }
  note.updatedAt = now();
  store.value.notes = [note, ...store.value.notes.filter((n) => n.id !== note.id)];
  scheduleSave();
}

function createNote(select = true) {
  if (loadFailed.value || loading.value) return null;
  if (store.value.notes.length >= MAX_NOTES) {
    dictationError.value = `最多保存 ${MAX_NOTES} 条速记，请先清理旧速记`;
    return null;
  }
  const time = now();
  const note: QuickNote = {
    id: makeId(),
    format: "markdown",
    title: "",
    text: "",
    images: [],
    createdAt: time,
    updatedAt: time,
  };
  store.value.notes.unshift(note);
  if (select) {
    store.value.selectedId = note.id;
    scheduleSave();
    nextTick(() => titleInput.value?.focus());
  }
  return note;
}

function selectNote(note: QuickNote) {
  if (store.value.selectedId === note.id) return;
  store.value.selectedId = note.id;
  scheduleSave();
  focusEditor();
}

function onTitleInput() {
  const note = selected.value;
  if (!note) return;
  touch(note);
}

function onTextInput() {
  const note = selected.value;
  if (!note) return;
  touch(note);
}

function removeNote(note: QuickNote) {
  if (store.value.notes.length > 1) {
    const ok = window.confirm(`删除「${noteTitle(note)}」？此操作无法撤销。`);
    if (!ok) return;
  }
  store.value.notes = store.value.notes.filter((n) => n.id !== note.id);
  if (!store.value.notes.length) {
    createNote();
  } else if (store.value.selectedId === note.id) {
    store.value.selectedId = store.value.notes[0].id;
  }
  scheduleSave();
  nextTick(() => focusEditor());
}

function removeImage(index: number) {
  const note = selected.value;
  if (!note) return;
  note.images.splice(index, 1);
  touch(note);
}

function insertDictation(text: string) {
  const note = selected.value;
  if (!note) return;
  const area = textarea.value;
  const start = area?.selectionStart ?? note.text.length;
  const end = area?.selectionEnd ?? note.text.length;
  const prefix = note.text.slice(0, start);
  const suffix = note.text.slice(end);
  const spacer = prefix && !/\s$/.test(prefix) ? " " : "";
  note.text = `${prefix}${spacer}${text}${suffix}`;
  touch(note);
  nextTick(() => {
    const pos = prefix.length + spacer.length + text.length;
    area?.focus();
    area?.setSelectionRange(pos, pos);
  });
}

async function startDictation() {
  if (dictating.value) return;
  dictating.value = true;
  dictationError.value = "";
  try {
    const text = await api.quickNoteDictate();
    if (disposed) return;
    insertDictation(text.trim());
  } catch (error) {
    if (!disposed) dictationError.value = String(error);
  } finally {
    if (!disposed) dictating.value = false;
  }
}

function readImage(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    if (!file.type.startsWith("image/")) {
      reject(new Error("只能添加图片文件"));
      return;
    }
    if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) {
      reject(new Error("仅支持 PNG / JPEG / WebP / GIF"));
      return;
    }
    if (file.size > 8 * 1024 * 1024) {
      reject(new Error("单张贴图不能超过 8 MB"));
      return;
    }
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("读取图片失败"));
    reader.readAsDataURL(file);
  });
}

const pendingImageReads = new Set<Promise<void>>();

async function addFiles(files: FileList | File[] | null | undefined) {
  const note = selected.value;
  if (!note || !files?.length) return;
  const noteId = note.id;
  const images = Array.from(files).filter((file) => file.type.startsWith("image/"));
  if (!images.length) return;
  const task = (async () => {
    try {
      const remaining = Math.max(0, 12 - note.images.length);
      if (!remaining) throw new Error("单条速记最多附加 12 张贴图");
      const added = await Promise.all(images.slice(0, remaining).map(readImage));
      if (disposed) return;
      const target = store.value.notes.find((n) => n.id === noteId);
      if (!target) return;
      if (target.images.length + added.length > 12) {
        throw new Error("单条速记最多附加 12 张贴图");
      }
      const addedBytes = added.reduce((sum, item) => sum + item.length, 0);
      if (totalStoreImageBytes(store.value.notes) + addedBytes > MAX_TOTAL_IMAGE_BYTES) {
        throw new Error("全部贴图总大小超过 48 MB 上限");
      }
      target.images.push(...added);
      touch(target);
    } catch (error) {
      if (!disposed) {
        dictationError.value = error instanceof Error ? error.message : String(error);
      }
    }
  })();
  pendingImageReads.add(task);
  try {
    await task;
  } finally {
    pendingImageReads.delete(task);
  }
}

function onPaste(event: ClipboardEvent) {
  const files = Array.from(event.clipboardData?.items ?? [])
    .filter((item) => item.kind === "file" && item.type.startsWith("image/"))
    .map((item) => item.getAsFile())
    .filter((file): file is File => Boolean(file));
  if (!files.length) return;
  event.preventDefault();
  void addFiles(files);
}

function onDrop(event: DragEvent) {
  dragActive.value = false;
  const files = Array.from(event.dataTransfer?.files ?? []).filter((file) =>
    file.type.startsWith("image/"),
  );
  if (!files.length) return;
  event.preventDefault();
  void addFiles(files);
}

function onFilePick(event: Event) {
  const input = event.target as HTMLInputElement;
  void addFiles(input.files);
  input.value = "";
}

function scheduleSave() {
  dirtyRevision += 1;
  saveState.value = "saving";
  saveError.value = "";
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => void saveNow(), 350);
}

async function drainSave(): Promise<boolean> {
  while (savedRevision < dirtyRevision) {
    const revision = dirtyRevision;
    const seq = ++saveSequence;
    saveState.value = "saving";
    try {
      const snapshot = snapshotQuickNoteStore(store.value);
      const res = await api.quickNoteSave(snapshot);
      if (res?.noteImages) {
        for (const snapNote of snapshot.notes) {
          const nextImages = res.noteImages[snapNote.id];
          if (!nextImages || nextImages.length !== snapNote.images.length) continue;
          const liveNote = store.value.notes.find((n) => n.id === snapNote.id);
          if (!liveNote) continue;
          for (let i = 0; i < snapNote.images.length; i += 1) {
            const oldSrc = snapNote.images[i];
            const newSrc = nextImages[i];
            if (!oldSrc || !newSrc || oldSrc === newSrc || !oldSrc.startsWith("data:image/")) {
              continue;
            }
            const liveIndex = liveNote.images.indexOf(oldSrc);
            if (liveIndex !== -1) {
              liveNote.images[liveIndex] = newSrc;
            }
          }
        }
      }
      savedRevision = Math.max(savedRevision, revision);
    } catch (error) {
      if (seq === saveSequence && revision === dirtyRevision) {
        saveState.value = "error";
        saveError.value = String(error);
      }
      return false;
    }
  }
  if (!disposed) {
    saveState.value = "saved";
    saveError.value = "";
  }
  return true;
}

async function saveNow(): Promise<boolean> {
  window.clearTimeout(saveTimer);
  saveTimer = undefined;
  if (loadFailed.value) return false;
  if (savedRevision >= dirtyRevision) return true;

  if (activeSave) {
    return activeSave.then((succeeded) => {
      if (!succeeded) return false;
      if (savedRevision >= dirtyRevision) return true;
      return saveNow();
    });
  }

  const task = drainSave();
  const tracked = task.finally(() => {
    if (activeSave === tracked) activeSave = undefined;
  });
  activeSave = tracked;
  return tracked;
}

function hasPendingSave() {
  return saveTimer !== undefined || activeSave !== undefined || savedRevision < dirtyRevision;
}

async function loadQuickNotes() {
  loading.value = true;
  loadFailed.value = false;
  loadError.value = "";
  try {
    const loaded = await api.quickNoteLoad();
    if (disposed) return;
    loading.value = false;
    store.value = loaded;
    saveState.value = "idle";
    saveError.value = "";
    if (!store.value.notes.length) {
      createNote();
      await saveNow();
    } else if (!store.value.selectedId) {
      store.value.selectedId = store.value.notes[0].id;
    }
    focusEditor();
  } catch (error) {
    if (disposed) return;
    loadFailed.value = true;
    loadError.value = String(error);
    saveState.value = "error";
    saveError.value = loadError.value;
  } finally {
    if (!disposed) loading.value = false;
  }
}

async function retryLoad() {
  if (loading.value) return;
  await loadQuickNotes();
}

async function onCloseRequested(event: { preventDefault: () => void }) {
  if (!pendingImageReads.size && !hasPendingSave()) return;
  event.preventDefault();
  if (pendingImageReads.size) {
    await Promise.allSettled(Array.from(pendingImageReads));
  }
  const saved = await saveNow();
  if (saved && !disposed) {
    await win.destroy();
    return;
  }
  if (!disposed && window.confirm("速记保存失败，是否放弃未保存更改并关闭窗口？")) {
    await win.destroy();
  }
}

function requestClose() {
  void win.close();
}

function focusEditor() {
  nextTick(() => {
    if (selected.value && !selected.value.title.trim()) titleInput.value?.focus();
    else textarea.value?.focus();
  });
}

function focusBody() {
  nextTick(() => {
    if (viewMode.value === "instant") wysiwyg.value?.focus();
    else textarea.value?.focus();
  });
}

function applyMarkdownEdit(edit: ReturnType<typeof wrapMarkdownSelection>) {
  const note = selected.value;
  if (!note) return;
  note.text = edit.value;
  touch(note);
  nextTick(() => {
    const area = textarea.value;
    if (!area) return;
    area.focus();
    area.setSelectionRange(edit.selectionStart, edit.selectionEnd);
  });
}

function formatInline(prefix: string, suffix: string, placeholder: string) {
  const note = selected.value;
  if (!note) return;
  const area = textarea.value;
  applyMarkdownEdit(
    wrapMarkdownSelection(
      note.text,
      area?.selectionStart ?? note.text.length,
      area?.selectionEnd ?? note.text.length,
      prefix,
      suffix,
      placeholder,
    ),
  );
}

function formatLines(prefix: string, placeholder: string) {
  const note = selected.value;
  if (!note) return;
  const area = textarea.value;
  applyMarkdownEdit(
    prefixMarkdownLines(
      note.text,
      area?.selectionStart ?? note.text.length,
      area?.selectionEnd ?? note.text.length,
      prefix,
      placeholder,
    ),
  );
}

function onPreviewClick(event: MouseEvent) {
  const anchor = (event.target as HTMLElement | null)?.closest("a");
  if (anchor) event.preventDefault();
}

function switchView(mode: ViewMode) {
  viewMode.value = mode;
  focusBody();
}

function onInstantInput(value: string) {
  const note = selected.value;
  if (!note) return;
  note.text = value;
  touch(note);
}

function handleShortcut(event: KeyboardEvent) {
  if (event.ctrlKey && !event.altKey && ["1", "2", "3"].includes(event.key)) {
    event.preventDefault();
    switchView((["source", "split", "instant"] as const)[Number(event.key) - 1]);
    return;
  }
  if (event.ctrlKey && !event.shiftKey && event.key.toLowerCase() === "n") {
    event.preventDefault();
    createNote();
    return;
  }
  if (event.ctrlKey && event.key === "Enter") {
    event.preventDefault();
    requestClose();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    requestClose();
  }
}

onMounted(async () => {
  window.addEventListener("keydown", handleShortcut);
  try {
    const stopClose = await win.onCloseRequested(onCloseRequested);
    if (disposed) {
      stopClose();
      return;
    }
    unlistenClose = stopClose;
  } catch (error) {
    if (!disposed) {
      saveState.value = "error";
      saveError.value = String(error);
    }
  }

  try {
    const stopFocus = await win.onFocusChanged(({ payload }) => {
      if (!disposed && payload && !loading.value && !loadFailed.value) focusEditor();
    });
    if (disposed) {
      stopFocus();
      return;
    }
    unlistenFocus = stopFocus;
  } catch (error) {
    if (!disposed) {
      saveState.value = "error";
      saveError.value = String(error);
    }
  }

  if (!disposed) await loadQuickNotes();
});

onBeforeUnmount(() => {
  disposed = true;
  window.clearTimeout(saveTimer);
  window.clearTimeout(previewTimer);
  window.removeEventListener("keydown", handleShortcut);
  unlistenClose?.();
  unlistenFocus?.();
  if (hasPendingSave()) void saveNow();
});
</script>

<template>
  <SystemToolShell
    title="速记"
    subtitle="挥手即来，Ctrl+Alt+N 切换"
    icon="&#xe70b;"
    plugin-id="system"
    feature-id="quick-note"
  >
    <template #head-extra>
      <span class="head-state" :class="saveState" :title="saveError || saveLabel">
        <span class="head-dot" aria-hidden="true" />
        {{ saveLabel }}
      </span>
    </template>

    <div class="workspace">
      <aside class="notes-pane">
        <div class="notes-head">
          <label class="search">
            <input v-model="search" class="input" type="search" placeholder="搜索速记" />
          </label>
          <button
            class="btn icon new-note"
            type="button"
            title="新建速记 (Ctrl+N)"
            :disabled="loading || loadFailed"
            @click="createNote()"
          >
            +
          </button>
        </div>

        <div v-if="loading" class="pane-empty">正在载入…</div>
        <div v-else-if="loadFailed" class="pane-error" role="alert">
          <strong>速记加载失败</strong>
          <p>{{ loadError }}</p>
          <button class="btn sm" type="button" @click="retryLoad">重试加载</button>
        </div>
        <div v-else-if="!filteredNotes.length" class="pane-empty">没有匹配的速记</div>
        <div v-else class="note-list" role="listbox" aria-label="速记列表">
          <button
            v-for="note in filteredNotes"
            :key="note.id"
            class="note-row"
            :class="{ active: note.id === selected?.id }"
            type="button"
            role="option"
            :aria-selected="note.id === selected?.id"
            @click="selectNote(note)"
          >
            <span class="note-row-main">
              <span class="note-row-title">{{ noteTitle(note) }}</span>
              <span class="note-row-preview">{{ notePreview(note) }}</span>
            </span>
            <span class="note-row-meta">
              <span>{{ formatTime(note.updatedAt) }}</span>
              <span
                v-if="note.images.length"
                class="img-count"
                :title="`${note.images.length} 张贴图`"
              >
                <span aria-hidden="true">▧</span>{{ note.images.length }}
              </span>
            </span>
          </button>
        </div>
      </aside>

      <section v-if="selected" class="editor-pane" :class="{ 'drag-active': dragActive }">
        <header class="editor-head">
          <div class="editor-meta">
            <strong>速记内容</strong>
            <span
              >{{ charCount }} 字 · {{ imageCount }} 图 · {{ formatTime(selected.updatedAt) }}</span
            >
          </div>
          <div class="view-toggle" role="tablist" aria-label="速记正文视图">
            <button
              type="button"
              role="tab"
              title="只看 Markdown 源码"
              :class="{ active: viewMode === 'source' }"
              :aria-selected="viewMode === 'source'"
              @click="switchView('source')"
            >
              源码
            </button>
            <button
              type="button"
              role="tab"
              title="源码与实时渲染并排"
              :class="{ active: viewMode === 'split' }"
              :aria-selected="viewMode === 'split'"
              @click="switchView('split')"
            >
              分栏
            </button>
            <button
              type="button"
              role="tab"
              title="类似 Typora 的单区域即时渲染"
              :class="{ active: viewMode === 'instant' }"
              :aria-selected="viewMode === 'instant'"
              @click="switchView('instant')"
            >
              即时
            </button>
          </div>
          <div class="editor-actions">
            <button
              class="btn ghost sm"
              type="button"
              :disabled="dictating"
              :title="dictating ? '正在聆听…' : 'Windows 本机语音输入（15 秒）'"
              @click="startDictation"
            >
              <span class="icon-font" aria-hidden="true">&#xe720;</span>
              {{ dictating ? "聆听中…" : "语音输入" }}
            </button>
            <button class="btn ghost sm" type="button" @click="fileInput?.click()">
              <span class="icon-font" aria-hidden="true">&#xe91b;</span>
              添加贴图
            </button>
            <button
              class="btn ghost sm danger-hover"
              type="button"
              title="删除当前速记"
              @click="removeNote(selected)"
            >
              删除
            </button>
            <input
              ref="fileInput"
              class="file-input"
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif"
              multiple
              @change="onFilePick"
            />
          </div>
        </header>

        <div
          class="editor-scroll"
          @dragenter.prevent="dragActive = true"
          @dragover.prevent="dragActive = true"
          @dragleave.self="dragActive = false"
          @drop="onDrop"
        >
          <div class="title-row">
            <input
              ref="titleInput"
              v-model="selected.title"
              class="title-input"
              type="text"
              maxlength="120"
              placeholder="速记标题"
              aria-label="速记标题"
              @input="onTitleInput"
              @keydown.enter.prevent="focusBody"
            />
            <span class="title-count">{{ selected.title.length }}/120</span>
          </div>
          <div
            v-if="viewMode !== 'instant'"
            class="markdown-toolbar"
            aria-label="Markdown 格式工具"
          >
            <button
              type="button"
              title="二级标题"
              aria-label="二级标题"
              @click="formatLines('## ', '标题')"
            >
              H2
            </button>
            <button
              type="button"
              title="粗体"
              aria-label="粗体"
              @click="formatInline('**', '**', '粗体')"
            >
              <strong>B</strong>
            </button>
            <button
              type="button"
              title="斜体"
              aria-label="斜体"
              @click="formatInline('*', '*', '斜体')"
            >
              <em>I</em>
            </button>
            <button
              type="button"
              title="行内代码"
              aria-label="行内代码"
              @click="formatInline('`', '`', '代码')"
            >
              `
            </button>
            <span class="md-divider" aria-hidden="true" />
            <button
              type="button"
              title="无序列表"
              aria-label="无序列表"
              @click="formatLines('- ', '列表')"
            >
              •
            </button>
            <button
              type="button"
              title="有序列表"
              aria-label="有序列表"
              @click="formatLines('1. ', '列表项')"
            >
              1.
            </button>
            <button
              type="button"
              title="引用"
              aria-label="引用"
              @click="formatLines('> ', '引用内容')"
            >
              ❝
            </button>
            <button
              type="button"
              title="代码块"
              aria-label="代码块"
              @click="formatInline('\n```\n', '\n```\n', '代码')"
            >
              &lt;/&gt;
            </button>
            <button
              type="button"
              title="链接"
              aria-label="链接"
              @click="formatInline('[', '](https://)', '链接文字')"
            >
              链接
            </button>
          </div>
          <div v-if="viewMode === 'split'" class="markdown-split">
            <textarea
              ref="textarea"
              v-model="selected.text"
              class="editor split-editor"
              spellcheck="true"
              placeholder="输入 Markdown，右侧实时渲染…"
              aria-label="Markdown 源码"
              @input="onTextInput"
              @paste="onPaste"
            />
            <div
              class="markdown-preview split-preview"
              aria-label="实时 Markdown 预览"
              @click="onPreviewClick"
            >
              <div v-if="!selected.text.trim()" class="preview-empty">
                正文为空，在左侧开始输入 Markdown。
              </div>
              <div v-else v-html="previewHtml" />
            </div>
          </div>
          <textarea
            v-else-if="viewMode === 'source'"
            ref="textarea"
            v-model="selected.text"
            class="editor"
            spellcheck="true"
            placeholder="写 Markdown 正文…&#10;&#10;可直接 Ctrl+V 粘贴截图，或把图片拖进来。"
            aria-label="Markdown 源码"
            @input="onTextInput"
            @paste="onPaste"
          />
          <MarkdownWysiwyg
            v-else
            :key="selected.id"
            ref="wysiwyg"
            :model-value="selected.text"
            @image-files="addFiles"
            @update:model-value="onInstantInput"
          />

          <div v-if="selected.images.length" class="attachments" aria-label="贴图附件">
            <figure
              v-for="(image, index) in selected.images"
              :key="`${selected.id}-${index}`"
              class="attachment"
            >
              <img :src="image" alt="贴图" />
              <button
                type="button"
                title="移除贴图"
                aria-label="移除贴图"
                @click="removeImage(index)"
              >
                ×
              </button>
            </figure>
          </div>

          <div v-if="dragActive" class="drop-overlay" aria-hidden="true">松开以添加贴图</div>
        </div>

        <p v-if="dictationError || saveError" class="error-line" role="status">
          {{ dictationError || saveError }}
        </p>
      </section>
    </div>

    <template #footer>
      <span class="item"><span class="kbd">Ctrl N</span> 新建</span>
      <span class="item"><span class="kbd">Ctrl 1/2/3</span> 源码 / 分栏 / 即时</span>
      <span class="item"><span class="kbd">Ctrl Enter</span> 保存并收起</span>
      <span class="item"><span class="kbd">Esc</span> 收起</span>
      <span class="footer-spacer" />
      <span>语音识别在本机完成</span>
    </template>
  </SystemToolShell>
</template>

<style scoped>
.head-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.head-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--kt-text-muted);
}

.head-state.saving .head-dot {
  background: var(--kt-running);
}

.head-state.saved .head-dot {
  background: var(--kt-success);
}

.head-state.error {
  color: var(--kt-danger);
}

.head-state.error .head-dot {
  background: var(--kt-danger);
}

.workspace {
  height: 100%;
  min-height: 0;
  display: grid;
  grid-template-columns: 226px minmax(0, 1fr);
}

.notes-pane {
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-surface-2);
  border-right: 1px solid var(--kt-border);
}

.notes-head {
  flex: 0 0 auto;
  display: flex;
  gap: var(--kt-space-2);
  padding: var(--kt-space-3);
  border-bottom: 1px solid var(--kt-border);
}

.notes-head .search {
  flex: 1;
  min-width: 0;
}

.notes-head .input {
  width: 100%;
  height: 32px;
}

.new-note {
  width: 32px;
  height: 32px;
  padding: 0;
  font-size: 18px;
  font-weight: 300;
  line-height: 1;
}

.note-list {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--kt-space-2);
}

.note-row {
  width: 100%;
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  padding: 9px 10px;
  color: var(--kt-text);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}

.note-row:hover {
  background: var(--kt-surface-hover);
}

.note-row.active {
  background: var(--kt-surface);
  border-color: var(--kt-border);
  box-shadow: var(--kt-shadow-card);
}

.note-row-main {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.note-row-title,
.note-row-preview {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-row-title {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.note-row-preview {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.note-row-meta {
  flex: 0 0 auto;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 2px;
  color: var(--kt-text-muted);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

.img-count {
  display: inline-flex;
  align-items: center;
  gap: 2px;
}

.pane-empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.pane-error {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-4);
  color: var(--kt-danger);
  text-align: center;
}

.pane-error p {
  max-width: 100%;
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.editor-pane {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  position: relative;
  background: var(--kt-surface);
}

.editor-head {
  min-height: 50px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-2) var(--kt-space-3) var(--kt-space-2) var(--kt-space-4);
  border-bottom: 1px solid var(--kt-border);
}

.editor-meta {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
}

.editor-meta strong {
  overflow: hidden;
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.editor-meta span {
  color: var(--kt-text-muted);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

.view-toggle {
  flex: 0 0 auto;
  display: inline-flex;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.view-toggle button {
  height: 24px;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.view-toggle button:hover {
  color: var(--kt-text);
}

.view-toggle button.active {
  color: var(--kt-text);
  background: var(--kt-surface);
  box-shadow: var(--kt-shadow-card);
  font-weight: 600;
}

.editor-actions {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: var(--kt-space-1);
}

.btn.sm {
  padding: 5px 8px;
}

.icon-font {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-fs-sm);
}

.danger-hover:hover:not(:disabled) {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-color: var(--kt-danger);
}

.file-input {
  display: none;
}

.editor-scroll {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  position: relative;
  overflow: auto;
  padding: 0;
}

.title-row {
  flex: 0 0 auto;
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
  padding: var(--kt-space-4) var(--kt-space-4) var(--kt-space-2);
  border-bottom: 1px solid var(--kt-border);
}

.title-row:focus-within {
  border-bottom-color: var(--kt-accent);
}

.title-input {
  min-width: 0;
  flex: 1;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: none;
  font: 650 20px/1.35 var(--kt-font);
  letter-spacing: -0.01em;
}

.title-input::placeholder {
  color: var(--kt-text-muted);
  font-weight: 500;
}

.title-count {
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

.markdown-toolbar {
  flex: 0 0 auto;
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 3px var(--kt-space-4);
  overflow-x: auto;
  background: var(--kt-surface-2);
  border-bottom: 1px solid var(--kt-border);
}

.markdown-toolbar button {
  flex: 0 0 auto;
  min-width: 26px;
  height: 26px;
  padding: 0 6px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.markdown-toolbar button:hover {
  color: var(--kt-accent);
  background: var(--kt-surface);
  border-color: var(--kt-border);
}

.md-divider {
  width: 1px;
  height: 16px;
  margin: 0 3px;
  background: var(--kt-border);
}

.editor {
  width: 100%;
  min-height: 260px;
  flex: 1 0 260px;
  resize: none;
  padding: var(--kt-space-3) var(--kt-space-4);
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: none;
  font: 15px/1.75 var(--kt-font);
  tab-size: 2;
}

.editor::placeholder {
  color: var(--kt-text-muted);
}

.markdown-split {
  flex: 1 0 300px;
  min-height: 300px;
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  overflow: hidden;
}

.split-editor {
  min-height: 0;
  height: 100%;
  flex: none;
  overflow: auto;
  border-right: 1px solid var(--kt-border);
}

.split-preview {
  min-height: 0;
  height: 100%;
  flex: none;
  overflow: auto;
}

.markdown-preview {
  flex: 1 0 260px;
  min-height: 260px;
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-5);
  overflow: auto;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  line-height: 1.75;
  word-break: break-word;
}

.markdown-preview :deep(h1),
.markdown-preview :deep(h2),
.markdown-preview :deep(h3),
.markdown-preview :deep(h4),
.markdown-preview :deep(h5),
.markdown-preview :deep(h6) {
  margin: 1.1em 0 0.45em;
  font-weight: 680;
  line-height: 1.35;
}

.markdown-preview :deep(h1) {
  font-size: 1.75em;
  border-bottom: 1px solid var(--kt-border);
  padding-bottom: 0.3em;
}

.markdown-preview :deep(h2) {
  font-size: 1.4em;
}

.markdown-preview :deep(h3) {
  font-size: 1.18em;
}

.markdown-preview :deep(p),
.markdown-preview :deep(ul),
.markdown-preview :deep(ol),
.markdown-preview :deep(blockquote),
.markdown-preview :deep(pre),
.markdown-preview :deep(table) {
  margin: 0 0 0.9em;
}

.markdown-preview :deep(ul),
.markdown-preview :deep(ol) {
  padding-left: 1.6em;
}

.markdown-preview :deep(blockquote) {
  padding: 0.4em 0.9em;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border-left: 3px solid var(--kt-accent);
}

.markdown-preview :deep(code) {
  padding: 0.12em 0.35em;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: 0.9em;
}

.markdown-preview :deep(pre) {
  padding: 12px 14px;
  overflow: auto;
  color: var(--kt-board-text);
  background: var(--kt-board-bg);
  border: 1px solid var(--kt-board-border);
  border-radius: var(--kt-radius-md);
}

.markdown-preview :deep(pre code) {
  padding: 0;
  color: inherit;
  background: transparent;
  border: 0;
}

.markdown-preview :deep(table) {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--kt-fs-sm);
}

.markdown-preview :deep(th),
.markdown-preview :deep(td) {
  padding: 6px 8px;
  border: 1px solid var(--kt-border);
  text-align: left;
}

.markdown-preview :deep(th) {
  background: var(--kt-surface-2);
}

.markdown-preview :deep(hr) {
  height: 1px;
  margin: 1.2em 0;
  background: var(--kt-border);
  border: 0;
}

.markdown-preview :deep(a) {
  color: var(--kt-accent);
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: text;
}

.markdown-preview :deep(.md-image-placeholder) {
  display: inline-flex;
  align-items: center;
  min-height: 24px;
  padding: 0 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px dashed var(--kt-border-strong);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.preview-empty {
  display: grid;
  place-items: center;
  min-height: 220px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.attachments {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  gap: var(--kt-space-2);
  margin: 0 var(--kt-space-4) var(--kt-space-4);
}

.attachment {
  position: relative;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.attachment img {
  display: block;
  width: 100%;
  height: 120px;
  object-fit: cover;
}

.attachment button {
  position: absolute;
  top: 6px;
  right: 6px;
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
  color: #fff;
  background: rgba(10, 12, 14, 0.72);
  border: 0;
  border-radius: 50%;
  cursor: pointer;
  font-size: 16px;
  line-height: 1;
}

.attachment button:hover {
  background: var(--kt-danger);
}

.drop-overlay {
  position: absolute;
  inset: 12px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: color-mix(in srgb, var(--kt-accent-soft) 86%, transparent);
  border: 2px dashed var(--kt-accent);
  border-radius: var(--kt-radius-lg);
  font-size: var(--kt-fs-lg);
  font-weight: 600;
  pointer-events: none;
}

.error-line {
  flex: 0 0 auto;
  margin: 0;
  padding: 6px var(--kt-space-4);
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.footer-spacer {
  flex: 1;
}

.item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
}

.note-row:focus-visible,
.new-note:focus-visible,
.view-toggle button:focus-visible,
.markdown-toolbar button:focus-visible,
.editor-actions button:focus-visible,
.attachment button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

@media (max-width: 720px) {
  .workspace {
    grid-template-columns: 190px minmax(0, 1fr);
  }

  .editor-actions .btn {
    width: 32px;
    padding-inline: 0;
    font-size: 0;
  }

  .editor-actions .icon-font {
    font-size: var(--kt-fs-md);
  }

  .editor-actions .danger-hover {
    display: none;
  }

  .markdown-split {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(180px, 1fr) minmax(180px, 1fr);
  }

  .split-editor {
    border-right: 0;
    border-bottom: 1px solid var(--kt-border);
  }
}
</style>
