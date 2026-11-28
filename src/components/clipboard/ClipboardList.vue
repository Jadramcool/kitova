<script setup lang="ts">
import { computed } from "vue";
import type { ClipGroup } from "../../lib/clipboard";
import { CLIP_KIND_ICON, CLIP_KIND_LABEL, relativeTime } from "../../lib/clipboard";

/**
 * 剪贴板历史列表（分组行）。
 *
 * 只负责展示与动作派发：数据、筛选、选中、命令都在 `ClipboardView`。
 * 这样列表组件不持有状态，键盘 / 鼠标两条路径操作的是同一份 `selectedId`。
 *
 * 行是 `role="option"`：整行单击选中、双击复制。键盘（↑↓ / Home / End）
 * 由窗口级 keydown 处理，这里不做 focus 管理 —— 焦点始终可以留在搜索框里，
 * 一边输入一边用 ↓ 选。
 */

const props = defineProps<{
  /** 已分组、已筛选的行（顺序由 lib/clipboard.ts 决定） */
  groups: ClipGroup[];
  /** 当前选中项 id（不是下标：刷新后位置会变，id 才稳定） */
  selectedId: number | null;
  /** 相对时间的「现在」；由父组件定时推进，跨越分钟边界时文案才对得上 */
  now: number;
}>();

const emit = defineEmits<{
  /** 单击选中（右侧预览跟随） */
  select: [id: number];
  /** 双击复制（等价 Enter） */
  copy: [id: number];
}>();

/** 元信息里翻转的时间：直接用共用的相对时间口径 */
function timeText(copiedAt: number): string {
  return relativeTime(copiedAt, props.now);
}

/** 选中行的 DOM id：listbox 的 aria-activedescendant 指向它 */
function optionId(id: number): string {
  return `clip-option-${id}`;
}

const activeDescendant = computed(() =>
  props.selectedId === null ? undefined : optionId(props.selectedId),
);
</script>

<template>
  <div
    class="clip-list"
    role="listbox"
    aria-label="剪贴板历史"
    tabindex="0"
    :aria-activedescendant="activeDescendant"
  >
    <section
      v-for="group in groups"
      :key="group.key"
      class="group"
      role="group"
      :aria-label="group.label"
    >
      <h2 class="group-head">
        {{ group.label }}<span class="group-count">{{ group.entries.length }}</span>
      </h2>

      <div
        v-for="entry in group.entries"
        :key="entry.id"
        :id="optionId(entry.id)"
        class="option"
        :class="{ active: entry.id === selectedId }"
        role="option"
        :aria-selected="entry.id === selectedId"
        :aria-label="`${CLIP_KIND_LABEL[entry.kind]}，${entry.preview}`"
        :data-clip-id="entry.id"
        @click="emit('select', entry.id)"
        @dblclick="emit('copy', entry.id)"
      >
        <span class="kind-ico" :title="CLIP_KIND_LABEL[entry.kind]" aria-hidden="true">
          {{ CLIP_KIND_ICON[entry.kind] }}
        </span>

        <span class="option-main">
          <!-- 两行预览：长串无空格文本（URL / 哈希）靠 word-break 折行，不顶破列表 -->
          <span class="option-preview">{{ entry.preview }}</span>
          <span class="option-meta">
            <template v-if="entry.source">
              <span class="meta-source" :title="`来源：${entry.source}`">{{ entry.source }}</span>
            </template>
            <template v-if="entry.truncated">
              <span v-if="entry.source" class="meta-sep" aria-hidden="true">·</span>
              <span class="meta-trunc" title="内容超过 100 KB，仅保留前一段">已截断</span>
            </template>
          </span>
        </span>

        <span class="option-trailing">
          <span class="meta-time">{{ timeText(entry.copiedAt) }}</span>
          <span v-if="entry.hits > 1" class="meta-hits" title="累计复制次数"
            >×{{ entry.hits }}</span
          >
        </span>
      </div>
    </section>
  </div>
</template>

<style scoped>
.clip-list {
  /* 父容器是 flex column：用 flex:1 而不是 height:100%，列表高度才严格由内容区决定 */
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 0;
  padding: 0 var(--kt-space-3) var(--kt-space-3);
}
/* 列表自身可接收焦点（Tab 进入后方向键仍由窗口级 keydown 处理），
   焦点用内收描边，避免被滚动容器裁掉 */
.clip-list:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -2px;
}

.group {
  display: flex;
  flex-direction: column;
  gap: 0;
  min-width: 0;
}
.group + .group {
  margin-top: var(--kt-space-3);
}

/* 分组标题：中性灰阶 + 小号大写间距，和全局 .section-title 同一语言 */
.group-head {
  position: sticky;
  top: 0;
  z-index: 1;
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
  min-height: 30px;
  padding: var(--kt-space-2) var(--kt-space-2) var(--kt-space-1);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
}
.group-count {
  font-weight: 400;
  letter-spacing: 0;
  font-variant-numeric: tabular-nums;
}

.option {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  min-height: 56px;
  min-width: 0;
  padding: 8px 10px;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  color: var(--kt-text);
  /* 收紧圆角，避免子元素溢出到圆角外 */
  overflow: hidden;
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    border-color var(--kt-dur-fast) var(--kt-ease);
}
.option:hover {
  background: var(--kt-surface-2);
  border-color: var(--kt-border);
}

/* 选中 = 「当前正在看」而不是「已执行」：浅强调底 + 图标着色。
   不立左侧竖线 —— 竖条容易被看成分隔线，也会和状态标记混在一起；
   选中态只用底色表达，竖线留给时间线 / 步骤条这类结构图形。 */
.option.active {
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 35%, var(--kt-border));
}

.kind-ico {
  width: 18px;
  flex-shrink: 0;
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
  line-height: 1;
  text-align: center;
  color: var(--kt-text-dim);
}
.option.active .kind-ico {
  color: var(--kt-accent);
}

.option-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

/* 两行截断：超出部分直接裁掉，行高保持稳定 */
.option-preview {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  overflow: hidden;
  font-size: var(--kt-fs-md);
  line-height: 1.4;
  color: var(--kt-text);
  /* 长串无空格文本（URL / 哈希）不换行会顶出横向溢出 */
  word-break: break-all;
}

.option-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-2);
  min-width: 0;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}

.option-trailing {
  flex: 0 0 auto;
  min-width: 58px;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 2px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.meta-source {
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.meta-sep {
  opacity: 0.6;
}
.meta-time,
.meta-hits {
  white-space: nowrap;
}
/* 截断是「需要知道」的状态：用 warning 语义色，但不做成整块警示 */
.meta-trunc {
  color: var(--kt-warning);
  white-space: nowrap;
}
</style>
