<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  shallowRef,
  useTemplateRef,
} from "vue";
import {
  appendJsonPath,
  isJsonContainer,
  jsonContainerSummary,
} from "../../lib/networkFormatting";

const MAX_VISIBLE_NODES = 200;
const MAX_VISIBLE_DEPTH = 12;

interface JsonTreeRow {
  path: string;
  displayPath: string;
  label: string;
  depth: number;
  nodeValue: unknown;
  expandable: boolean;
  expanded: boolean;
  summary: string;
  valueText: string;
  tone: string;
  notice: string;
}

interface ContextMenuState {
  x: number;
  y: number;
  row: JsonTreeRow;
}

const props = defineProps<{
  value: unknown;
  expandedPaths: ReadonlySet<string>;
}>();

const emit = defineEmits<{
  toggle: [path: string];
  expandSubtree: [path: string];
  collapseSubtree: [path: string];
  copyText: [text: string, label: string];
}>();

const contextMenu = shallowRef<ContextMenuState | null>(null);
const triggerElement = shallowRef<HTMLElement | null>(null);
const contextMenuElement = useTemplateRef<HTMLElement>("contextMenuElement");

const walkResult = computed(() => {
  const rows: JsonTreeRow[] = [];
  let limited = false;
  let depthLimited = false;

  const addNotice = (notice: string) => {
    rows.push({
      path: `notice-${rows.length}`,
      displayPath: "",
      label: "",
      depth: 0,
      nodeValue: undefined,
      expandable: false,
      expanded: false,
      summary: "",
      valueText: "",
      tone: "notice",
      notice,
    });
  };

  const visit = (
    value: unknown,
    path: string,
    displayPath: string,
    label: string,
    depth: number,
  ) => {
    if (rows.length >= MAX_VISIBLE_NODES) {
      limited = true;
      return;
    }

    const container = isJsonContainer(value);
    const expandable = container && (Array.isArray(value) ? value.length > 0 : Object.keys(value).length > 0);
    const expanded = expandable && props.expandedPaths.has(path);
    rows.push({
      path,
      displayPath,
      label,
      depth,
      nodeValue: value,
      expandable,
      expanded,
      summary: container ? jsonContainerSummary(value) : "",
      valueText: container ? "" : JSON.stringify(value),
      tone: container ? "container" : jsonValueTone(value),
      notice: "",
    });

    if (!expandable || !expanded) return;
    if (depth >= MAX_VISIBLE_DEPTH) {
      depthLimited = true;
      return;
    }

    if (Array.isArray(value)) {
      let processed = 0;
      for (let index = 0; index < value.length; index += 1) {
        visit(
          value[index],
          appendJsonPath(path, index),
          `${displayPath}[${index}]`,
          `[${index}]`,
          depth + 1,
        );
        processed += 1;
        if (rows.length >= MAX_VISIBLE_NODES) {
          limited = limited || processed < value.length;
          break;
        }
      }
      return;
    }

    let processed = 0;
    const entries = Object.entries(value);
    for (const [key, child] of entries) {
      visit(
        child,
        appendJsonPath(path, key),
        appendDisplayPath(displayPath, key),
        key,
        depth + 1,
      );
      processed += 1;
      if (rows.length >= MAX_VISIBLE_NODES) {
        limited = limited || processed < entries.length;
        break;
      }
    }
  };

  visit(props.value, "$", "$", "", 0);
  if (limited) {
    addNotice(`节点较多，仅展示前 ${MAX_VISIBLE_NODES} 个可见节点；完整内容仍可复制。`);
  } else if (depthLimited) {
    addNotice(`已达到 ${MAX_VISIBLE_DEPTH} 层展示深度上限；完整内容可通过复制查看。`);
  }
  return { rows, limited, depthLimited };
});

const rows = computed(() => walkResult.value.rows);

function jsonValueTone(value: unknown): string {
  if (value === null) return "null";
  if (typeof value === "string") return "string";
  if (typeof value === "number") return "number";
  if (typeof value === "boolean") return "boolean";
  return "other";
}

function rowStyle(row: JsonTreeRow): Record<string, string> {
  return { paddingLeft: `${row.depth * 14}px` };
}

function appendDisplayPath(parent: string, key: string): string {
  return /^[A-Za-z_$][\w$]*$/.test(key)
    ? `${parent}.${key}`
    : `${parent}[${JSON.stringify(key)}]`;
}

function openContextMenu(event: MouseEvent, row: JsonTreeRow): void {
  event.preventDefault();
  event.stopPropagation();
  triggerElement.value = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
  openMenuAt(event.clientX, event.clientY, row);
}

