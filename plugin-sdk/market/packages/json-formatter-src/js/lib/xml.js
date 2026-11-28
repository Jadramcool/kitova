/**
 * JSON ↔ XML。
 *
 * 约定（转换是**有损**的，XML 表达不了 JSON 的全部类型差异）：
 * - 对象里以 `@` 开头的键 → 属性；
 * - `#text` 键 → 该元素的文本内容；
 * - 数组 → 同名子元素重复（元素名默认 `item`）；
 * - 不符合 XML 名称规则的键会被替换非法字符，必要时加 `n` 前缀；
 * - 反向解析时，文本能无损还原成数字 / 布尔才转换（`"01"` 这种保持字符串）。
 */

const NAME_SAFE = /[^A-Za-z0-9._-]/g;
const ENTITY = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&apos;" };

export class XmlError extends Error {
  constructor(message) {
    super(message);
    this.name = "XmlError";
  }
}

/** 让任意键名变成合法的 XML 名称。 */
export function safeXmlName(name) {
  let out = String(name == null ? "" : name).trim().replace(NAME_SAFE, "_");
  if (!out) return "n";
  if (/^[0-9.-]/.test(out)) out = "n" + out;
  return out;
}

export function escapeXmlText(value) {
  return String(value == null ? "" : value).replace(/[&<>]/g, function (c) {
    return ENTITY[c];
  });
}

export function escapeXmlAttr(value) {
  return String(value == null ? "" : value).replace(/[&<>"']/g, function (c) {
    return ENTITY[c];
  });
}

export function decodeXmlEntities(text) {
  return String(text).replace(/&(#x?[0-9a-fA-F]+|[a-zA-Z]+);/g, function (all, body) {
    if (body[0] === "#") {
      const code = body[1] === "x" || body[1] === "X" ? parseInt(body.slice(2), 16) : parseInt(body.slice(1), 10);
      return Number.isFinite(code) && code > 0 ? String.fromCodePoint(code) : all;
    }
    const named = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };
    return Object.prototype.hasOwnProperty.call(named, body) ? named[body] : all;
  });
}

function scalarText(value) {
  if (value === null) return "";
  return String(value);
}

/**
 * @param {unknown} value
 * @param {{rootName?: string, indent?: number, itemName?: string,
 *          attributePrefix?: string, textKey?: string, declaration?: boolean}} options
 */
export function toXml(value, options) {
  const opts = options || {};
  const rootName = safeXmlName(opts.rootName || "root");
  const itemName = safeXmlName(opts.itemName || "item");
  const indent = opts.indent === undefined ? 2 : Number(opts.indent) || 0;
  const attrPrefix = opts.attributePrefix || "@";
  const textKey = opts.textKey || "#text";
  const pad = " ".repeat(indent);

  function render(name, node, depth) {
    const ind = pad.repeat(depth);
    if (node === null || node === undefined) return ind + "<" + name + "/>";
    if (Array.isArray(node)) {
      if (!node.length) return ind + "<" + name + "/>";
      const inner = node.map(function (item) {
        return render(itemName, item, depth + 1);
      });
      return ind + "<" + name + ">\n" + inner.join("\n") + "\n" + ind + "</" + name + ">";
    }
    if (typeof node === "object") {
      const attrNames = Object.keys(node).filter(function (k) {
        return k.indexOf(attrPrefix) === 0 && k.length > attrPrefix.length;
      });
      let attrText = "";
      for (const k of attrNames) {
        attrText += " " + safeXmlName(k.slice(attrPrefix.length)) + '="' + escapeXmlAttr(node[k]) + '"';
      }
      const childKeys = Object.keys(node).filter(function (k) {
        return k.indexOf(attrPrefix) !== 0 && k !== textKey;
      });
      const hasText = Object.prototype.hasOwnProperty.call(node, textKey);
      if (!childKeys.length && !hasText) return ind + "<" + name + attrText + "/>";
      if (!childKeys.length) {
        return ind + "<" + name + attrText + ">" + escapeXmlText(node[textKey]) + "</" + name + ">";
      }
      const inner = childKeys.map(function (k) {
        return render(safeXmlName(k), node[k], depth + 1);
      });
      if (hasText) inner.unshift(ind + pad + escapeXmlText(node[textKey]));
      return ind + "<" + name + attrText + ">\n" + inner.join("\n") + "\n" + ind + "</" + name + ">";
    }
    return ind + "<" + name + ">" + escapeXmlText(scalarText(node)) + "</" + name + ">";
  }

  const body = render(rootName, value, 0);
  return opts.declaration === false ? body : '<?xml version="1.0" encoding="UTF-8"?>\n' + body;
}

/** 文本能无损还原成数字才转数字 —— "01" / "1.50" 这类保持字符串。 */
function coerceScalar(text) {
  const t = String(text);
  if (t === "true") return true;
  if (t === "false") return false;
  if (t !== "" && String(Number(t)) === t) return Number(t);
  return t;
}

function elementToValue(node, attrPrefix) {
  const text = node.texts.join("").trim();
  const attrKeys = Object.keys(node.attrs);
  const hasChildren = node.children.length > 0;
  if (!hasChildren && !attrKeys.length) {
    if (node.selfClosing) return null;
    return coerceScalar(text);
  }

  const out = {};
  for (const k of attrKeys) out[attrPrefix + k] = coerceScalar(node.attrs[k]);
  if (hasChildren) {
    const grouped = {};
    for (const child of node.children) {
      const v = elementToValue(child, attrPrefix);
      if (!Object.prototype.hasOwnProperty.call(grouped, child.name)) grouped[child.name] = v;
      else if (Array.isArray(grouped[child.name]) && grouped[child.name].__repeat) grouped[child.name].push(v);
      else grouped[child.name] = Object.assign([grouped[child.name], v], { __repeat: true });
    }
    for (const k of Object.keys(grouped)) {
      const v = grouped[k];
      out[k] = Array.isArray(v) && v.__repeat ? Array.from(v) : v;
    }
  }
  if (text !== "") out["#text"] = coerceScalar(text);
  return out;
}

