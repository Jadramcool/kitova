export type TransformCategory = "编码" | "解析" | "生成" | "命名";

export type TransformId =
  | "base64-encode"
  | "base64-decode"
  | "url-encode"
  | "url-decode"
  | "html-escape"
  | "html-unescape"
  | "sha256"
  | "jwt-decode"
  | "url-parse"
  | "timestamp-to-date"
  | "date-to-timestamp"
  | "uuid"
  | "naming";

export interface TransformDefinition {
  id: TransformId;
  name: string;
  category: TransformCategory;
  badge: string;
  description: string;
  placeholder: string;
  outputLabel: string;
  generates?: boolean;
  run: (input: string) => string | Promise<string>;
}
