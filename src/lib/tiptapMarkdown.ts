import StarterKit from "@tiptap/starter-kit";
import Link from "@tiptap/extension-link";
import { Markdown } from "@tiptap/markdown";

export function safeTiptapUrl(url: string, defaultValidate: (url: string) => boolean) {
  const normalized = url.replace(/[\u0000-\u0020]+/g, "").toLowerCase();
  if (!normalized || normalized.startsWith("//")) return false;
  const schemeMatch = normalized.match(/^([a-z][a-z\d+.-]*):/);
  if (schemeMatch) {
    const scheme = schemeMatch[1];
    if (scheme !== "http" && scheme !== "https" && scheme !== "mailto") return false;
  }
  return defaultValidate(url);
}

/** 即时编辑器与测试共用的 Markdown 扩展配置。 */
export function createTiptapMarkdownExtensions() {
  return [
    StarterKit.configure({
      link: false,
      heading: { levels: [1, 2, 3] },
    }),
    Link.configure({
      openOnClick: false,
      autolink: true,
      linkOnPaste: true,
      markdownLinks: true,
      HTMLAttributes: { rel: "noreferrer noopener" },
      isAllowedUri: (url, { defaultValidate }) => safeTiptapUrl(url, defaultValidate),
    }),
    Markdown.configure({
      indentation: { style: "space", size: 2 },
    }),
  ];
}
