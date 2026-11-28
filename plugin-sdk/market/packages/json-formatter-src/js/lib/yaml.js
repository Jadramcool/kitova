/**
 * JSON ↔ YAML（常用子集）。
 *
 * 生成的一侧尽量规范：字符串按需加双引号（JSON 的双引号转义同时也是合法的
 * YAML 双引号转义），多行文本走 `|` 块标量，空容器写 `{}` / `[]`。
 *
 * 解析的一侧只覆盖手写配置里真正常见的写法，遇到不支持的语法会**明确报错**
 * 而不是猜：流式写法（`{a: 1}` / `[1, 2]`）、锚点别名（`&` / `*`）、
 * 多文档（第二份 `---` 起）都在此列。
 */

export class YamlError extends Error {
  constructor(message) {
    super(message);
    this.name = "YamlError";
  }
}

const AMBIGUOUS_SCALAR = new RegExp(
  "^(?:|~|null|Null|NULL|true|True|TRUE|false|False|FALSE|yes|no|on|off|" +
    "[-+]?(?:\\d+(?:\\.\\d*)?|\\.\\d+)(?:[eE][-+]?\\d+)?|" +
    "[-+]?\\.(?:inf|Inf|INF)|\\.(?:nan|NaN|NAN))$",
);
const NEEDS_QUOTE_START = /^[-?:,\[\]{}#&*!|>'"%@`]/;

function quoteString(text) {
  // JSON.stringify 产生的转义集合是 YAML 双引号标量的子集，直接复用最稳。
  return JSON.stringify(text);
}

export function yamlScalarString(value) {
  const text = String(value);
  if (text === "") return '""';
  if (/\n$/.test(text) && text.length > 1) {
    // 结尾换行的多行文本用块标量表达，避免出现 "\n" 字面量
    return null;
  }
  if (/[\n\t]/.test(text)) {
    return text.indexOf("\n") >= 0 ? null : quoteString(text);
  }
  if (AMBIGUOUS_SCALAR.test(text)) return quoteString(text);
  if (/^\s|\s$/.test(text)) return quoteString(text);
  if (NEEDS_QUOTE_START.test(text)) return quoteString(text);
  if (/:\s|\s#/.test(text)) return quoteString(text);
  return text;
}

function blockString(text, pad, depthPad) {
  const body = text.replace(/\n$/, "");
  const lines = body.split("\n");
  const header = /\n$/.test(text) ? "|" : "|-";
  const innerPad = pad + depthPad;
  return header + "\n" + lines.map(function (line) {
    return line === "" ? "" : innerPad + line;
  }).join("\n");
}

/**
 * @param {unknown} value
 * @param {{indent?: number}} options
 */
export function toYaml(value, options) {
  const opts = options || {};
  const indent = Number(opts.indent) || 2;
  const pad = " ".repeat(indent);

  function renderKey(key) {
    const text = String(key);
    if (text !== "" && !AMBIGUOUS_SCALAR.test(text) && !NEEDS_QUOTE_START.test(text) &&
        !/[:#\s]/.test(text)) {
      return text;
    }
    return quoteString(text);
  }

  function inline(value2) {
    if (value2 === null) return "null";
    if (typeof value2 === "string") return yamlScalarString(value2);
    if (typeof value2 === "number" || typeof value2 === "boolean") return String(value2);
    if (typeof value2 === "undefined") return "null";
    if (Array.isArray(value2)) return value2.length ? null : "[]";
    if (typeof value2 === "object") return Object.keys(value2).length ? null : "{}";
    return quoteString(String(value2));
  }

  function render(node, depth, out) {
    const currentPad = pad.repeat(depth);
    if (Array.isArray(node)) {
      for (const item of node) {
        const flat = inline(item);
        if (flat !== null) {
          out.push(currentPad + "- " + flat);
          continue;
        }
        if (typeof item === "string") {
          out.push(currentPad + "- " + blockString(item, currentPad, pad));
          continue;
        }
        out.push(currentPad + "-");
        render(item, depth + 1, out);
      }
      return;
    }
    for (const key of Object.keys(node)) {
      const keyText = currentPad + renderKey(key) + ":";
      const val = node[key];
      const flat = inline(val);
      if (flat !== null) {
        out.push(keyText + " " + flat);
        continue;
      }
      if (typeof val === "string") {
        out.push(keyText + " " + blockString(val, currentPad, pad));
        continue;
      }
      out.push(keyText);
      render(val, depth + 1, out);
    }
  }

  const rootInline = inline(value);
  if (rootInline !== null) return rootInline + "\n";
  const lines = [];
  render(value, 0, lines);
  return lines.join("\n") + "\n";
}

function indentOf(line) {
  let n = 0;
  while (n < line.length && line[n] === " ") n++;
  return n;
}

function stripComment(line) {
  let quote = null;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quote) {
      if (quote === '"' && c === "\\") {
        i++;
        continue;
      }
      if (c === quote) quote = null;
      continue;
    }
    if (c === '"' || c === "'") {
      quote = c;
      continue;
    }
    if (c === "#" && (i === 0 || /\s/.test(line[i - 1]))) return line.slice(0, i);
  }
  return line;
}

function splitKeyValue(body) {
  let quote = null;
  for (let i = 0; i < body.length; i++) {
    const c = body[i];
    if (quote) {
      if (quote === '"' && c === "\\") {
        i++;
        continue;
      }
      if (c === quote) quote = null;
      continue;
    }
    if (c === '"' || c === "'") {
      quote = c;
      continue;
    }
    if (c === ":" && (i === body.length - 1 || body[i + 1] === " ")) {
      return { key: body.slice(0, i).trim(), rest: body.slice(i + 1).trim() };
    }
  }
  return null;
}

export function yamlParseScalar(text) {
  const t = String(text).trim();
  if (t === "") return null;
  if (t[0] === '"') {
    if (t[t.length - 1] !== '"') throw new YamlError("双引号字符串没有闭合：" + t);
    try {
      return JSON.parse(t);
    } catch {
      throw new YamlError("双引号字符串里有非法转义：" + t);
    }
  }
  if (t[0] === "'") {
    if (t[t.length - 1] !== "'") throw new YamlError("单引号字符串没有闭合：" + t);
    return t.slice(1, -1).replace(/''/g, "'");
  }
  if (t === "~" || t === "null" || t === "Null" || t === "NULL") return null;
  if (t === "true" || t === "True" || t === "TRUE") return true;
  if (t === "false" || t === "False" || t === "FALSE") return false;
  if (/^[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?$/.test(t)) return Number(t);
  if (t[0] === "{" || t[0] === "[") {
    throw new YamlError("暂不支持流式写法（" + t.slice(0, 12) + "…），请用缩进块写法");
  }
  if (t[0] === "&" || t[0] === "*") {
    throw new YamlError("暂不支持锚点 / 别名（" + t.slice(0, 12) + "）");
  }
  return t;
}

/**
 * @param {string} text
 * @returns {unknown}
 */
export function fromYaml(text) {
  const src = String(text == null ? "" : text).replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
  const lines = src.split("\n");
  let idx = 0;

  function isSkippable(line) {
    const t = line.trim();
    return t === "" || t[0] === "#" || t === "---" || t === "...";
  }

  function skipBlank() {
    while (idx < lines.length && isSkippable(lines[idx])) {
      if (lines[idx].trim() === "---" && idx > 0) {
        throw new YamlError("第 " + (idx + 1) + " 行：暂不支持多文档 YAML");
      }
      idx++;
    }
  }

  function currentIndent() {
    return indentOf(lines[idx]);
  }

  function parseBlock(indent) {
    skipBlank();
    if (idx >= lines.length) return null;
    const body = stripComment(lines[idx]).trimEnd();
    const rest = body.slice(indentOf(body));
    if (rest === "-" || rest.indexOf("- ") === 0) return parseSequence(indent);
    return parseMapping(indent);
  }

  function parseChild(parentIndent) {
    skipBlank();
    if (idx >= lines.length) return null;
    const nextIndent = currentIndent();
    if (nextIndent <= parentIndent) return null;
    return parseBlock(nextIndent);
  }

  function parseMapping(indent) {
    const out = {};
    for (;;) {
      skipBlank();
      if (idx >= lines.length) break;
      const line = lines[idx];
      if (line.indexOf("\t") >= 0 && indentOf(line) === 0 && line.trim().indexOf("\t") === 0) {
        throw new YamlError("第 " + (idx + 1) + " 行：YAML 缩进不能用 Tab");
      }
      const ind = indentOf(line);
      if (ind < indent) break;
      if (ind > indent) throw new YamlError("第 " + (idx + 1) + " 行：缩进不一致");
      const body = stripComment(line).trimEnd();
      const content = body.slice(ind);
      if (content.indexOf("- ") === 0 || content === "-") break;
      const pair = splitKeyValue(content);
      if (!pair) throw new YamlError("第 " + (idx + 1) + " 行：不是 key: value 形式");
      const key = pair.key.length > 1 && /^["']/.test(pair.key) ? yamlParseScalar(pair.key) : pair.key;
      if (pair.rest === "") {
        idx++;
        const child = parseChild(ind);
        out[key] = child === null ? null : child;
        continue;
      }
      if (/^[|>]/.test(pair.rest)) {
        out[key] = parseBlockScalar(pair.rest, ind);
        continue;
      }
      out[key] = yamlParseScalar(pair.rest);
      idx++;
    }
    return out;
  }

  function parseSequence(indent) {
    const out = [];
    for (;;) {
      skipBlank();
      if (idx >= lines.length) break;
      const ind = currentIndent();
      if (ind !== indent) {
        if (ind > indent) throw new YamlError("第 " + (idx + 1) + " 行：缩进不一致");
        break;
      }
      const content = stripComment(lines[idx]).trimEnd().slice(ind);
      if (content !== "-" && content.indexOf("- ") !== 0) break;
      const rest = content === "-" ? "" : content.slice(2).trim();
      if (rest === "") {
        idx++;
        const child = parseChild(ind);
        out.push(child === null ? null : child);
        continue;
      }
      const pair = splitKeyValue(rest);
      if (pair && !/^["']/.test(rest)) {
        // 把 "- k: v" 改写成缩进后的映射行，复用 Mapping 解析
        lines[idx] = " ".repeat(ind + 2) + rest;
        out.push(parseMapping(ind + 2));
        continue;
      }
      out.push(yamlParseScalar(rest));
      idx++;
    }
    return out;
  }

  function parseBlockScalar(header, indent) {
    const folded = header[0] === ">";
    const chomp = header.indexOf("-") >= 0 ? "strip" : header.indexOf("+") >= 0 ? "keep" : "clip";
    idx++;
    const collected = [];
    let blockIndent = -1;
    while (idx < lines.length) {
      const line = lines[idx];
      if (line.trim() === "") {
        collected.push("");
        idx++;
        continue;
      }
      const ind = indentOf(line);
      if (ind <= indent) break;
      if (blockIndent < 0) blockIndent = ind;
      collected.push(line.slice(Math.min(blockIndent, ind)));
      idx++;
    }
    while (collected.length && collected[collected.length - 1] === "") collected.pop();
    let text = folded ? collected.join(" ").replace(/\s+/g, " ").trim() : collected.join("\n");
    if (chomp === "keep") text += "\n";
    else if (chomp === "clip") text = collected.length ? text : "";
    return text;
  }

  skipBlank();
  if (idx >= lines.length) return null;
  const value = parseBlock(currentIndent());
  skipBlank();
  if (idx < lines.length) {
    throw new YamlError("第 " + (idx + 1) + " 行：无法解析的内容");
  }
  return value;
}
