<script setup lang="ts">
import { ref, watch } from "vue";
import type { FlutterProject, GitStatusResponse } from "../types";

const props = defineProps<{
  project: FlutterProject | null;
  details: GitStatusResponse | null;
  loading: boolean;
  busy: boolean;
}>();

const commitMessage = defineModel<string>("commitMessage", { required: true });
const selectedBranch = ref("");

const emit = defineEmits<{
  refresh: [];
  fetch: [];
  pull: [];
  push: [];
  commit: [];
  checkout: [branch: string];
}>();

watch(
  () => props.details,
  (details) => {
    selectedBranch.value = details?.summary.branch ?? "";
  },
  { immediate: true },
);
</script>

<template>
  <section class="git-tab">
    <header class="tab-toolbar">
      <div>
        <h2>Git 快捷操作</h2>
        <p>状态刷新、抓取、快进拉取、提交、推送和分支切换</p>
      </div>
      <button type="button" class="btn ghost" :disabled="loading || busy" @click="emit('refresh')">刷新状态</button>
      <button type="button" class="btn ghost" :disabled="busy" @click="emit('fetch')">Fetch</button>
      <button type="button" class="btn ghost" :disabled="busy" @click="emit('pull')">Pull --ff-only</button>
      <button type="button" class="btn ghost" :disabled="busy" @click="emit('push')">Push</button>
    </header>

    <div v-if="!project" class="empty-state">
      <span aria-hidden="true">GIT</span>
      <strong>选择 Flutter 工程</strong>
      <p>扫描后会显示仓库分支与工作区状态</p>
    </div>
    <div v-else-if="loading && !details" class="empty-state">
      <span class="loading-ring" aria-hidden="true" />
      <strong>读取 Git 状态</strong>
    </div>
    <div v-else-if="!details?.summary.isRepo" class="empty-state">
      <span aria-hidden="true">—</span>
      <strong>当前工程不在 Git 仓库中</strong>
      <p>{{ project.path }}</p>
    </div>

    <div v-else-if="details" class="git-body">
      <section class="repo-card">
        <header>
          <strong>{{ details.summary.branch || "detached" }}</strong>
          <span :class="details.summary.dirty ? 'dirty' : 'clean'">
            {{ details.summary.dirty ? details.summary.dirty + " 个变更" : "工作区干净" }}
          </span>
        </header>
        <dl>
          <div>
            <dt>仓库根目录</dt>
            <dd :title="details.summary.repoRoot || ''">{{ details.summary.repoRoot }}</dd>
          </div>
          <div>
            <dt>上游</dt>
            <dd>{{ details.upstream || "未设置" }}</dd>
          </div>
          <div>
            <dt>领先 / 落后</dt>
            <dd>{{ details.aheadBehind || "—" }}</dd>
          </div>
          <div>
            <dt>最近提交</dt>
            <dd :title="details.summary.lastCommit || ''">{{ details.summary.lastCommit || "—" }}</dd>
          </div>
        </dl>
      </section>

      <section class="commit-card">
        <header>
          <strong>提交变更</strong>
          <span>默认暂存全部变更</span>
        </header>
        <textarea v-model="commitMessage" placeholder="填写提交信息…" spellcheck="false" />
        <div class="commit-actions">
          <span>git add -A && git commit -m</span>
          <button type="button" class="btn primary" :disabled="busy || !commitMessage.trim()" @click="emit('commit')">
            提交
          </button>
        </div>
      </section>

      <section class="branch-card">
        <header>
          <strong>切换分支</strong>
          <span>仅执行 git checkout</span>
        </header>
        <div class="branch-line">
          <select v-model="selectedBranch">
            <option v-for="branch in details.branches" :key="branch" :value="branch">{{ branch }}</option>
          </select>
          <button
            type="button"
            class="btn ghost"
            :disabled="busy || !selectedBranch || selectedBranch === details.summary.branch"
            @click="emit('checkout', selectedBranch)"
          >
            切换
          </button>
        </div>
      </section>

      <section class="changes-card">
        <header>
          <strong>工作区变更</strong>
          <span>{{ details.files.length }} 项</span>
        </header>
        <div v-if="!details.files.length" class="changes-empty">没有未提交变更</div>
        <div v-else class="change-list">
          <div v-for="file in details.files" :key="file.status + file.path" class="change-row">
            <span class="change-status">{{ file.status }}</span>
            <span :title="file.path">{{ file.path }}</span>
          </div>
        </div>
      </section>
    </div>
  </section>
