/**
 * JSON 核心算法：校验（带行列定位）、格式化、压缩、排序、转义、统计。
 *
 * 为什么自己写校验器而不是只靠 JSON.parse：
 * 1. 原生报错是英文、只给一个字符 offset，中文用户定位成本高；
 * 2. 需要在解析前拿到数字字面量原文 —— JSON.parse 会把字面量转成 double，
 *    超出 2^53 的整数会被悄悄改掉，导出时就成了另一个数。
 *
 * 本文件不碰 DOM、不调宿主命令，全是纯函数，便于用 vitest 直接测。
 */

const WS = new Set([" ", "\t", "\n", "\r"]);
const MAX_DEPTH = 512;

export class JsonSyntaxError extends Error {
  constructor(message, index, text) {
    const pos = locate(text, index);
    super("第 " + pos.line + " 行第 " + pos.column + " 列：" + message);
    this.name = "JsonSyntaxError";
    this.detail = message;
    this.index = index;
    this.line = pos.line;
    this.column = pos.column;
    this.lineText = pos.lineText;
  }
}

/** index → { line, column, lineText }，行列从 1 开始。 */
export function locate(text, index) {
  const at = Math.max(0, Math.min(index, text.length));
  let line = 1;
  let lineStart = 0;
  for (let i = 0; i < at; i++) {
    if (text.charCodeAt(i) === 10) {
      line++;
      lineStart = i + 1;
    }
  }
  let lineEnd = text.indexOf("\n", lineStart);
  if (lineEnd === -1) lineEnd = text.length;
  return { line: line, column: at - lineStart + 1, lineText: text.slice(lineStart, lineEnd) };
}

function fail(state, message, index) {
  throw new JsonSyntaxError(message, index === undefined ? state.i : index, state.text);
}

function skipWs(state) {
  while (state.i < state.text.length && WS.has(state.text[state.i])) state.i++;
}

function parseString(state) {
  const start = state.i;
  state.i++;
  while (state.i < state.text.length) {
    const c = state.text[state.i];
    if (c === '"') {
      state.i++;
      return;
    }
    if (c === "\\") {
      const next = state.text[state.i + 1];
      if (next === undefined) fail(state, "字符串在转义字符后意外结束");
      if (next === "u") {
        const hex = state.text.slice(state.i + 2, state.i + 6);
        if (!/^[0-9a-fA-F]{4}$/.test(hex)) fail(state, "\\u 转义必须跟随 4 位十六进制");
        state.i += 6;
      } else if ('"\\/bfnrt'.indexOf(next) >= 0) {
        state.i += 2;
      } else {
        fail(state, "无效的转义序列 \\" + next);
      }
      continue;
    }
    if (c.charCodeAt(0) < 0x20) fail(state, "字符串里不能直接出现换行 / 制表等控制字符");
    state.i++;
  }
  fail(state, "字符串缺少收尾的双引号", start);
}

const NUMBER_RE = /-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/y;

function parseNumber(state, numbers) {
  NUMBER_RE.lastIndex = state.i;
  const m = NUMBER_RE.exec(state.text);
  if (!m) fail(state, "不是合法的数字");
  const literal = m[0];
  const after = state.text[state.i + literal.length];
  if (after !== undefined && /[0-9a-zA-Z.+-]/.test(after)) {
    fail(state, "数字格式非法（前导 0、多个小数点或多余字符）");
  }
  // 只登记「可能是超范围整数」的字面量：安全整数最多 16 位十进制数字，
  // 更短或带小数点 / 指数的值不可能超范围，全量登记只会白吃内存。
  if (numbers && literal.length >= 16 && !/[.eE]/.test(literal)) numbers.push(literal);
  state.i += literal.length;
}

function parseWord(state, word) {
  if (state.text.startsWith(word, state.i)) {
    state.i += word.length;
    return;
  }
  fail(state, "无效的字面量（只支持 true / false / null）");
}

