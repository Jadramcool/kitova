export type UpdateStage =
  | "idle"
  | "checking"
  | "up-to-date"
  | "available"
  | "downloading"
  | "downloaded"
  | "installing"
  | "error";

/** 宿主 updater 状态（↔ src-tauri/src/updater.rs::UpdateStatus）。 */
export interface UpdateStatus {
  stage: UpdateStage;
  currentVersion: string;
  version: string | null;
  date: string | null;
  notes: string | null;
  downloadedBytes: number;
  contentLength: number | null;
  error: string | null;
}