</template>

<style scoped>
.git-tab {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.tab-toolbar {
  min-height: 52px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--kt-border);
}

.tab-toolbar > div:first-child {
  min-width: 0;
  flex: 1;
}

.tab-toolbar h2 {
  margin: 0;
  font-size: var(--kt-fs-md);
}

.tab-toolbar p {
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.btn {
  height: 28px;
  flex: 0 0 auto;
  padding: 0 9px;
  white-space: nowrap;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.btn.ghost {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.btn.primary {
  color: #fff;
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
  font-weight: 650;
}

.btn:disabled {
  cursor: default;
  opacity: 0.42;
}

.empty-state {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  color: var(--kt-text-muted);
}

.empty-state > span:not(.loading-ring) {
  width: 54px;
  height: 46px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 11px;
  font-family: var(--kt-font-mono);
}

.empty-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
}

.empty-state p {
  max-width: 80%;
  margin: 0;
  overflow: hidden;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.loading-ring {
  width: 22px;
  height: 22px;
  border: 2px solid var(--kt-border);
  border-top-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

.git-body {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(260px, 0.9fr) minmax(320px, 1.1fr);
  grid-template-rows: minmax(130px, 1fr) minmax(80px, 0.55fr) minmax(105px, 0.7fr) minmax(82px, 0.55fr);
  gap: 8px;
  overflow: hidden;
  padding: 9px;
}

.repo-card,
.commit-card,
.branch-card,
.changes-card {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.repo-card {
  grid-column: 1;
  grid-row: 1 / 3;
}

.changes-card {
  grid-column: 2;
  grid-row: 1 / 5;
}

.commit-card {
  grid-column: 1;
  grid-row: 3;
}

.branch-card {
  grid-column: 1;
  grid-row: 4;
}

.repo-card > header,
.commit-card > header,
.branch-card > header,
.changes-card > header {
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.repo-card header strong,
.commit-card header strong,
.branch-card header strong,
.changes-card header strong {
  font-size: var(--kt-fs-xs);
}

.repo-card header span,
.commit-card header span,
.branch-card header span,
.changes-card header span {
  min-width: 0;
  margin-left: auto;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.repo-card header .clean {
  color: var(--kt-success, #268b62);
}

.repo-card header .dirty {
  color: var(--kt-warning, #9a6b12);
}

.repo-card dl {
  display: flex;
  flex-direction: column;
  gap: 0;
  margin: 0;
  padding: 5px 10px 10px;
}

.repo-card dl > div {
  display: grid;
  grid-template-columns: 96px minmax(0, 1fr);
  gap: 8px;
  padding: 7px 0;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 65%, transparent);
}

.repo-card dl > div:last-child {
  border-bottom: 0;
}

.repo-card dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.repo-card dd {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.commit-card textarea {
  min-height: 0;
  flex: 1;
  resize: none;
  margin: 8px;
  padding: 7px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-size: var(--kt-fs-xs);
}

.commit-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 8px 8px;
}

.commit-actions span {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.branch-line {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 10px;
}

.branch-line select {
  min-width: 0;
  flex: 1;
  height: 28px;
  padding: 0 7px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
}

.change-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 5px;
}

.change-row {
  display: grid;
  grid-template-columns: 32px minmax(0, 1fr);
  align-items: center;
  gap: 6px;
  min-height: 25px;
  padding: 2px 5px;
  border-radius: 3px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.change-row:hover {
  background: var(--kt-surface-hover);
}

.change-status {
  color: var(--kt-warning, #9a6b12);
  font-weight: 700;
}

.change-row span:last-child {
  overflow: hidden;
  color: var(--kt-text-dim);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.changes-empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

@media (max-width: 1080px) {
  .git-body {
    grid-template-columns: minmax(230px, 0.95fr) minmax(270px, 1.05fr);
  }
}

@media (max-height: 680px) {
  .tab-toolbar {
    min-height: 44px;
  }

  .tab-toolbar p {
    display: none;
  }

  .git-body {
    overflow-y: auto;
    align-content: start;
  }
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .loading-ring {
    animation: none;
  }
}
</style>
