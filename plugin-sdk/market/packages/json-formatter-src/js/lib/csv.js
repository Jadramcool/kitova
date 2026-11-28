/**
 * JSON ↔ CSV / TSV。
 *
 * 生成侧按 RFC 4180 加引号（含分隔符、引号、换行的单元格会被包起来，内部引号翻倍）。
 * 数组里的嵌套对象默认摊平成 `a.b.c` 列；数组 / 对象值无法摊平时退化为 JSON 文本。
 * 解析侧就是 RFC 4180 的读取器：支持引号字段、双写引号、CRLF，可自动判断分隔符。
 */

export class CsvError extends Error {
  constructor(message) {
    super(message);
    this.name = "CsvError";
  }
}

export function isPlainObject(value) {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

function flattenRow(row, prefix, out, separator) {
  for (const key of Object.keys(row)) {
    const value = row[key];
    const path = prefix ? prefix + separator + key : key;
    if (isPlainObject(value)) flattenRow(value, path, out, separator);
    else out[path] = value;
  }
  return out;
}

function cellText(value) {
  if (value === null || value === undefined) return "";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

function quoteCell(text, delimiter) {
  if (text.indexOf(delimiter) < 0 && text.indexOf('"') < 0 && !/[\r\n]/.test(text)) return text;
  return '"' + text.replace(/"/g, '""') + '"';
}

/**
 * @param {unknown} value
 * @param {{delimiter?: string, newline?: string, flatten?: boolean, columnSeparator?: string}} options
 */
export function toCsv(value, options) {
  const opts = options || {};
  const delimiter = opts.delimiter || ",";
  const newline = opts.newline === undefined ? "\n" : opts.newline;
  const separator = opts.columnSeparator || ".";
  const flatten = opts.flatten !== false;

  let header = null;
  let rows = [];

  if (Array.isArray(value)) {
    if (!value.length) throw new CsvError("空数组没有可导出的内容");
    if (value.every(isPlainObject)) {
      const flatRows = value.map(function (row) {
        return flatten ? flattenRow(row, "", {}, separator) : Object.assign({}, row);
      });
      const keys = [];
      const seen = new Set();
      for (const row of flatRows) {
        for (const key of Object.keys(row)) {
          if (!seen.has(key)) {
            seen.add(key);
            keys.push(key);
          }
        }
      }
      header = keys;
      rows = flatRows.map(function (row) {
        return keys.map(function (key) {
          return cellText(row[key]);
        });
      });
    } else if (value.every(Array.isArray)) {
      rows = value.map(function (row) {
        return row.map(cellText);
      });
      const width = rows.reduce(function (max, row) {
        return Math.max(max, row.length);
      }, 0);
      header = Array.from({ length: width }, function (_v, i) {
        return "列" + (i + 1);
      });
    } else {
      header = ["值"];
      rows = value.map(function (item) {
        return [cellText(item)];
      });
    }
  } else if (isPlainObject(value)) {
    header = ["键", "值"];
    rows = Object.keys(value).map(function (key) {
      const cell = value[key];
      const text = isPlainObject(cell) || Array.isArray(cell) ? cellText(cell) : cellText(cell);
      return [key, text];
    });
  } else {
    header = ["值"];
    rows = [[cellText(value)]];
  }

  const lines = [header.map(function (h) {
    return quoteCell(cellText(h), delimiter);
  }).join(delimiter)];
  for (const row of rows) {
    lines.push(row.map(function (cell) {
      return quoteCell(cell, delimiter);
    }).join(delimiter));
  }
  return lines.join(newline) + newline;
}

/** 猜分隔符：引号外的逗号 / 分号 / 制表符，谁多算谁。 */
export function detectDelimiter(text) {
  const firstLine = String(text).split("\n")[0] || "";
  const counts = { ",": 0, ";": 0, "\t": 0 };
  let quote = false;
  for (const c of firstLine) {
    if (c === '"') quote = !quote;
    else if (!quote && Object.prototype.hasOwnProperty.call(counts, c)) counts[c]++;
  }
  let best = ",";
  for (const key of Object.keys(counts)) if (counts[key] > counts[best]) best = key;
  return best;
}

function parseRows(text, delimiter) {
  const src = String(text).replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
  const rows = [];
  let row = [];
  let field = "";
  let inQuotes = false;
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (inQuotes) {
      if (c === '"') {
        if (src[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        inQuotes = false;
        i++;
        continue;
      }
      field += c;
      i++;
      continue;
    }
    if (c === '"') {
      inQuotes = true;
      i++;
      continue;
    }
    if (c === delimiter) {
      row.push(field);
      field = "";
      i++;
      continue;
    }
    if (c === "\n") {
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
      i++;
      continue;
    }
    field += c;
    i++;
  }
  if (inQuotes) throw new CsvError("引号字段没有闭合");
  if (field !== "" || row.length) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

/**
 * @param {string} text
 * @param {{delimiter?: string, header?: boolean}} options
 * @returns {Array<object>|Array<Array<string>>}
 */
export function fromCsv(text, options) {
  const opts = options || {};
  const delimiter = opts.delimiter || detectDelimiter(text);
  const rows = parseRows(text, delimiter).filter(function (row) {
    return !(row.length === 1 && row[0].trim() === "");
  });
  if (!rows.length) return [];
  if (opts.header === false) return rows;
  const header = rows[0].map(function (h, i) {
    const name = h.trim();
    return name === "" ? "列" + (i + 1) : name;
  });
  return rows.slice(1).map(function (row) {
    const out = {};
    header.forEach(function (key, i) {
      out[key] = row[i] === undefined ? "" : row[i];
    });
    return out;
  });
}