/**
 * @param {string} text
 * @param {{attributePrefix?: string}} options
 * @returns {{[key: string]: unknown}} 以根元素名为键的对象
 */
export function fromXml(text, options) {
  const opts = options || {};
  const attrPrefix = opts.attributePrefix || "@";
  const src = String(text == null ? "" : text).replace(/^\uFEFF/, "");
  let i = 0;
  let lineNo = 1;

  function error(message) {
    throw new XmlError("第 " + lineNo + " 行：" + message);
  }

  function countLines(from, to) {
    for (let k = from; k < to; k++) if (src.charCodeAt(k) === 10) lineNo++;
  }

  function skipMisc() {
    for (;;) {
      while (i < src.length && /\s/.test(src[i])) i++;
      if (src.startsWith("<?", i)) {
        const end = src.indexOf("?>", i);
        if (end < 0) error("XML 声明没有闭合");
        countLines(i, end);
        i = end + 2;
        continue;
      }
      if (src.startsWith("<!--", i)) {
        const end = src.indexOf("-->", i);
        if (end < 0) error("注释没有闭合");
        countLines(i, end);
        i = end + 3;
        continue;
      }
      if (src.startsWith("<!DOCTYPE", i)) {
        const end = src.indexOf(">", i);
        if (end < 0) error("DOCTYPE 没有闭合");
        countLines(i, end);
        i = end + 1;
        continue;
      }
      return;
    }
  }

  function parseElement() {
    skipMisc();
    if (src[i] !== "<") error("这里应该是元素的开始标签");
    const _startLine = lineNo;
    i++;
    const nameStart = i;
    while (i < src.length && !/[\s/>]/.test(src[i])) i++;
    const name = src.slice(nameStart, i);
    if (!name) error("开始标签缺少元素名");
    const node = { name: name, attrs: {}, children: [], texts: [] };

    for (;;) {
      while (i < src.length && /\s/.test(src[i])) i++;
      if (src.startsWith("/>", i)) {
        i += 2;
        node.selfClosing = true;
        return node;
      }
      if (src[i] === ">") {
        i++;
        break;
      }
      const attrStart = i;
      while (i < src.length && !/[\s=/>]/.test(src[i])) i++;
      const attrName = src.slice(attrStart, i);
      if (!attrName) error("<" + name + "> 的属性名缺失");
      while (i < src.length && /\s/.test(src[i])) i++;
      if (src[i] !== "=") error("属性 " + attrName + " 缺少 =");
      i++;
      while (i < src.length && /\s/.test(src[i])) i++;
      const quote = src[i];
      if (quote !== '"' && quote !== "'") error("属性 " + attrName + " 的值必须加引号");
      const valueEnd = src.indexOf(quote, i + 1);
      if (valueEnd < 0) error("属性 " + attrName + " 的值没有闭合");
      node.attrs[attrName] = decodeXmlEntities(src.slice(i + 1, valueEnd));
      countLines(i, valueEnd);
      i = valueEnd + 1;
    }

    for (;;) {
      if (i >= src.length) error("<" + name + "> 缺少结束标签 </" + name + ">");
      if (src.startsWith("</", i)) {
        const end = src.indexOf(">", i);
        if (end < 0) error("结束标签没有闭合");
        const closeName = src.slice(i + 2, end).trim();
        if (closeName !== name) error("结束标签 </" + closeName + "> 与 <" + name + "> 不匹配");
        countLines(i, end);
        i = end + 1;
        return node;
      }
      if (src.startsWith("<![CDATA[", i)) {
        const end = src.indexOf("]]>", i);
        if (end < 0) error("CDATA 段没有闭合");
        node.texts.push(src.slice(i + 9, end));
        countLines(i, end);
        i = end + 3;
        continue;
      }
      if (src.startsWith("<!--", i)) {
        const end = src.indexOf("-->", i);
        if (end < 0) error("注释没有闭合");
        countLines(i, end);
        i = end + 3;
        continue;
      }
      if (src[i] === "<") {
        node.children.push(parseElement());
        continue;
      }
      const next = src.indexOf("<", i);
      const stop = next < 0 ? src.length : next;
      node.texts.push(decodeXmlEntities(src.slice(i, stop)));
      countLines(i, stop);
      i = stop;
    }
  }

  skipMisc();
  if (i >= src.length) error("没有找到任何 XML 元素");
  if (src[i] !== "<") error("根节点之前出现了文本内容");
  const root = parseElement();
  skipMisc();
  if (i < src.length) {
    lineNo = startLineSafely(src, i);
    throw new XmlError("第 " + lineNo + " 行：根元素之后还有多余内容（只支持单个根节点）");
  }
  const wrapped = {};
  wrapped[root.name] = elementToValue(root, attrPrefix);
  return wrapped;
}

function startLineSafely(text, index) {
  let line = 1;
  for (let k = 0; k < index && k < text.length; k++) if (text.charCodeAt(k) === 10) line++;
  return line;
}
