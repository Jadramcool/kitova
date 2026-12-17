<script setup lang="ts">
import { watch } from "vue";
import { EditorContent, useEditor } from "@tiptap/vue-3";
import Placeholder from "@tiptap/extension-placeholder";
import { createTiptapMarkdownExtensions, safeTiptapUrl } from "../../lib/tiptapMarkdown";

const props = defineProps<{ modelValue: string }>();
const emit = defineEmits<{
  "update:modelValue": [value: string];
  "image-files": [files: File[]];
}>();

let syncing = false;
let lastEmittedMarkdown: string | null = null;

const editor = useEditor({
  content: props.modelValue,
  contentType: "markdown",
  extensions: [
    ...createTiptapMarkdownExtensions(),
    Placeholder.configure({
      placeholder: "直接输入 Markdown，输入 #、-、>、```、**粗体** 会即时转换…",
    }),
  ],
  editorProps: {
    attributes: {
      class: "markdown-prose",
      spellcheck: "true",
    },
    handlePaste: (_view, event) => {
      const files = Array.from(event.clipboardData?.items ?? [])
        .filter((item) => item.kind === "file" && item.type.startsWith("image/"))
        .map((item) => item.getAsFile())
        .filter((file): file is File => Boolean(file));
      if (!files.length) return false;
      emit("image-files", files);
      return true;
    },
    handleDrop: (_view, event) => {
      const files = Array.from(event.dataTransfer?.files ?? []).filter((file) =>
        file.type.startsWith("image/"),
      );
      if (!files.length) return false;
      event.stopPropagation();
      emit("image-files", files);
      return true;
    },
  },
  onCreate: ({ editor: created }) => {
    if (props.modelValue !== created.getMarkdown()) {
      syncing = true;
      created.commands.setContent(props.modelValue, {
        contentType: "markdown",
        emitUpdate: false,
      });
      syncing = false;
    }
  },
  onUpdate: ({ editor: current }) => {
    if (syncing) return;
    const md = current.getMarkdown();
    lastEmittedMarkdown = md;
    emit("update:modelValue", md);
  },
});

watch(
  () => props.modelValue,
  (value) => {
    if (value === lastEmittedMarkdown) return;
    if (!editor.value) return;
    const current = editor.value.getMarkdown();
    if (value === current) return;
    syncing = true;
    editor.value.commands.setContent(value, {
      contentType: "markdown",
      emitUpdate: false,
    });
    syncing = false;
  },
);

function setLink() {
  const current = editor.value;
  if (!current) return;
  const previous = String(current.getAttributes("link").href ?? "");
  const input = window.prompt("链接地址（留空移除链接）", previous || "https://");
  if (input === null) return;
  const href = input.trim();
  if (!href) {
    current.chain().focus().extendMarkRange("link").unsetLink().run();
    return;
  }
  const normalized = /^[a-z][a-z\d+.-]*:/i.test(href) ? href : `https://${href}`;
  if (!safeTiptapUrl(normalized, () => true)) {
    window.alert("该链接协议不安全，已阻止");
    return;
  }
  current.chain().focus().extendMarkRange("link").setLink({ href: normalized }).run();
}

function focus() {
  editor.value?.commands.focus("end");
}

defineExpose({ focus });
</script>

