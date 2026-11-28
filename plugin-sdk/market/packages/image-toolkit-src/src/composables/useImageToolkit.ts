import { computed, onBeforeUnmount, reactive, ref, watch } from "vue";
import type {
  CropAspect,
  CropRect,
  ImageAsset,
  ImageSettings,
} from "../types";
import {
  DEFAULT_SETTINGS,
  IMAGE_ACCEPT,
  MAX_IMAGE_BYTES,
  MAX_IMAGE_COUNT,
} from "../types";
import {
  centeredCropForAspect,
  constrainCropToAspect,
  normalizeSettings,
  percentChange,
} from "../lib/image-utils";
import { loadImageSource, processImage, saveImageBatch } from "../lib/image-renderer";

type NoticeTone = "ok" | "err" | "muted";

const ACCEPTED_EXTENSIONS = /\.(png|jpe?g|webp|gif|bmp|svg)$/i;
const LOSSY_IMAGE_TYPES = new Set(["image/jpeg", "image/jpg", "image/webp"]);
const LOSSY_IMAGE_EXTENSIONS = /\.(jpe?g|webp)$/i;
const LIVE_PREVIEW_DELAY_MS = 180;
const LIVE_PREVIEW_LIMIT = {
  maxDimension: 2048,
  maxPixels: 4_000_000,
};

