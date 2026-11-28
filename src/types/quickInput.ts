/** 快捷面板与插件之间传递的稳定内容类型。 */
export const QUICK_INPUT_TYPES = ["text", "json", "files", "images"] as const;

export type QuickInputType = (typeof QUICK_INPUT_TYPES)[number];

export interface QuickInputFileMeta {
  name: string;
  mime: string;
  size: number;
}

/** `quick_input_stage` 返回的摘要；完整内容仍留在宿主内存。 */
export interface QuickInputDescriptor {
  id: string;
  types: QuickInputType[];
  textPreview: string | null;
  files: QuickInputFileMeta[];
  totalBytes: number;
}

export interface QuickInputStageFile {
  name: string;
  mime: string;
  data: string;
}

export interface QuickInputStageInput {
  text: string;
  files: QuickInputStageFile[];
}

/** 插件调用 `quick_input_take` 后拿到的一次性完整输入。 */
export interface QuickInputPayload {
  id: string;
  types: QuickInputType[];
  text: string | null;
  json: unknown;
  files: Array<QuickInputFileMeta & { data: string }>;
}