function parseObject(state, depth, numbers) {
  state.i++;
  skipWs(state);
  if (state.text[state.i] === "}") {
    state.i++;
    return;
  }
  for (;;) {
    skipWs(state);
    if (state.text[state.i] !== '"') fail(state, "对象的键必须是双引号字符串");
    parseString(state);
    skipWs(state);
    if (state.text[state.i] !== ":") fail(state, "键后面缺少冒号");
    state.i++;
    parseValue(state, depth + 1, numbers);
    skipWs(state);
    const c = state.text[state.i];
    if (c === ",") {
      state.i++;
      skipWs(state);
      if (state.text[state.i] === "}") fail(state, "对象末尾多了逗号");
      continue;
    }
    if (c === "}") {
      state.i++;
      return;
    }
    if (c === undefined) fail(state, "对象缺少右花括号 }");
    fail(state, "对象成员之间缺少逗号");
  }
}

function parseArray(state, depth, numbers) {
  state.i++;
  skipWs(state);
  if (state.text[state.i] === "]") {
    state.i++;
    return;
  }
  for (;;) {
    parseValue(state, depth + 1, numbers);
    skipWs(state);
    const c = state.text[state.i];
    if (c === ",") {
      state.i++;
      skipWs(state);
      if (state.text[state.i] === "]") fail(state, "数组末尾多了逗号");
      continue;
    }
    if (c === "]") {
      state.i++;
      return;
    }
    if (c === undefined) fail(state, "数组缺少右方括号 ]");
    fail(state, "数组元素之间缺少逗号");
  }
}

function parseValue(state, depth, numbers) {
  if (depth > MAX_DEPTH) fail(state, "嵌套层级超过 " + MAX_DEPTH + " 层");
  skipWs(state);
  if (state.i >= state.text.length) fail(state, "内容意外结束，缺少值");
  const c = state.text[state.i];
  if (c === "{") return parseObject(state, depth, numbers);
  if (c === "[") return parseArray(state, depth, numbers);
  if (c === '"') return parseString(state);
  if (c === "t") return parseWord(state, "true");
  if (c === "f") return parseWord(state, "false");
  if (c === "n") return parseWord(state, "null");
  if (c === "-" || (c >= "0" && c <= "9")) return parseNumber(state, numbers);
  fail(state, "出现无法识别的字符 '" + c + "'");
}

/** 只做语法校验，返回沿途登记的「可能是超范围整数」的字面量原文（见 parseNumber 的登记条件）。 */
export function validateJson(text) {
  const state = { text: String(text), i: 0 };
  const numbers = [];
  parseValue(state, 0, numbers);
  skipWs(state);
  if (state.i < state.text.length) fail(state, "JSON 顶层值之后还有多余内容");
  return { numbers: numbers };
}

export function isUnsafeIntegerLiteral(literal) {
  if (/[.eE]/.test(literal)) return false;
  const n = Number(literal);
  return !Number.isFinite(n) || Math.abs(n) > Number.MAX_SAFE_INTEGER;
}

/**
 * 校验 + 解析。
 * @returns {{ok: true, value: unknown, warnings: string[], text: string}
 *          | {ok: false, error: {message, detail, line, column, lineText, index}, warnings: string[]}}
 *          text 是剥掉 BOM 后的原文，供需要原样回写的调用方复用。
 */