function cloneSettings(settings: ImageSettings): ImageSettings {
  return { ...settings, crop: { ...settings.crop } };
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function useImageToolkit() {
  const images = ref<ImageAsset[]>([]);
  const selectedId = ref("");
  const settings = reactive<ImageSettings>(structuredClone(DEFAULT_SETTINGS));
  const processing = ref(false);
  const importing = ref(false);
  const settingsRevision = ref(0);
  const livePreviewing = ref(false);
  const notice = ref("");
  const noticeTone = ref<NoticeTone>("muted");
  const progress = reactive({ done: 0, total: 0 });
  let noticeTimer: number | undefined;
  let persistTimer: number | undefined;
  let previewTimer: number | undefined;
  let previewRequest = 0;
  let hydrating = true;

  const selected = computed(() => images.value.find((item) => item.id === selectedId.value) ?? null);
  const selectedLivePreview = computed(() => selected.value?.livePreview ?? null);
  const selectedDisplayResult = computed(() => {
    const image = selected.value;
    if (!image) return null;
    if (image.result?.settingsRevision === settingsRevision.value) return image.result;
    return image.livePreview ?? image.result;
  });
  const selectedDisplayIsLivePreview = computed(() => {
    const image = selected.value;
    const shown = selectedDisplayResult.value;
    return Boolean(
      shown &&
        shown === image?.livePreview,
    );
  });
  const selectedDisplayIsStale = computed(
    () =>
      selectedDisplayResult.value?.settingsRevision !== settingsRevision.value,
  );
  const selectedCount = computed(() => images.value.filter((item) => item.selected).length);
  const doneCount = computed(() => images.value.filter((item) => item.status === "done").length);
  const errorCount = computed(() => images.value.filter((item) => item.status === "error").length);
  const totalInputSize = computed(() => images.value.reduce((sum, item) => sum + item.size, 0));
  const totalOutputSize = computed(() =>
    images.value.reduce((sum, item) => sum + (item.result?.size ?? 0), 0),
  );
  const selectedResults = computed(() =>
    images.value.filter((item) => item.selected && item.result).map((item) => item.result!),
  );
  const dirty = computed(() =>
    images.value.some(
      (item) => item.result && item.result.settingsRevision !== settingsRevision.value,
    ),
  );
  const resultChange = computed(() => {
    const input = images.value
      .filter((item) => item.result)
      .reduce((sum, item) => sum + item.size, 0);
    return percentChange(input, totalOutputSize.value);
  });
  const queueLocked = computed(() => processing.value || importing.value);
  const canAdd = computed(() => !queueLocked.value);
  const canProcess = computed(
    () => !queueLocked.value && images.value.length > 0,
  );
  const canExport = computed(
    () =>
      !processing.value &&
      !importing.value &&
      selectedResults.value.length > 0 &&
      selectedResults.value.every(
        (result) => result.settingsRevision === settingsRevision.value,
      ),
  );
  const qualityEnabled = computed(() => {
    if (!settings.compressionEnabled) return false;
    if (settings.format === "jpeg" || settings.format === "webp") return true;
    if (settings.format === "png") return false;
    return images.value.some(
      (item) => LOSSY_IMAGE_TYPES.has(item.type.toLowerCase()) || LOSSY_IMAGE_EXTENSIONS.test(item.name),
    );
  });
  const selectedCropPixels = computed(() => {
    if (!selected.value) return null;
    const crop = settings.crop;
    return {
      x: Math.round(crop.x * selected.value.width),
      y: Math.round(crop.y * selected.value.height),
      width: Math.round(crop.width * selected.value.width),
      height: Math.round(crop.height * selected.value.height),
    };
  });

  function showNotice(message: string, tone: NoticeTone = "muted", timeout = 3200) {
    notice.value = message;
    noticeTone.value = tone;
    if (noticeTimer) window.clearTimeout(noticeTimer);
    noticeTimer = window.setTimeout(() => {
      notice.value = "";
    }, timeout);
  }

  function schedulePersist() {
    if (hydrating) return;
    if (persistTimer) window.clearTimeout(persistTimer);
    persistTimer = window.setTimeout(() => void persistSettings(), 450);
  }

  async function persistSettings() {
    const data = cloneSettings(settings);
    data.cropEnabled = false;
    data.compressionEnabled = false;
    data.resizeEnabled = false;
    data.transformEnabled = false;
    try {
      if (window.__TAURI__) {
        await window.__TAURI__.core.invoke("storage_save", { data });
      } else {
        localStorage.setItem("kitova.image-toolkit.settings", JSON.stringify(data));
      }
    } catch {
      showNotice("设置未能保存到本地", "err");
    }
  }

  async function hydrateSettings() {
    hydrating = true;
    try {
      let stored: unknown = null;
      if (window.__TAURI__) {
        stored = await window.__TAURI__.core.invoke("storage_load");
      } else {
        const raw = localStorage.getItem("kitova.image-toolkit.settings");
        stored = raw ? JSON.parse(raw) : null;
      }
      const restored = normalizeSettings(stored);
      restored.cropEnabled = false;
      restored.compressionEnabled = false;
      restored.resizeEnabled = false;
      restored.transformEnabled = false;
      Object.assign(settings, restored);
    } catch {
      Object.assign(settings, {
        ...structuredClone(DEFAULT_SETTINGS),
        cropEnabled: false,
        compressionEnabled: false,
        resizeEnabled: false,
        transformEnabled: false,
      });
    } finally {
      hydrating = false;
    }
  }

  watch(
    settings,
    () => {
      if (!hydrating) {
        settingsRevision.value += 1;
        scheduleLivePreview();
      }
      schedulePersist();
    },
    { deep: true },
  );

  function revokeLivePreview(item: ImageAsset) {
    if (item.livePreview) URL.revokeObjectURL(item.livePreview.url);
    item.livePreview = null;
  }

  function invalidateLivePreview() {
    previewRequest += 1;
    livePreviewing.value = false;
    if (previewTimer) {
      window.clearTimeout(previewTimer);
      previewTimer = undefined;
    }
  }

  function scheduleLivePreview(delay = LIVE_PREVIEW_DELAY_MS) {
    if (previewTimer) window.clearTimeout(previewTimer);
    previewTimer = undefined;
    const request = ++previewRequest;
    const item = selected.value;
    if (!item || hydrating || queueLocked.value) {
      livePreviewing.value = false;
      return;
    }
    if (item.result?.settingsRevision === settingsRevision.value) {
      livePreviewing.value = false;
      return;
    }

    const revision = settingsRevision.value;
    const snapshot = cloneSettings(settings);
    livePreviewing.value = true;
    previewTimer = window.setTimeout(() => {
      previewTimer = undefined;
      void generateLivePreview(item, revision, snapshot, request);
    }, delay);
  }

  async function generateLivePreview(
    item: ImageAsset,
    revision: number,
    snapshot: ImageSettings,
    request: number,
  ) {
    try {
      const preview = await processImage(
        item.file,
        snapshot,
        0,
        revision,
        undefined,
        LIVE_PREVIEW_LIMIT,
      );
      if (
        request !== previewRequest ||
        revision !== settingsRevision.value ||
        selectedId.value !== item.id ||
        !images.value.includes(item)
      ) {
        URL.revokeObjectURL(preview.url);
        return;
      }
      revokeLivePreview(item);
      item.livePreview = preview;
    } catch (error) {
      if (request === previewRequest) {
        console.warn("图片实时预览生成失败", error);
      }
    } finally {
      if (request === previewRequest) livePreviewing.value = false;
    }
  }

  function isImageFile(file: File): boolean {
    return file.type.startsWith("image/") || ACCEPTED_EXTENSIONS.test(file.name);
  }

  async function addFiles(files: File[]) {
    if (processing.value) {
      showNotice("正在处理图片，请稍候", "muted");
      return;
    }
    if (importing.value) {
      showNotice("正在导入图片，请稍候", "muted");
      return;
    }
    const candidates = files.filter(isImageFile);
    if (!candidates.length) {
      showNotice("没有找到可导入的图片文件", "err");
      return;
    }
    const remaining = MAX_IMAGE_COUNT - images.value.length;
    if (remaining <= 0) {
      showNotice(`一次最多处理 ${MAX_IMAGE_COUNT} 张图片`, "err");
      return;
    }
    const accepted = candidates.slice(0, remaining);
    const rejectedForSize = accepted.filter((file) => file.size > MAX_IMAGE_BYTES).length;
    importing.value = true;
    let added = 0;
    let failed = 0;

    for (const file of accepted) {
      if (file.size > MAX_IMAGE_BYTES) continue;
      const previewUrl = URL.createObjectURL(file);
      try {
        const loaded = await loadImageSource(file);
        const width = loaded.width;
        const height = loaded.height;
        loaded.close();
        if (!width || !height) throw new Error("图片尺寸为空");
        const id = crypto.randomUUID();
        images.value.push({
          id,
          file,
          name: file.name,
          previewUrl,
          width,
          height,
          size: file.size,
          type: file.type,
          selected: true,
          status: "ready",
          error: "",
          result: null,
          livePreview: null,
        });
        if (!selectedId.value) {
          selectedId.value = id;
          syncCropToImage(images.value[images.value.length - 1] ?? null);
        }
        added += 1;
      } catch (error) {
        URL.revokeObjectURL(previewUrl);
        failed += 1;
        console.error("导入图片失败", file.name, error);
      }
    }
    importing.value = false;
    scheduleLivePreview();
    const pieces = [`已导入 ${added} 张图片`];
    if (rejectedForSize) pieces.push(`${rejectedForSize} 张超过 80 MB`);
    if (failed) pieces.push(`${failed} 张无法读取`);
    if (candidates.length > remaining) pieces.push(`队列上限 ${MAX_IMAGE_COUNT} 张`);
    showNotice(pieces.join("，"), failed || rejectedForSize ? "muted" : "ok");
  }

  function selectImage(id: string) {
    selectedId.value = id;
    syncCropToImage(images.value.find((item) => item.id === id) ?? null);
    scheduleLivePreview();
  }

  function toggleSelected(id: string) {
    const item = images.value.find((image) => image.id === id);
    if (item) item.selected = !item.selected;
  }

  function selectAll(value: boolean) {
    for (const item of images.value) item.selected = value;
  }

  function revokeResult(item: ImageAsset) {
    if (item.result) URL.revokeObjectURL(item.result.url);
    item.result = null;
  }

  function removeImage(id: string) {
    if (queueLocked.value) {
      showNotice(
        processing.value ? "正在处理图片，暂时不能移除" : "正在导入图片，请稍候",
        "muted",
      );
      return;
    }
    const index = images.value.findIndex((item) => item.id === id);
    if (index < 0) return;
    const [item] = images.value.splice(index, 1);
    URL.revokeObjectURL(item.previewUrl);
    revokeResult(item);
    revokeLivePreview(item);
    if (selectedId.value === id) {
      const fallback = images.value[Math.min(index, images.value.length - 1)] ?? null;
      selectedId.value = fallback?.id ?? "";
      syncCropToImage(fallback);
      scheduleLivePreview();
    }
  }

  function clearAll() {
    if (queueLocked.value) {
      showNotice(
        processing.value ? "正在处理图片，暂时不能清空" : "正在导入图片，请稍候",
        "muted",
      );
      return;
    }
    for (const item of images.value) {
      URL.revokeObjectURL(item.previewUrl);
      revokeResult(item);
      revokeLivePreview(item);
    }
    images.value = [];
    selectedId.value = "";
    invalidateLivePreview();
    progress.done = 0;
    progress.total = 0;
    showNotice("图片队列已清空", "muted");
  }

  async function processImages(scope: "all" | "selected" = "all") {
    if (processing.value) return;
    if (importing.value) {
      showNotice("正在导入图片，请稍候", "muted");
      return;
    }
    const targets =
      scope === "selected"
        ? images.value.filter((item) => item.selected)
        : [...images.value];
    if (!targets.length) {
      showNotice(scope === "selected" ? "请先勾选要处理的图片" : "请先导入图片", "err");
      return;
    }
    invalidateLivePreview();
    processing.value = true;
    progress.done = 0;
    progress.total = targets.length;
    const revision = settingsRevision.value;
    const snapshot = cloneSettings(settings);
    let ok = 0;
    let failed = 0;

    try {
      for (const item of targets) {
        item.status = "processing";
        item.error = "";
        try {
          revokeResult(item);
          const result = await processImage(
            item.file,
            snapshot,
            images.value.indexOf(item),
            revision,
          );
          item.result = result;
          item.status = "done";
          ok += 1;
        } catch (error) {
          item.status = "error";
          item.error = errorMessage(error);
          failed += 1;
        }
        progress.done += 1;
        await new Promise<void>((resolve) => window.setTimeout(resolve, 0));
      }
    } finally {
      processing.value = false;
    }

    if (selectedId.value && !images.value.some((item) => item.id === selectedId.value)) {
      selectedId.value = images.value[0]?.id ?? "";
    }
    if (failed) showNotice(`处理完成：成功 ${ok} 张，失败 ${failed} 张`, "err", 4800);
    else showNotice(`已处理 ${ok} 张图片`, "ok");
    scheduleLivePreview(40);
  }

  async function exportSelected() {
    const results = selectedResults.value;
    if (!results.length) {
      showNotice("没有可导出的已处理图片", "err");
      return;
    }
    if (results.some((result) => result.settingsRevision !== settingsRevision.value)) {
      showNotice("选中图片中有旧结果，请先重新处理再导出", "err");
      return;
    }
    try {
      const mode = await saveImageBatch(results);
      if (mode === "cancelled") showNotice("已取消导出", "muted");
      else if (mode === "zip") showNotice(`已导出 ${results.length} 张图片的 ZIP`, "ok");
      else showNotice(`已导出 ${results.length} 张图片`, "ok");
    } catch (error) {
      showNotice(`导出失败：${errorMessage(error)}`, "err", 5000);
    }
  }

  function updateCrop(crop: CropRect) {
    settings.crop = constrainCropToAspect(
      crop,
      settings.cropAspect,
      selected.value?.width ?? 1,
      selected.value?.height ?? 1,
    );
  }

  function syncCropToImage(image: ImageAsset | null) {
    if (!image || !settings.cropEnabled || settings.cropAspect === "free") return;
    settings.crop = constrainCropToAspect(
      settings.crop,
      settings.cropAspect,
      image.width,
      image.height,
    );
  }

  function chooseCropAspect(aspect: CropAspect) {
    settings.cropAspect = aspect;
    settings.crop = selected.value
      ? centeredCropForAspect(aspect, selected.value.width, selected.value.height)
      : { x: 0, y: 0, width: 1, height: 1 };
  }

  function resetCrop() {
    settings.cropAspect = "free";
    settings.crop = { x: 0, y: 0, width: 1, height: 1 };
  }

  function applyActionPreset(featureId: string) {
    if (featureId === "convert-images") {
      Object.assign(settings, {
        format: "webp",
        compressionEnabled: false,
        resizeEnabled: false,
        transformEnabled: false,
        compressionLevel: "custom",
        quality: 0.86,
        resizeMode: "none",
        rotation: 0,
        flipX: false,
        flipY: false,
        cropEnabled: false,
        watermarkEnabled: false,
      });
    } else if (featureId === "resize-images") {
      Object.assign(settings, {
        format: "keep",
        compressionEnabled: false,
        resizeEnabled: true,
        transformEnabled: false,
        resizeMode: "long-edge",
        resizeLongEdge: 1920,
        rotation: 0,
        flipX: false,
        flipY: false,
        cropEnabled: false,
        watermarkEnabled: false,
      });
    } else if (featureId === "crop-images") {
      Object.assign(settings, {
        format: "keep",
        compressionEnabled: false,
        resizeEnabled: false,
        transformEnabled: false,
        resizeMode: "none",
        rotation: 0,
        flipX: false,
        flipY: false,
        cropEnabled: true,
        watermarkEnabled: false,
      });
      chooseCropAspect("1:1");
    } else if (featureId === "watermark-images") {
      Object.assign(settings, {
        format: "keep",
        compressionEnabled: false,
        resizeEnabled: false,
        transformEnabled: false,
        resizeMode: "none",
        rotation: 0,
        flipX: false,
        flipY: false,
        cropEnabled: false,
        watermarkEnabled: true,
      });
    }
  }

  function resetSettings() {
    Object.assign(settings, structuredClone(DEFAULT_SETTINGS));
    showNotice("已恢复默认设置", "muted");
  }

  watch(
    () => settings.cropEnabled,
    (enabled) => {
      if (enabled) syncCropToImage(selected.value);
    },
  );

  onBeforeUnmount(() => {
    if (noticeTimer) window.clearTimeout(noticeTimer);
    if (persistTimer) window.clearTimeout(persistTimer);
    invalidateLivePreview();
    void persistSettings();
    for (const item of images.value) {
      URL.revokeObjectURL(item.previewUrl);
      if (item.result) URL.revokeObjectURL(item.result.url);
      if (item.livePreview) URL.revokeObjectURL(item.livePreview.url);
    }
  });

  return {
    images,
    settings,
    selected,
    selectedId,
    selectedLivePreview,
    selectedDisplayResult,
    selectedDisplayIsLivePreview,
    selectedDisplayIsStale,
    selectedCount,
    doneCount,
    errorCount,
    totalInputSize,
    totalOutputSize,
    resultChange,
    selectedResults,
    selectedCropPixels,
    processing,
    importing,
    dirty,
    livePreviewing,
    notice,
    noticeTone,
    progress,
    queueLocked,
    canAdd,
    canProcess,
    canExport,
    qualityEnabled,
    accept: IMAGE_ACCEPT,
    hydrateSettings,
    addFiles,
    selectImage,
    toggleSelected,
    selectAll,
    removeImage,
    clearAll,
    processImages,
    exportSelected,
    updateCrop,
    chooseCropAspect,
    resetCrop,
    applyActionPreset,
    resetSettings,
    showNotice,
  };
}
