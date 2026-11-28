export type OutputFormat = "keep" | "png" | "jpeg" | "webp";
export type ResizeMode = "none" | "percent" | "long-edge" | "exact";
export type ResizeFit = "contain" | "cover" | "stretch";
export type CropAspect = "free" | "1:1" | "4:3" | "3:2" | "16:9" | "9:16";
export type WatermarkPosition =
  | "top-left"
  | "top"
  | "top-right"
  | "left"
  | "center"
  | "right"
  | "bottom-left"
  | "bottom"
  | "bottom-right";
export type NamingMode = "suffix" | "template" | "sequence";
export type ImageStatus = "ready" | "processing" | "done" | "error";
export type CompressionLevel = "light" | "balanced" | "strong" | "extreme" | "custom";

export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ImageSettings {
  format: OutputFormat;
  compressionEnabled: boolean;
  compressionLevel: CompressionLevel;
  quality: number;
  resizeEnabled: boolean;
  resizeMode: ResizeMode;
  resizePercent: number;
  resizeLongEdge: number;
  resizeWidth: number;
  resizeHeight: number;
  resizeFit: ResizeFit;
  allowUpscale: boolean;
  backgroundColor: string;
  transformEnabled: boolean;
  rotation: 0 | 90 | 180 | 270;
  flipX: boolean;
  flipY: boolean;
  cropEnabled: boolean;
  cropAspect: CropAspect;
  crop: CropRect;
  watermarkEnabled: boolean;
  watermarkText: string;
  watermarkPosition: WatermarkPosition;
  watermarkOpacity: number;
  watermarkScale: number;
  watermarkColor: string;
  namingMode: NamingMode;
  nameSuffix: string;
  nameTemplate: string;
  sequenceStart: number;
}

export interface ProcessedImage {
  blob: Blob;
  url: string;
  width: number;
  height: number;
  size: number;
  format: string;
  name: string;
  settingsRevision: number;
}

export interface ImageAsset {
  id: string;
  file: File;
  name: string;
  previewUrl: string;
  width: number;
  height: number;
  size: number;
  type: string;
  selected: boolean;
  status: ImageStatus;
  error: string;
  result: ProcessedImage | null;
  livePreview: ProcessedImage | null;
}

export const DEFAULT_SETTINGS: ImageSettings = {
  format: "keep",
  compressionEnabled: false,
  compressionLevel: "balanced",
  quality: 0.8,
  resizeEnabled: false,
  resizeMode: "none",
  resizePercent: 100,
  resizeLongEdge: 1920,
  resizeWidth: 1920,
  resizeHeight: 1080,
  resizeFit: "contain",
  allowUpscale: false,
  backgroundColor: "#ffffff",
  transformEnabled: false,
  rotation: 0,
  flipX: false,
  flipY: false,
  cropEnabled: false,
  cropAspect: "free",
  crop: { x: 0, y: 0, width: 1, height: 1 },
  watermarkEnabled: false,
  watermarkText: "Kitova",
  watermarkPosition: "bottom-right",
  watermarkOpacity: 0.7,
  watermarkScale: 4,
  watermarkColor: "#ffffff",
  namingMode: "suffix",
  nameSuffix: "-min",
  nameTemplate: "{name}-{width}x{height}",
  sequenceStart: 1,
};

export const IMAGE_ACCEPT = "image/png,image/jpeg,image/webp,image/gif,image/bmp,image/svg+xml";
export const MAX_IMAGE_COUNT = 100;
export const MAX_IMAGE_BYTES = 80 * 1024 * 1024;

export const COMPRESSION_LEVEL_QUALITY: Record<
  Exclude<CompressionLevel, "custom">,
  number
> = {
  light: 0.92,
  balanced: 0.8,
  strong: 0.65,
  extreme: 0.5,
};
