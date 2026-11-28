/** 脚本运行窗口的数据形状，与 `src-tauri/src/script_runner.rs` 对应。 */

export type ScriptLanguage = "python" | "node" | "powershell";

export interface RuntimeInfo {
  id: ScriptLanguage;
  label: string;
  available: boolean;
  version: string;
  error: string;
}

export interface ScriptRunResult {
  language: ScriptLanguage;
  exitCode: number | null;
  stdout: string;
  stderr: string;
  durationMs: number;
  timedOut: boolean;
  cancelled: boolean;
  truncated: boolean;
  incompleteOutput: boolean;
}

export interface ScriptSession {
  running: boolean;
  elapsedMs: number;
  result: ScriptRunResult | null;
  error: string | null;
}
