import { nextTick, ref, watch } from "vue";
import type { ImageSettings } from "../types";

export type PreviewMode = "before" | "split" | "result";

interface ImagePreviewModeOptions {
  settings: ImageSettings;
  imageId: () => string;
  hasResult: () => boolean;
}

export function useImagePreviewMode({
  settings,
  imageId,
  hasResult,
}: ImagePreviewModeOptions) {
  const mode = ref<PreviewMode>("before");
  const spacePeeking = ref(false);
  const cropEditing = ref(false);
  let applyingPreset = false;

  watch(imageId, (id) => {
    spacePeeking.value = false;
    if (!id || !hasResult()) mode.value = "before";
  });

  watch(
    settings,
    () => {
      if (!imageId()) return;
      if (applyingPreset || cropEditing.value) return;
      focusResult();
    },
    { deep: true, flush: "post" },
  );

  function chooseMode(next: PreviewMode) {
    if (next !== "before" && !hasResult()) return;
    spacePeeking.value = false;
    mode.value = next;
  }

  function focusResult() {
    spacePeeking.value = false;
    mode.value = "result";
  }

  function applyPreset(update: () => void) {
    applyingPreset = true;
    spacePeeking.value = false;
    mode.value = "before";
    try {
      update();
    } finally {
      void nextTick(() => {
        applyingPreset = false;
      });
    }
  }

  function toggleCompare() {
    chooseMode(mode.value === "split" ? "result" : "split");
  }

  function finishCrop() {
    cropEditing.value = false;
    focusResult();
  }

  function beginCropEdit() {
    cropEditing.value = true;
  }

  function beginPeek(): boolean {
    if (!hasResult() || mode.value === "before") return false;
    spacePeeking.value = true;
    return true;
  }

  function endPeek() {
    spacePeeking.value = false;
  }

  return {
    mode,
    spacePeeking,
    chooseMode,
    focusResult,
    applyPreset,
    toggleCompare,
    beginCropEdit,
    finishCrop,
    beginPeek,
    endPeek,
  };
}
