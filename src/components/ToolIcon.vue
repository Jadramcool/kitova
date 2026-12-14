<script setup lang="ts">
import { computed } from "vue";
import { TOOL_ICON_ASSETS, resolveToolPictogram, type ToolPictogramKey } from "../lib/toolIcons";
import { useTheme } from "../composables/useTheme";
import { getPluginIconOverride } from "../composables/usePluginIconOverrides";

const props = withDefaults(
  defineProps<{
    pluginId?: string | null;
    featureId?: string | null;
    name?: string | null;
    glyph?: string | null;
  }>(),
  {
    pluginId: "",
    featureId: "",
    name: "",
    glyph: "",
  },
);

const { isDark } = useTheme();
const pictogram = computed<ToolPictogramKey | null>(() =>
  resolveToolPictogram({
    pluginId: props.pluginId,
    featureId: props.featureId,
    name: props.name,
  }),
);
const override = computed(() => (props.pluginId ? getPluginIconOverride(props.pluginId) : null));
const assets = computed(() =>
  pictogram.value ? (TOOL_ICON_ASSETS[pictogram.value] ?? null) : null,
);
const src = computed(
  () =>
    override.value ?? (assets.value ? (isDark.value ? assets.value.dark : assets.value.light) : ""),
);
</script>

<template>
  <span
    class="tool-pictogram"
    :class="{ 'is-glyph': !src }"
    :data-icon-key="pictogram || undefined"
    :data-icon-override="override ? 'true' : undefined"
    aria-hidden="true"
  >
    <img v-if="src" :src="src" alt="" draggable="false" />
    <span v-else class="tool-pictogram-glyph">{{ glyph || "" }}</span>
  </span>
</template>

<style scoped>
.tool-pictogram {
  width: 1em;
  height: 1em;
  display: inline-grid;
  flex: 0 0 auto;
  place-items: center;
  line-height: 1;
}

.tool-pictogram img {
  width: 100%;
  height: 100%;
  display: block;
  object-fit: contain;
  border-radius: 22%;
}

.tool-pictogram-glyph {
  display: grid;
  place-items: center;
  font-family: var(--kt-font-icon);
  font-size: 1em;
  line-height: 1;
}
</style>