<template>
  <div class="wysiwyg-shell">
    <div class="wysiwyg-toolbar" aria-label="即时 Markdown 格式工具">
      <button
        type="button"
        title="二级标题"
        :class="{ active: editor?.isActive('heading', { level: 2 }) }"
        @click="editor?.chain().focus().toggleHeading({ level: 2 }).run()"
      >
        H2
      </button>
      <button
        type="button"
        title="粗体"
        :class="{ active: editor?.isActive('bold') }"
        @click="editor?.chain().focus().toggleBold().run()"
      >
        <strong>B</strong>
      </button>
      <button
        type="button"
        title="斜体"
        :class="{ active: editor?.isActive('italic') }"
        @click="editor?.chain().focus().toggleItalic().run()"
      >
        <em>I</em>
      </button>
      <button
        type="button"
        title="行内代码"
        :class="{ active: editor?.isActive('code') }"
        @click="editor?.chain().focus().toggleCode().run()"
      >
        `
      </button>
      <span class="wysiwyg-divider" aria-hidden="true" />
      <button
        type="button"
        title="无序列表"
        :class="{ active: editor?.isActive('bulletList') }"
        @click="editor?.chain().focus().toggleBulletList().run()"
      >
        •
      </button>
      <button
        type="button"
        title="有序列表"
        :class="{ active: editor?.isActive('orderedList') }"
        @click="editor?.chain().focus().toggleOrderedList().run()"
      >
        1.
      </button>
      <button
        type="button"
        title="引用"
        :class="{ active: editor?.isActive('blockquote') }"
        @click="editor?.chain().focus().toggleBlockquote().run()"
      >
        ❝
      </button>
      <button
        type="button"
        title="代码块"
        :class="{ active: editor?.isActive('codeBlock') }"
        @click="editor?.chain().focus().toggleCodeBlock().run()"
      >
        &lt;/&gt;
      </button>
      <button
        type="button"
        title="链接"
        :class="{ active: editor?.isActive('link') }"
        @click="setLink"
      >
        链接
      </button>
      <span class="wysiwyg-spacer" />
      <button type="button" title="撤销" @click="editor?.chain().focus().undo().run()">↶</button>
      <button type="button" title="重做" @click="editor?.chain().focus().redo().run()">↷</button>
    </div>

    <EditorContent :editor="editor" class="wysiwyg-content" />
  </div>
</template>

<style scoped>
.wysiwyg-shell {
  flex: 1 0 300px;
  min-height: 300px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.wysiwyg-toolbar {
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

.wysiwyg-toolbar button {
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

.wysiwyg-toolbar button:hover,
.wysiwyg-toolbar button.active {
  color: var(--kt-accent);
  background: var(--kt-surface);
  border-color: var(--kt-border);
}

.wysiwyg-toolbar button.active {
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.wysiwyg-divider {
  width: 1px;
  height: 16px;
  margin: 0 3px;
  background: var(--kt-border);
}

.wysiwyg-spacer {
  flex: 1;
}

.wysiwyg-content {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.wysiwyg-content :deep(.markdown-prose) {
  min-height: 100%;
  padding: var(--kt-space-3) var(--kt-space-4) var(--kt-space-5);
  color: var(--kt-text);
  outline: none;
  font-size: var(--kt-fs-md);
  line-height: 1.75;
  word-break: break-word;
}

.wysiwyg-content :deep(.markdown-prose > *:first-child) {
  margin-top: 0;
}

.wysiwyg-content :deep(.markdown-prose p) {
  margin: 0 0 0.8em;
}

.wysiwyg-content :deep(.markdown-prose h1),
.wysiwyg-content :deep(.markdown-prose h2),
.wysiwyg-content :deep(.markdown-prose h3) {
  margin: 1em 0 0.45em;
  font-weight: 680;
  line-height: 1.35;
}

.wysiwyg-content :deep(.markdown-prose h1) {
  padding-bottom: 0.3em;
  border-bottom: 1px solid var(--kt-border);
  font-size: 1.75em;
}

.wysiwyg-content :deep(.markdown-prose h2) {
  font-size: 1.4em;
}

.wysiwyg-content :deep(.markdown-prose h3) {
  font-size: 1.18em;
}

.wysiwyg-content :deep(.markdown-prose ul),
.wysiwyg-content :deep(.markdown-prose ol) {
  margin: 0 0 0.8em;
  padding-left: 1.6em;
}

.wysiwyg-content :deep(.markdown-prose blockquote) {
  margin: 0 0 0.8em;
  padding: 0.4em 0.9em;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border-left: 3px solid var(--kt-accent);
}

.wysiwyg-content :deep(.markdown-prose code) {
  padding: 0.12em 0.35em;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: 0.9em;
}

.wysiwyg-content :deep(.markdown-prose pre) {
  margin: 0 0 0.8em;
  padding: 12px 14px;
  overflow: auto;
  color: var(--kt-board-text);
  background: var(--kt-board-bg);
  border: 1px solid var(--kt-board-border);
  border-radius: var(--kt-radius-md);
}

.wysiwyg-content :deep(.markdown-prose pre code) {
  padding: 0;
  color: inherit;
  background: transparent;
  border: 0;
}

.wysiwyg-content :deep(.markdown-prose a) {
  color: var(--kt-accent);
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: text;
}

.wysiwyg-content :deep(.markdown-prose hr) {
  height: 1px;
  margin: 1.2em 0;
  background: var(--kt-border);
  border: 0;
}

.wysiwyg-content :deep(.markdown-prose p.is-editor-empty:first-child::before) {
  content: attr(data-placeholder);
  float: left;
  height: 0;
  color: var(--kt-text-muted);
  pointer-events: none;
}

.wysiwyg-toolbar button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
</style>
