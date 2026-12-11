<script setup lang="ts">
import { useSlots } from "vue";

const slots = useSlots();

withDefaults(
  defineProps<{
    title: string;
    subtitle: string;
    mark: string;
    tone: "deepseek" | "opencode" | "antigravity";
    stateLabel: string;
    stateTone: "ok" | "warn" | "err" | "muted";
    busy?: boolean;
  }>(),
  {
    busy: false,
  },
);
</script>

<template>
  <article class="provider-card" :class="'provider-' + tone">
    <header class="provider-head">
      <div class="provider-mark" aria-hidden="true">{{ mark }}</div>
      <div class="provider-heading">
        <h3>{{ title }}</h3>
        <p>{{ subtitle }}</p>
      </div>
      <span class="state-pill" :class="'state-' + stateTone">
        <span class="state-dot" aria-hidden="true" />
        {{ stateLabel }}
      </span>
    </header>

    <div class="provider-body" :class="{ loading: busy }">
      <slot />
    </div>

    <footer v-if="slots.footer" class="provider-foot">
      <slot name="footer" />
    </footer>
  </article>
</template>

<style scoped>
.provider-card {
  position: relative;
  min-inline-size: 0;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
  padding: var(--kt-space-5);
  overflow: hidden;
  background:
    radial-gradient(circle at 100% 0%, color-mix(in srgb, var(--provider-color) 12%, transparent), transparent 42%),
    var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.provider-card::after {
  content: "";
  position: absolute;
  inset: auto 16px 0;
  block-size: 2px;
  background: linear-gradient(90deg, transparent, var(--provider-color), transparent);
  opacity: 0.45;
}

.provider-deepseek {
  --provider-color: #3b82f6;
}

.provider-opencode {
  --provider-color: #9b6cf2;
}

.provider-antigravity {
  --provider-color: #7c72f5;
}

.provider-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  min-inline-size: 0;
}

.provider-mark {
  inline-size: 42px;
  block-size: 42px;
  flex: 0 0 auto;
  display: grid;
  place-items: center;
  color: var(--provider-color);
  background: color-mix(in srgb, var(--provider-color) 12%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--provider-color) 24%, var(--kt-border));
  border-radius: var(--kt-radius-lg);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-md);
  font-weight: 800;
  letter-spacing: -0.05em;
}

.provider-heading {
  min-inline-size: 0;
  flex: 1;
}

.provider-heading h3 {
  margin: 0;
  font-size: var(--kt-fs-lg);
  font-weight: 680;
  color: var(--kt-text);
}

.provider-heading p {
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex: 0 0 auto;
  padding: 4px 8px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.state-dot {
  inline-size: 6px;
  block-size: 6px;
  border-radius: 50%;
  background: currentColor;
}

.state-ok {
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-color: color-mix(in srgb, var(--kt-success) 28%, var(--kt-border));
}

.state-warn {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-color: color-mix(in srgb, var(--kt-warning) 28%, var(--kt-border));
}

.state-err {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-color: color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
}

.state-muted {
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
}

.provider-body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--kt-space-3);
  min-block-size: 118px;
}

.provider-body.loading {
  opacity: 0.72;
}

.provider-foot {
  padding-top: var(--kt-space-3);
  border-top: 1px solid var(--kt-border);
}

@media (max-width: 1180px) {
  .state-pill {
    display: none;
  }
}
</style>
