<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { TOOL_ICON_ASSETS, resolveToolPictogram, type ToolPictogramKey } from "../lib/toolIcons";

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

const pictogram = computed<ToolPictogramKey | null>(() =>
  resolveToolPictogram({
    pluginId: props.pluginId,
    featureId: props.featureId,
    name: props.name,
  }),
);
const assets = computed(() => (pictogram.value ? TOOL_ICON_ASSETS[pictogram.value] : null));
const pngFailed = ref(false);
const src = computed(() =>
  assets.value ? (pngFailed.value || !assets.value.png ? assets.value.svg : assets.value.png) : "",
);

watch(pictogram, () => {
  pngFailed.value = false;
});
</script>

<template>
  <span
    class="tool-pictogram"
    :class="{ 'is-glyph': !assets }"
    :data-icon-key="pictogram || undefined"
    aria-hidden="true"
  >
    <img
      v-if="assets"
      :src="src"
      :data-svg-src="assets.svg"
      alt=""
      draggable="false"
      @error="pngFailed = true"
    />
    <span v-else class="tool-pictogram-glyph">{{ glyph || "\ue7c4" }}</span>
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
}

.tool-pictogram-glyph {
  display: grid;
  place-items: center;
  font-family: var(--kt-font-icon);
  font-size: 1em;
  line-height: 1;
}
</style>