function openKeyboardMenu(event: KeyboardEvent, row: JsonTreeRow): void {
  if (event.key !== "ContextMenu" && !(event.shiftKey && event.key === "F10")) return;
  event.preventDefault();
  event.stopPropagation();
  const rowElement = event.currentTarget;
  triggerElement.value = rowElement instanceof HTMLElement ? rowElement : null;
  const rect = rowElement instanceof HTMLElement ? rowElement.getBoundingClientRect() : null;
  openMenuAt(rect ? rect.left + 24 : 24, rect ? rect.bottom - 2 : 24, row);
}

function openMenuAt(x: number, y: number, row: JsonTreeRow): void {
  const estimatedHeight = row.expandable ? 244 : 138;
  contextMenu.value = {
    x: clamp(x, 8, window.innerWidth - 228),
    y: clamp(y, 8, window.innerHeight - estimatedHeight),
    row,
  };
  void nextTick(() => {
    const menu = contextMenuElement.value;
    if (!menu || !contextMenu.value) return;
    const rect = menu.getBoundingClientRect();
    contextMenu.value = {
      ...contextMenu.value,
      x: clamp(contextMenu.value.x, 8, window.innerWidth - rect.width - 8),
      y: clamp(contextMenu.value.y, 8, window.innerHeight - rect.height - 8),
    };
    menu.querySelector<HTMLButtonElement>(".json-menu-item")?.focus();
  });
}

function closeContextMenu(restoreFocus = false): void {
  const trigger = triggerElement.value;
  contextMenu.value = null;
  triggerElement.value = null;
  if (restoreFocus && trigger) {
    void nextTick(() => trigger.focus());
  }
}

function copyFromMenu(kind: "formatted" | "compact" | "value" | "key" | "path"): void {
  const row = contextMenu.value?.row;
  if (!row) return;
  if (kind === "key") {
    emit("copyText", row.label, `已复制键名 ${row.label}`);
  } else if (kind === "path") {
    emit("copyText", row.displayPath, "已复制 JSON 路径");
  } else if (kind === "value") {
    emit("copyText", jsonText(row.nodeValue, false), "已复制节点值");
  } else {
    emit(
      "copyText",
      jsonText(row.nodeValue, kind === "formatted"),
      kind === "formatted" ? "已复制格式化子树" : "已复制紧凑子树",
    );
  }
  closeContextMenu(true);
}

function expandMenuSubtree(): void {
  const row = contextMenu.value?.row;
  if (!row?.expandable) return;
  emit("expandSubtree", row.path);
  closeContextMenu(true);
}

function collapseMenuSubtree(): void {
  const row = contextMenu.value?.row;
  if (!row?.expandable) return;
  emit("collapseSubtree", row.path);
  closeContextMenu(true);
}

function toggleRow(event: KeyboardEvent, row: JsonTreeRow): void {
  if (!row.expandable || (event.key !== "Enter" && event.key !== " ")) return;
  if (event.target !== event.currentTarget) return;
  event.preventDefault();
  emit("toggle", row.path);
}

function jsonText(value: unknown, formatted: boolean): string {
  const text = JSON.stringify(value, null, formatted ? 2 : undefined);
  return text === undefined ? String(value) : text;
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.min(Math.max(value, minimum), Math.max(minimum, maximum));
}

function closeOnOutsidePointer(event: PointerEvent): void {
  if (!contextMenu.value) return;
  const target = event.target;
  if (target instanceof Node && contextMenuElement.value?.contains(target)) return;
  closeContextMenu();
}

function closeOnViewportChange(): void {
  if (contextMenu.value) closeContextMenu();
}

onMounted(() => {
  window.addEventListener("pointerdown", closeOnOutsidePointer, true);
  window.addEventListener("scroll", closeOnViewportChange, true);
  window.addEventListener("resize", closeOnViewportChange);
  window.addEventListener("blur", closeOnViewportChange);
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", closeOnOutsidePointer, true);
  window.removeEventListener("scroll", closeOnViewportChange, true);
  window.removeEventListener("resize", closeOnViewportChange);
  window.removeEventListener("blur", closeOnViewportChange);
});
</script>