export function parseJsonText(rawText) {
  const text = String(rawText == null ? "" : rawText).replace(/^\uFEFF/, "");
  const warnings = [];
  if (text.trim() === "") {
    return {
      ok: false,
      warnings: warnings,
      error: { message: "输入为空", detail: "输入为空", line: 1, column: 1, lineText: "", index: 0 },
    };
  }
  let numbers = [];
  try {
    numbers = validateJson(text).numbers;
  } catch (e) {
    if (e instanceof JsonSyntaxError) {
      return {
        ok: false,
        warnings: warnings,
        error: {
          message: e.message,
          detail: e.detail,
          line: e.line,
          column: e.column,
          lineText: e.lineText,
          index: e.index,
        },
      };
    }
    throw e;
  }
  let value;
  try {
    value = JSON.parse(text);
  } catch (e) {
    // 自建校验器与 JSON.parse 判定分歧时的兜底：尽量从原生报错里救回 offset，
    // 否则错误会一律指向第 1 行第 1 列，定位毫无用处。
    const pos = /position (\d+)/.exec(String(e && e.message));
    const at = pos ? Number(pos[1]) : 0;
    const loc = locate(text, at);
    return {
      ok: false,
      warnings: warnings,
      error: {
        message: "解析失败：" + e.message,
        detail: e.message,
        line: loc.line,
        column: loc.column,
        lineText: loc.lineText,
        index: at,
      },
    };
  }
  const unsafe = numbers.filter(isUnsafeIntegerLiteral);
  if (unsafe.length) {
    warnings.push(
      "数字 " + unsafe[0] + " 超出安全整数范围（±2^53-1），已按 JS 双精度解析，可能丢精度。" +
        (unsafe.length > 1 ? "同类数字共 " + unsafe.length + " 处。" : "") +
        "要原样保留原文请用「压缩」或「原样导出」。",
    );
  }
  return { ok: true, value: value, warnings: warnings, text: text };
}

export function sortKeysDeep(value) {
  if (Array.isArray(value)) return value.map(sortKeysDeep);
  if (value && typeof value === "object") {
    const out = {};
    for (const key of Object.keys(value).sort()) {
      const child = sortKeysDeep(value[key]);
      if (key === "__proto__") {
        // `__proto__` 是 Object.prototype 上的访问器：直接 out[key] = ... 会走 setter，
        // 原始值被静默丢弃、对象值则改写 out 的原型。JSON.parse 把它建成真正的自有键，
        // 所以这条路径可达，必须显式定义。其余键继续用赋值：对每个键都 defineProperty
        // 会让排序路径慢一倍（实测 10.7 → 20.0 ms / 1MB）。
        Object.defineProperty(out, key, {
          value: child,
          enumerable: true,
          writable: true,
          configurable: true,
        });
      } else {
        out[key] = child;
      }
    }
    return out;
  }
  return value;
}

/**
 * 缩进归一化。只接受 "\t" 与非负整数（JSON.stringify 本身把空格数夹到 10），
 * 其余一律回落默认的 2 —— 静默压成一行比报错更难排查。
 */
function normalizeIndent(indent) {
  if (indent === "\t") return "\t";
  const n = typeof indent === "number" ? indent : Number(indent === undefined ? 2 : indent);
  if (!Number.isFinite(n)) return 2;
  return Math.min(10, Math.max(0, Math.floor(n)));
}

/**
 * 格式化输出。indent 支持 2 / 4 / "\t"。
 * sortKeys 会先深拷贝并按键名排序 —— 注意这会走一遍 JSON.parse 的结果，
 * 因此对大整数同样存在精度问题（提示由 parseJsonText 的 warnings 给出）。
 *
 * 排序对「整数型键」（如 "9" / "10"）不生效：ECMAScript 规定这类自有键在
 * 序列化时永远按数值升序输出，字典序排在它们身上会被引擎覆盖。
 */
export function formatValue(value, options) {
  const opts = options || {};
  const prepared = opts.sortKeys ? sortKeysDeep(value) : value;
  const space = normalizeIndent(opts.indent);
  const out = JSON.stringify(prepared, null, space);
  if (out === undefined) {
    throw new TypeError("formatValue 只能格式化可序列化的值：undefined / 函数 / Symbol 没有 JSON 表示");
  }
  // 保留转义：把非 ASCII 字符写成 \uXXXX。JSON.stringify 不会输出非 ASCII 转义，
  // 所以这里替换的字符都还没被转义过，不会破坏已有 \\u 序列。
  return opts.escapeNonAscii ? out.replace(/[\u0080-\uffff]/g, escapeUnit) : out;
}

function escapeUnit(ch) {
  return "\\u" + ch.charCodeAt(0).toString(16).padStart(4, "0");
}

/**
 * 文本级压缩：只删除字符串字面量之外的空白。
 *
 * 为什么不走 JSON.parse + JSON.stringify：那样会把 19 位 ID、大额金额之类的
 * 数字压成 double 再打出来，值就变了。前提是调用方已经校验过语法
 * （未校验的输入只可能删掉本不该在那里的空白，不会凭空造出非法 JSON）。
 */
