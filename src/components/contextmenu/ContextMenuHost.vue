<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { useContextMenu } from "../../composables/useContextMenu";
import {
  clampMenuPosition,
  edgeMenuIndex,
  isMenuActionable,
  isMenuSeparator,
  nextMenuIndex,
} from "../../lib/contextMenu";
import type { ContextMenuItem } from "../../types/contextMenu";

const { isOpen, items, position, closeContextMenu } = useContextMenu();
const menuEl = useTemplateRef<HTMLElement>("menu");
const activeIndex = shallowRef(-1);
const placedPosition = shallowRef(position.value);

const menuStyle = computed(() => ({
  left: `${placedPosition.value.x}px`,
  top: `${placedPosition.value.y}px`,
}));

async function focusItem(index: number) {
  activeIndex.value = index;
  await nextTick();
  const target = menuEl.value?.querySelector<HTMLElement>(`[data-menu-index="${index}"]`);
  target?.focus({ preventScroll: true });
}

async function placeMenu() {
  activeIndex.value = -1;
  await nextTick();
  if (!isOpen.value) return;
  const rect = menuEl.value?.getBoundingClientRect();
  placedPosition.value = clampMenuPosition(
    position.value.x,
    position.value.y,
    rect?.width ?? 220,
    rect?.height ?? 44,
    window.innerWidth,
    window.innerHeight,
  );
  await focusItem(edgeMenuIndex(items.value, "first"));
}

function activate(item: ContextMenuItem) {
  if (!isMenuActionable(item)) return;
  closeContextMenu(false);
  void item.action?.();
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    closeContextMenu();
    return;
  }
  if (event.key === "Tab") {
    closeContextMenu(false);
    return;
  }
  if (event.key === "ArrowDown") {
    event.preventDefault();
    void focusItem(nextMenuIndex(items.value, activeIndex.value, 1));
    return;
  }
  if (event.key === "ArrowUp") {
    event.preventDefault();
    void focusItem(nextMenuIndex(items.value, activeIndex.value, -1));
    return;
  }
  if (event.key === "Home") {
    event.preventDefault();
    void focusItem(edgeMenuIndex(items.value, "first"));
    return;
  }
  if (event.key === "End") {
    event.preventDefault();
    void focusItem(edgeMenuIndex(items.value, "last"));
  }
}

watch([isOpen, items], ([open]) => {
  if (open) void placeMenu();
});
</script>

<template>
  <Teleport to="body">
    <Transition name="kt-context-menu-fade">
      <div
        v-if="isOpen"
        ref="menu"
        class="kt-context-menu"
        :style="menuStyle"
        role="menu"
        aria-label="右键菜单"
        @contextmenu.prevent.stop
        @keydown="onKeydown"
      >
        <template v-for="(item, index) in items" :key="item.id ?? index">
          <div v-if="isMenuSeparator(item)" class="kt-context-separator" role="separator" />
          <button
            v-else
            class="kt-context-item"
            :class="{ danger: item.danger, checked: item.checked }"
            type="button"
            role="menuitem"
            :tabindex="index === activeIndex ? 0 : -1"
            :data-menu-index="index"
            :disabled="item.disabled"
            :aria-disabled="item.disabled || undefined"
            @mouseenter="activeIndex = index"
            @click="activate(item)"
          >
            <span class="kt-context-check" aria-hidden="true">{{ item.checked ? "✓" : "" }}</span>
            <span v-if="item.icon" class="kt-context-icon" aria-hidden="true">{{ item.icon }}</span>
            <span class="kt-context-label">{{ item.label }}</span>
            <span v-if="item.shortcut" class="kt-context-shortcut">{{ item.shortcut }}</span>
          </button>
        </template>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.kt-context-menu {
  position: fixed;
  z-index: calc(var(--kt-z-toast) + 10);
  width: max-content;
  min-width: 196px;
  max-width: min(320px, calc(100vw - 16px));
  max-height: min(420px, calc(100vh - 16px));
  padding: 4px;
  overflow-y: auto;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-md);
  box-shadow: var(--kt-shadow-pop);
  user-select: none;
}

.kt-context-item {
  width: 100%;
  min-height: 30px;
  display: grid;
  grid-template-columns: 16px auto minmax(72px, 1fr) auto;
  align-items: center;
  gap: 6px;
  padding: 4px 8px 4px 4px;
  color: var(--kt-text);
  text-align: left;
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: default;
  font-size: var(--kt-fs-sm);
}

.kt-context-item:hover,
.kt-context-item:focus-visible {
  background: var(--kt-surface-hover);
  outline: 0;
}

.kt-context-item.danger {
  color: var(--kt-danger);
}

.kt-context-item:disabled {
  color: var(--kt-text-muted);
  opacity: 0.55;
}

.kt-context-check {
  width: 16px;
  color: var(--kt-accent);
  font-size: var(--kt-fs-xs);
  text-align: center;
}

.kt-context-icon {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}

.kt-context-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.kt-context-shortcut {
  padding-left: 18px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.kt-context-separator {
  height: 1px;
  margin: 4px 6px;
  background: var(--kt-border);
}

.kt-context-menu-fade-enter-active,
.kt-context-menu-fade-leave-active {
  transition:
    opacity var(--kt-dur-fast) var(--kt-ease),
    transform var(--kt-dur-fast) var(--kt-ease);
  transform-origin: top left;
}

.kt-context-menu-fade-enter-from,
.kt-context-menu-fade-leave-to {
  opacity: 0;
  transform: scale(0.98);
}

@media (prefers-reduced-motion: reduce) {
  .kt-context-menu-fade-enter-active,
  .kt-context-menu-fade-leave-active {
    transition: none;
  }
}
</style>
