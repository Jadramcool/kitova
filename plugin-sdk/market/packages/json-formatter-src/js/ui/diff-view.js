function shortText(value, limit) {
  const max = limit || 70;
  let text;
  if (typeof value === "string") text = JSON.stringify(value);
  else if (value === undefined) text = "(无)";
  else text = JSON.stringify(value);
  if (text === undefined) text = String(value);
  return text.length > max ? text.slice(0, max) + "…" : text;
}

const KIND_LABEL = { add: "新增", remove: "删除", change: "修改" };

/** 渲染结构比对结果。返回变更行数。 */
export function renderChangeList(container, result) {
  container.textContent = "";
  const changes = (result && result.changes) || [];
  if (!changes.length) {
    const ok = document.createElement("div");
    ok.className = "diff-empty";
    ok.textContent = "两份 JSON 完全一致";
    container.appendChild(ok);
    return 0;
  }
  const frag = document.createDocumentFragment();
  for (const change of changes) {
    const row = document.createElement("div");
    row.className = "diff-row diff-" + change.kind;

    const badge = document.createElement("span");
    badge.className = "diff-badge";
    badge.textContent = KIND_LABEL[change.kind] || change.kind;

    const path = document.createElement("span");
    path.className = "diff-path";
    path.textContent = change.path;
    path.title = change.path;

    const detail = document.createElement("span");
    detail.className = "diff-detail";
    if (change.kind === "change") {
      detail.textContent = shortText(change.from) + " → " + shortText(change.to);
      if (change.typeChanged) {
        const tag = document.createElement("span");
        tag.className = "diff-tag";
        tag.textContent = change.fromKind + "→" + change.toKind;
        detail.appendChild(tag);
      }
    } else if (change.kind === "add") {
      detail.textContent = shortText(change.to);
    } else {
      detail.textContent = shortText(change.from);
    }

    row.appendChild(badge);
    row.appendChild(path);
    row.appendChild(detail);
    frag.appendChild(row);
  }
  if (result && result.truncated) {
    const note = document.createElement("div");
    note.className = "diff-empty";
    note.textContent = "变更过多，仅显示前 " + changes.length + " 处";
    frag.appendChild(note);
  }
  container.appendChild(frag);
  return changes.length;
}

/** 渲染逐行文本比对。返回行数。 */
export function renderLineDiff(container, result) {
  container.textContent = "";
  const rows = (result && result.rows) || [];
  if (!rows.length) {
    const ok = document.createElement("div");
    ok.className = "diff-empty";
    ok.textContent = "两份文本完全一致";
    container.appendChild(ok);
    return 0;
  }
  const frag = document.createDocumentFragment();
  for (const row of rows) {
    const el = document.createElement("div");
    el.className = "ln-row ln-" + row.kind;

    const a = document.createElement("span");
    a.className = "ln-no";
    a.textContent = row.aLine === null || row.aLine === undefined ? "" : String(row.aLine);

    const b = document.createElement("span");
    b.className = "ln-no";
    b.textContent = row.bLine === null || row.bLine === undefined ? "" : String(row.bLine);

    const mark = document.createElement("span");
    mark.className = "ln-mark";
    mark.textContent = row.kind === "add" ? "+" : row.kind === "remove" ? "-" : " ";

    const text = document.createElement("span");
    text.className = "ln-text";
    text.textContent = row.text === "" ? " " : row.text;

    el.appendChild(a);
    el.appendChild(b);
    el.appendChild(mark);
    el.appendChild(text);
    frag.appendChild(el);
  }
  container.appendChild(frag);
  return rows.length;
}