export function minifyText(text) {
  const src = String(text == null ? "" : text).replace(/^\uFEFF/, "");
  const parts = [];
  let start = 0;
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (c === '"') {
      // 整个字符串字面量连同转义一起跳过，字符串内的空白一个字节都不动。
      i++;
      while (i < src.length) {
        const d = src[i];
        i++;
        if (d === "\\") i++;
        else if (d === '"') break;
      }
      continue;
    }
    if (c === " " || c === "\t" || c === "\n" || c === "\r") {
      // 成段切除：逐字符 out += 在 MB 级文本上是数量级的差距。
      parts.push(src.slice(start, i));
      i++;
      start = i;
      continue;
    }
    i++;
  }
  parts.push(src.slice(start));
  return parts.join("");
}

/** 把文本变成一个 JSON 字符串字面量（含首尾双引号）。 */
export function escapeToJsonString(text) {
  return JSON.stringify(String(text == null ? "" : text));
}

/**
 * 反转义：形如 JSON 字符串字面量（首尾带双引号）时优先走 JSON.parse，
 * 否则按常见序列手工还原。
 *
 * 两条路径都只剥掉字面量的外层引号，且都不 trim 输入 —— 去转义应当无损，
 * 把没加引号的文本首尾空白吃掉属于意外副作用。
 */
export function unescapeFromJsonString(text) {
  const src = String(text == null ? "" : text);
  const trimmed = src.trim();
  const quoted = trimmed.length >= 2 && trimmed[0] === '"' && trimmed[trimmed.length - 1] === '"';
  if (quoted) {
    try {
      return JSON.parse(trimmed);
    } catch {
      // 落到手工反转义：用户可能粘的是半个字面量，不必报错
    }
  }
  const body = quoted ? trimmed.slice(1, -1) : src;
  return body.replace(/\\u([0-9a-fA-F]{4})|\\([\\/"bfnrt])|\\(.)/g, function (_all, hex, simple, other) {
    if (hex) return String.fromCharCode(parseInt(hex, 16));
    if (simple) {
      const map = { '"': '"', "\\": "\\", "/": "/", b: "\b", f: "\f", n: "\n", r: "\r", t: "\t" };
      return map[simple];
    }
    return other;
  });
}

/** 结构统计：节点数、最大深度、各类型数量、序列化字节数。环形输入只展开一次，不会挂死。 */
export function statsOf(value) {
  const out = {
    nodes: 0,
    depth: 0,
    objects: 0,
    arrays: 0,
    strings: 0,
    numbers: 0,
    booleans: 0,
    nulls: 0,
    keys: 0,
    bytes: 0,
  };
  const seen = new WeakSet();
  const stack = [{ v: value, d: 1 }];
  while (stack.length) {
    const item = stack.pop();
    out.nodes++;
    if (item.d > out.depth) out.depth = item.d;
    const v = item.v;
    if (v === null) out.nulls++;
    else if (typeof v === "object") {
      // 环或共享引用只展开一次。没有这道闸，带环的输入会把这个 while 变成死循环。
      if (seen.has(v)) continue;
      seen.add(v);
      if (Array.isArray(v)) {
        out.arrays++;
        for (const child of v) stack.push({ v: child, d: item.d + 1 });
      } else {
        out.objects++;
        for (const key of Object.keys(v)) {
          out.keys++;
          stack.push({ v: v[key], d: item.d + 1 });
        }
      }
    } else if (typeof v === "string") out.strings++;
    else if (typeof v === "number") out.numbers++;
    else if (typeof v === "boolean") out.booleans++;
  }
  try {
    out.bytes = new TextEncoder().encode(JSON.stringify(value) || "").length;
  } catch {
    out.bytes = 0;
  }
  return out;
}

export function formatBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return n + " B";
  if (n < 1024 * 1024) return (n / 1024).toFixed(1) + " KB";
  return (n / 1024 / 1024).toFixed(2) + " MB";
}