<template>
  <div class="json-tree" role="tree" aria-label="JSON 树">
    <template v-for="row in rows" :key="row.path">
      <div v-if="row.notice" class="json-node-notice">{{ row.notice }}</div>
      <div
        v-else
        class="json-row"
        role="treeitem"
        tabindex="0"
        :aria-level="row.depth + 1"
        :aria-expanded="row.expandable ? row.expanded : undefined"
        :style="rowStyle(row)"
        @contextmenu="openContextMenu($event, row)"
        @keydown="openKeyboardMenu($event, row), toggleRow($event, row)"
      >
        <button
          v-if="row.expandable"
          type="button"
          class="json-toggle"
          :aria-label="row.expanded ? `折叠 ${row.label || 'JSON 根节点'}` : `展开 ${row.label || 'JSON 根节点'}`"
          :aria-expanded="row.expanded"
          @click="emit('toggle', row.path)"
        >
          <span class="json-caret" :class="{ expanded: row.expanded }" aria-hidden="true" />
        </button>
        <span v-else class="json-toggle-spacer" aria-hidden="true" />

        <span v-if="row.label" class="json-key">{{ row.label }}</span>
        <span v-if="row.label" class="json-punctuation">:</span>
        <span v-if="row.tone === 'container'" class="json-summary">
          {{ row.tone === "container" && row.summary ? row.summary : "" }}
        </span>
        <span v-else class="json-value" :class="`json-${row.tone}`">{{ row.valueText }}</span>
      </div>
    </template>
  </div>

  <Teleport to="body">
    <div
      v-if="contextMenu"
      ref="contextMenuElement"
      class="json-context-menu"
      :style="{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }"
      role="menu"
      :aria-label="`${contextMenu.row.label || 'JSON 根节点'} 操作菜单`"
      @contextmenu.prevent
      @pointerdown.stop
      @click.stop
    >
      <div class="json-menu-heading" :title="contextMenu.row.displayPath">
        {{ contextMenu.row.label || "JSON 根节点" }}
      </div>

      <template v-if="contextMenu.row.expandable">
        <button type="button" class="json-menu-item" role="menuitem" @click="copyFromMenu('formatted')">
          复制格式化子树
        </button>
        <button type="button" class="json-menu-item" role="menuitem" @click="copyFromMenu('compact')">
          复制紧凑子树
        </button>
      </template>
      <button v-else type="button" class="json-menu-item" role="menuitem" @click="copyFromMenu('value')">
        复制节点值
      </button>

      <button
        v-if="contextMenu.row.label"
        type="button"
        class="json-menu-item"
        role="menuitem"
        @click="copyFromMenu('key')"
      >
        复制键名
      </button>
      <button type="button" class="json-menu-item" role="menuitem" @click="copyFromMenu('path')">
        复制 JSON 路径
      </button>

      <template v-if="contextMenu.row.expandable">
        <div class="json-menu-separator" role="separator" />
        <button type="button" class="json-menu-item" role="menuitem" @click="expandMenuSubtree">
          展开当前子树
        </button>
        <button type="button" class="json-menu-item" role="menuitem" @click="collapseMenuSubtree">
          折叠当前子树
        </button>
      </template>
    </div>
  </Teleport>
</template>

<style scoped>
.json-tree {
  min-width: max-content;
}

.json-row {
  min-height: 24px;
  display: flex;
  align-items: flex-start;
  gap: 4px;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.65;
  white-space: pre;
  border-radius: var(--kt-radius-xs);
  outline: 0;
}

.json-row:hover,
.json-row:focus-visible {
  background: color-mix(in srgb, var(--kt-surface-hover) 78%, transparent);
}

.json-toggle,
.json-toggle-spacer {
  width: 16px;
  min-width: 16px;
  height: 24px;
  flex: 0 0 auto;
}

.json-toggle {
  display: grid;
  place-items: center;
  padding: 0;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 3px;
  cursor: pointer;
}

.json-toggle:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.json-caret {
  width: 0;
  height: 0;
  border-top: 4px solid transparent;
  border-bottom: 4px solid transparent;
  border-left: 5px solid currentColor;
  transition: transform 0.12s ease;
}

.json-caret.expanded {
  transform: rotate(90deg);
}

.json-key {
  color: color-mix(in srgb, var(--kt-accent) 78%, var(--kt-text));
}

.json-punctuation,
.json-summary {
  color: var(--kt-text-muted);
}

.json-value.json-string {
  color: var(--kt-success);
}

.json-value.json-number {
  color: color-mix(in srgb, var(--kt-accent) 72%, var(--kt-text));
}

.json-value.json-boolean {
  color: var(--kt-warning);
}

.json-value.json-null,
.json-value.json-other {
  color: var(--kt-text-muted);
}

.json-node-notice {
  padding: 7px 0 3px 16px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.json-toggle:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.json-context-menu {
  position: fixed;
  z-index: 2400;
  width: 220px;
  padding: 5px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-md);
  box-shadow: var(--kt-shadow-pop);
}

.json-menu-heading {
  min-height: 27px;
  display: flex;
  align-items: center;
  padding: 0 8px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.json-menu-item {
  width: 100%;
  min-height: 30px;
  display: flex;
  align-items: center;
  padding: 0 8px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.json-menu-item:hover,
.json-menu-item:focus-visible {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  outline: 0;
}

.json-menu-separator {
  height: 1px;
  margin: 4px 6px;
  background: var(--kt-border);
}

@media (prefers-reduced-motion: reduce) {
  .json-caret {
    transition: none;
  }
}
</style>
