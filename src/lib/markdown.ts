import MarkdownIt from "markdown-it";

export interface MarkdownEdit {
  value: string;
  selectionStart: number;
  selectionEnd: number;
}

const md = new MarkdownIt({
  html: false,
  breaks: true,
  linkify: true,
  typographer: false,
});

const defaultValidateLink = md.validateLink.bind(md);
md.validateLink = (url: string) => {
  const normalized = url.replace(/[\u0000-\u0020]+/g, "").toLowerCase();
  if (/^(javascript|vbscript|data|file):/.test(normalized)) return false;
  return defaultValidateLink(url);
};

// 预览不加载任何外部/内联图片；速记截图走独立附件区，避免 Markdown 远程图片跟踪。
md.renderer.rules.image = (tokens, index) => {
  const alt = tokens[index].content || "图片";
  return `<span class="md-image-placeholder">图片：${md.utils.escapeHtml(alt)}</span>`;
};

const defaultLinkOpen = md.renderer.rules.link_open;
md.renderer.rules.link_open = (tokens, index, options, env, self) => {
  tokens[index].attrSet("rel", "noreferrer noopener");
  tokens[index].attrSet("target", "_blank");
  return defaultLinkOpen
    ? defaultLinkOpen(tokens, index, options, env, self)
    : self.renderToken(tokens, index, options);
};

export function renderMarkdown(source: string) {
  return md.render(source);
}

/** 列表摘要：去掉常见 Markdown 语法，只留可读文本。 */
export function markdownExcerpt(source: string, maxLength = 64) {
  const plain = source
    .replace(/```[\s\S]*?```/g, " 代码 ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/^#{1,6}\s+/gm, "")
    .replace(/^>\s?/gm, "")
    .replace(/^[-*+]\s+(?:\[[ xX]\]\s+)?/gm, "")
    .replace(/^\d+\.\s+/gm, "")
    .replace(/[*_~]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return plain.length > maxLength ? `${plain.slice(0, maxLength)}…` : plain;
}

export function wrapMarkdownSelection(
  value: string,
  start: number,
  end: number,
  prefix: string,
  suffix: string,
  placeholder: string,
): MarkdownEdit {
  const safeStart = Math.max(0, Math.min(start, value.length));
  const safeEnd = Math.max(safeStart, Math.min(end, value.length));
  const selected = value.slice(safeStart, safeEnd) || placeholder;
  const next = value.slice(0, safeStart) + prefix + selected + suffix + value.slice(safeEnd);
  const selectionStart = safeStart + prefix.length;
  return {
    value: next,
    selectionStart,
    selectionEnd: selectionStart + selected.length,
  };
}

export function prefixMarkdownLines(
  value: string,
  start: number,
  end: number,
  prefix: string,
  placeholder: string,
): MarkdownEdit {
  const safeStart = Math.max(0, Math.min(start, value.length));
  const safeEnd = Math.max(safeStart, Math.min(end, value.length));
  const lineStart = value.lastIndexOf("\n", Math.max(0, safeStart - 1)) + 1;
  const nextBreak = value.indexOf("\n", safeEnd);
  const lineEnd = nextBreak === -1 ? value.length : nextBreak;
  const block = value.slice(lineStart, lineEnd) || placeholder;
  const lines = block.split("\n");
  const allPrefixed = lines.every((line) => line.startsWith(prefix));
  const transformed = (
    allPrefixed
      ? lines.map((line) => line.slice(prefix.length))
      : lines.map((line) => `${prefix}${line}`)
  ).join("\n");
  const next = value.slice(0, lineStart) + transformed + value.slice(lineEnd);
  return {
    value: next,
    selectionStart: lineStart,
    selectionEnd: lineStart + transformed.length,
  };
}
