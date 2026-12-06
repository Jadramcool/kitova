<script lang="ts">
/**
 * 模块级状态：一屏有 N 张卡，但同一时刻只允许一个动作菜单展开。
 * 放在 `<script>`（而非 `<script setup>`）里，才会每个组件**模块**只执行一次；
 * 写在 setup 里会变成每实例一份，点开第二张卡时第一张不会收起。
 */
import { ref } from "vue";

const openKey = ref("");
</script>

<script setup lang="ts">
/* ref 由上面的普通 <script> 提供：两个块合并成同一模块，重复 import 会撞 TS2300 */
import { computed, nextTick, onBeforeUnmount, watch } from "vue";

/**
 * 工具卡片右上角的 ⋯ 动作菜单。
 *
 * 换掉原来那颗 hover 才显形、却又一步可点的「移出」文字按钮：
 * 破坏性动作收进菜单、置于分隔线下方、用 danger 色，至少两步才够得着；
 * 其余低频动作也一并进菜单，卡头宽度不会随动作数量增长。
 *
 * 组件只发事件，不碰数据：移出归宿主的开关命令，其余归调用方。
 */
const props = defineProps<{
  name: string;
  /** 功能 key，同时用作菜单的互斥标识 */
  featureKey: string;
  /** 稳定插件 ID；插件页定位不能靠可能重名的展示名称 */
  pluginId: string;
  /** 当前功能 ID；在插件页里展开对应插件的功能清单 */
  featureId: string;
  /** 有卡片正在执行 / 保存时，禁用整组操作 */
  disabled?: boolean;
}>();

const emit = defineEmits<{
  "copy-id": [key: string];
  "navigate-plugins": [target: { pluginId: string; featureId: string }];
  remove: [];
}>();

const kebab = ref<HTMLButtonElement | null>(null);
const firstItem = ref<HTMLButtonElement | null>(null);
const menu = ref<HTMLDivElement | null>(null);

const expanded = computed(() => openKey.value === props.featureKey);

function close(returnFocus = false) {
  if (!expanded.value) return;
  openKey.value = "";
  if (returnFocus) kebab.value?.focus();
}

function toggle() {
  if (props.disabled) return;
  openKey.value = expanded.value ? "" : props.featureKey;
}

type Action = "copy" | "goto" | "remove";

function run(action: Action) {
  close();
  if (action === "copy") emit("copy-id", props.featureKey);
  else if (action === "goto")
    emit("navigate-plugins", { pluginId: props.pluginId, featureId: props.featureId });
  else emit("remove");
}

function onMenuKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    close(true);
    return;
  }
  if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
  const items = [...(menu.value?.querySelectorAll<HTMLButtonElement>(".mi") ?? [])];
  if (!items.length) return;
  const i = items.indexOf(document.activeElement as HTMLButtonElement);
  let next = 0;
  if (e.key === "ArrowDown") next = (i + 1) % items.length;
  else if (e.key === "ArrowUp") next = (i - 1 + items.length) % items.length;
  else if (e.key === "Home") next = 0;
  else next = items.length - 1;
  items[next].focus();
  e.preventDefault();
}

/** 焦点整体离开菜单就收起：Tab 走出去之后不该留一个孤儿浮层 */
function onFocusOut(e: FocusEvent) {
  const to = e.relatedTarget as Node | null;
  if (!to || (!menu.value?.contains(to) && to !== kebab.value)) close();
}

function onDocPointerDown(e: PointerEvent) {
  const el = e.target as Element | null;
  if (!el?.closest(".tc-actions, .tc-menu")) close();
}

function onDocKeydown(e: KeyboardEvent) {
  if (e.key === "Escape") close(true);
}

function detach() {
  document.removeEventListener("pointerdown", onDocPointerDown);
  document.removeEventListener("keydown", onDocKeydown);
}

/** 只在展开期间挂全局监听：一屏 9 张卡，静态时零额外开销 */
watch(expanded, async (open) => {
  if (!open) {
    detach();
    return;
  }
  document.addEventListener("pointerdown", onDocPointerDown);
  document.addEventListener("keydown", onDocKeydown);
  await nextTick();
  firstItem.value?.focus();
});

onBeforeUnmount(() => {
  detach();
  close();
});
</script>

<template>
  <div class="tc-actions">
    <button
      ref="kebab"
      class="tc-act kebab"
      type="button"
      aria-haspopup="menu"
      :aria-expanded="expanded"
      :aria-label="`${name} 的更多操作`"
      title="更多操作"
      :disabled="disabled"
      @click="toggle"
    >
      <svg viewBox="0 0 20 20" aria-hidden="true" fill="currentColor">
        <circle cx="4.5" cy="10" r="1.45" />
        <circle cx="10" cy="10" r="1.45" />
        <circle cx="15.5" cy="10" r="1.45" />
      </svg>
    </button>
  </div>

  <div
    v-if="expanded"
    ref="menu"
    class="tc-menu"
    role="menu"
    :aria-label="`${name} 的更多操作`"
    @keydown="onMenuKeydown"
    @focusout="onFocusOut"
  >
    <button
      ref="firstItem"
      class="mi"
      type="button"
      role="menuitem"
      :disabled="disabled"
      @click="run('copy')"
    >
      <svg
        viewBox="0 0 20 20"
        aria-hidden="true"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linejoin="round"
      >
        <rect x="7" y="7" width="10" height="10" rx="2" />
        <path d="M13 5V4a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h1" />
      </svg>
      复制功能标识
    </button>

    <button class="mi" type="button" role="menuitem" :disabled="disabled" @click="run('goto')">
      <svg
        viewBox="0 0 20 20"
        aria-hidden="true"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <path d="M11 3h6v6M17 3l-8 8" />
        <path d="M15 12v4a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h4" />
      </svg>
      在「插件」页查看
    </button>

    <div class="mi-sep" role="separator" />

    <button
      class="mi danger"
      type="button"
      role="menuitem"
      :disabled="disabled"
      @click="run('remove')"
    >
      <svg
        viewBox="0 0 20 20"
        aria-hidden="true"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <path d="M3.5 6h13M8 6V4h4v2M5.5 6l.7 10h7.6l.7-10" />
        <path d="M8.5 9v4M11.5 9v4" />
      </svg>
      移出工具箱
    </button>
  </div>
</template>
