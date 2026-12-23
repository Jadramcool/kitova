(() => {
  "use strict";

  const api = window.__TAURI__ && window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);

  const state = {
    scenes: [],
    lastRun: null,
    view: "list",
    edit: null,
    isNew: false,
    message: null,
    processes: [],
    pickerMode: "launch",
    pickerFilter: "",
    busy: false,
  };

  function escapeHtml(value) {
    return String(value ?? "").replace(/[&<>"']/g, (char) => {
      switch (char) {
        case "&":
          return "&amp;";
        case "<":
          return "&lt;";
        case ">":
          return "&gt;";
        case '"':
          return "&quot;";
        default:
          return "&#39;";
      }
    });
  }

  function newSceneId() {
    return "scene-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 6);
  }

  function normalizeScene(raw) {
    const scene = raw || {};
    return {
      id: String(scene.id || newSceneId()),
      name: String(scene.name || "未命名场景"),
      description: String(scene.description || ""),
      icon: scene.icon || null,
      graceMs: Number(scene.graceMs) > 0 ? Number(scene.graceMs) : 3000,
      launch: Array.isArray(scene.launch)
        ? scene.launch.map((item) => ({
            path: String(item.path || ""),
            args: Array.isArray(item.args) ? item.args.map(String) : [],
            cwd: String(item.cwd || ""),
            delayMs: Number(item.delayMs) || 0,
          }))
        : [],
      close: Array.isArray(scene.close)
        ? scene.close.map((item) => ({
            path: String(item.path || ""),
            force: Boolean(item.force),
          }))
        : [],
    };
  }

  function cloneScene(scene) {
    return JSON.parse(JSON.stringify(scene));
  }

  function sceneById(id) {
    return state.scenes.find((scene) => scene.id === id);
  }

  function setMessage(text, kind) {
    state.message = text ? { text, kind: kind || "ok" } : null;
  }

  async function loadStore() {
    if (!api) {
      setMessage("宿主能力不可用", "error");
      render();
      return;
    }
    try {
      const store = (await api.invoke("storage_load")) || {};
      state.scenes = Array.isArray(store.scenes) ? store.scenes.map(normalizeScene) : [];
      state.lastRun = store.lastRun || null;
    } catch (error) {
      setMessage("读取配置失败：" + error, "error");
    }
    render();
  }

  async function saveStore(syncEntries) {
    if (!api) return;
    await api.invoke("storage_save", {
      data: { scenes: state.scenes, lastRun: state.lastRun },
    });
    if (syncEntries !== false) {
      await syncDynamicEntries();
    }
  }

  async function syncDynamicEntries() {
    if (!window.KitovaDynamicFeatures) return;
    try {
      await window.KitovaDynamicFeatures.register(
        state.scenes.map((scene) => ({
          id: scene.id,
          name: scene.name,
          description: scene.description || "",
          icon: scene.icon || null,
          featureId: "run-scene",
        })),
      );
    } catch (error) {
      console.warn("[scene-switcher] 同步动态入口失败", error);
    }
  }

  function statusMeta(status) {
    switch (status) {
      case "closed":
        return { label: "已关闭", cls: "status-ok" };
      case "terminated":
        return { label: "已强制结束", cls: "status-ok" };
      case "started":
        return { label: "已启动", cls: "status-ok" };
      case "skipped":
        return { label: "已跳过", cls: "status-warn" };
      case "not-running":
        return { label: "未运行", cls: "muted" };
      case "still-running":
        return { label: "仍在运行", cls: "status-warn" };
      case "protected":
        return { label: "受保护", cls: "status-err" };
      default:
        return { label: status || "失败", cls: "status-err" };
    }
  }

  function renderBanner() {
    const banner = $("banner");
    if (!state.message) {
      banner.hidden = true;
      banner.textContent = "";
      return;
    }
    banner.hidden = false;
    banner.className = "banner " + (state.message.kind === "error" ? "error" : "ok");
    banner.textContent = state.message.text;
  }

  function renderLastRun() {
    const last = state.lastRun;
    if (!last || !last.report) return "";
    const report = last.report;
    const closed = Array.isArray(report.closed) ? report.closed : [];
    const launched = Array.isArray(report.launched) ? report.launched : [];
    const rows = [];
    for (const item of closed) {
      const meta = statusMeta(item.status);
      rows.push(
        `<div class="result-row"><span class="path" title="${escapeHtml(item.path)}">关闭 · ${escapeHtml(item.path)}</span><span class="${meta.cls}">${meta.label}</span></div>`,
      );
    }
    for (const item of launched) {
      const meta = statusMeta(item.status);
      rows.push(
        `<div class="result-row"><span class="path" title="${escapeHtml(item.path)}">启动 · ${escapeHtml(item.path)}</span><span class="${meta.cls}">${meta.label}</span></div>`,
      );
    }
    const restorable = Array.isArray(report.restorable) ? report.restorable : [];
    const restored = last.restored;
    let restoreHtml = "";
    if (restored) {
      restoreHtml = `<span class="muted small">已恢复 ${(restored.restored || []).length} 个进程</span>`;
    } else if (restorable.length) {
      restoreHtml = `<button class="btn ghost small" type="button" data-action="restore" ${
        state.busy ? "disabled" : ""
      }>恢复刚才关闭的 ${restorable.length} 个进程</button>`;
    }
    return `<section class="section">
      <div class="section-head">
        <div>
          <h2>最近一次切换</h2>
          <p class="sub">${escapeHtml(last.sceneName || last.sceneId || "")} · ${new Date(last.at || Date.now()).toLocaleString()}</p>
        </div>
        ${restoreHtml}
      </div>
      <div class="panel">
        ${rows.length ? `<div class="result-list">${rows.join("")}</div>` : `<p class="sub">本次没有启动或关闭任何进程。</p>`}
      </div>
    </section>`;
  }

  function renderSceneCards() {
    if (!state.scenes.length) {
      return `<div class="empty">
        <strong>还没有场景</strong><br />
        点击右上角「新建场景」，添加需要启动的应用和需要关闭的进程；
        保存后每个场景都会自动出现在工具箱与快捷入口里。
      </div>`;
    }
    const cards = state.scenes
      .map((scene) => {
        const launchCount = scene.launch.length;
        const closeCount = scene.close.length;
        return `<article class="card">
          <div class="card-title">${escapeHtml(scene.name)}</div>
          <div class="card-desc">${escapeHtml(scene.description || "未填写说明")}</div>
          <div class="badges">
            <span class="badge ok">启动 ${launchCount}</span>
            <span class="badge warn">关闭 ${closeCount}</span>
            <span class="badge">宽限 ${Math.round(scene.graceMs / 1000)}s</span>
          </div>
          <div class="card-actions">
            <button class="btn primary small" type="button" data-action="run" data-id="${escapeHtml(scene.id)}" ${
              state.busy ? "disabled" : ""
            }>执行</button>
            <button class="btn ghost small" type="button" data-action="edit" data-id="${escapeHtml(scene.id)}">编辑</button>
            <button class="btn ghost small danger" type="button" data-action="delete" data-id="${escapeHtml(scene.id)}">删除</button>
          </div>
        </article>`;
      })
      .join("");
    return `<section class="section"><div class="cards">${cards}</div></section>`;
  }

  function renderList() {
    $("content").innerHTML = renderLastRun() + renderSceneCards();
  }

  function launchRowHtml(item, index) {
    return `<div class="entry-row" data-kind="launch" data-index="${index}">
      <input type="text" data-kind="launch" data-index="${index}" data-field="path" placeholder="可执行文件路径" value="${escapeHtml(item.path)}" />
      <input type="text" data-kind="launch" data-index="${index}" data-field="args" placeholder="参数（空格分隔）" value="${escapeHtml((item.args || []).join(" "))}" />
      <input type="text" data-kind="launch" data-index="${index}" data-field="cwd" placeholder="工作目录（可选）" value="${escapeHtml(item.cwd || "")}" />
      <button class="btn ghost small danger" type="button" data-action="remove-launch" data-index="${index}">移除</button>
    </div>`;
  }

  function closeRowHtml(item, index) {
    return `<div class="entry-row close-row" data-kind="close" data-index="${index}">
      <input type="text" data-kind="close" data-index="${index}" data-field="path" placeholder="可执行文件路径" value="${escapeHtml(item.path)}" />
      <label class="check-label"><input type="checkbox" data-kind="close" data-index="${index}" data-field="force" ${
        item.force ? "checked" : ""
      } />超时强制结束</label>
      <button class="btn ghost small danger" type="button" data-action="remove-close" data-index="${index}">移除</button>
    </div>`;
  }

  function renderEditor() {
    const edit = state.edit;
    const launchRows = edit.launch.length
      ? edit.launch.map(launchRowHtml).join("")
      : `<p class="sub">还没有启动项。</p>`;
    const closeRows = edit.close.length
      ? edit.close.map(closeRowHtml).join("")
      : `<p class="sub">还没有关闭项。</p>`;
    $("content").innerHTML = `<section class="section">
      <div class="section-head">
        <div>
          <h2>${state.isNew ? "新建场景" : "编辑场景"}</h2>
          <p class="sub">先关闭多余进程，再按顺序启动应用；关闭前会先发送正常退出信号。</p>
        </div>
        <div class="top-actions">
          <button class="btn ghost" type="button" data-action="cancel">取消</button>
          <button class="btn primary" type="button" data-action="save" ${state.busy ? "disabled" : ""}>保存</button>
        </div>
      </div>
      <div class="panel">
        <div class="grid-2">
          <div class="form-row">
            <label>场景名称</label>
            <input type="text" data-bind="name" maxlength="64" value="${escapeHtml(edit.name)}" placeholder="例如：工作模式" />
          </div>
          <div class="form-row">
            <label>关闭宽限时间</label>
            <select data-bind="graceMs">
              ${[1000, 3000, 5000, 8000]
                .map(
                  (value) =>
                    `<option value="${value}" ${edit.graceMs === value ? "selected" : ""}>${value / 1000} 秒</option>`,
                )
                .join("")}
            </select>
          </div>
        </div>
        <div class="form-row">
          <label>说明</label>
          <input type="text" data-bind="description" maxlength="200" value="${escapeHtml(edit.description)}" placeholder="这个场景适合什么时候用？" />
        </div>

        <div class="section-head">
          <div><h2>启动应用</h2><p class="sub">按顺序启动；已在运行的程序会自动跳过。</p></div>
          <div class="top-actions">
            <button class="btn ghost small" type="button" data-action="pick-launch">从运行中进程添加</button>
            <button class="btn ghost small" type="button" data-action="add-launch">手动添加</button>
          </div>
        </div>
        <div class="entry-list">${launchRows}</div>

        <div class="section-head">
          <div><h2>关闭进程</h2><p class="sub">系统关键进程和宿主不会出现在可关闭列表里。</p></div>
          <div class="top-actions">
            <button class="btn ghost small" type="button" data-action="pick-close">从运行中进程添加</button>
            <button class="btn ghost small" type="button" data-action="add-close">手动添加</button>
          </div>
        </div>
        <div class="entry-list">${closeRows}</div>
      </div>
    </section>`;
  }

  function render() {
    renderBanner();
    if (state.view === "edit" && state.edit) {
      renderEditor();
    } else {
      renderList();
    }
  }

  function openNewScene() {
    state.edit = normalizeScene({
      id: newSceneId(),
      name: "",
      description: "",
      graceMs: 3000,
      launch: [],
      close: [],
    });
    state.isNew = true;
    state.view = "edit";
    setMessage(null);
    render();
  }

  function openEditScene(id) {
    const scene = sceneById(id);
    if (!scene) return;
    state.edit = cloneScene(scene);
    state.isNew = false;
    state.view = "edit";
    setMessage(null);
    render();
  }

  function saveEditor() {
    const edit = state.edit;
    if (!edit) return;
    const name = String(edit.name || "").trim();
    if (!name) {
      setMessage("请填写场景名称", "error");
      render();
      return;
    }
    edit.name = name;
    edit.description = String(edit.description || "").trim();
    edit.graceMs = Number(edit.graceMs) || 3000;
    edit.launch = edit.launch
      .filter((item) => String(item.path || "").trim())
      .map((item) => ({
        path: String(item.path).trim(),
        args: String(Array.isArray(item.args) ? item.args.join(" ") : item.args || "")
          .trim()
          .split(/\s+/)
          .filter(Boolean),
        cwd: String(item.cwd || "").trim(),
        delayMs: 0,
      }));
    edit.close = edit.close
      .filter((item) => String(item.path || "").trim())
      .map((item) => ({ path: String(item.path).trim(), force: Boolean(item.force) }));

    const normalized = normalizeScene(edit);
    const index = state.scenes.findIndex((scene) => scene.id === normalized.id);
    if (index >= 0) {
      state.scenes[index] = normalized;
    } else {
      state.scenes.push(normalized);
    }
    state.view = "list";
    state.edit = null;
    state.busy = true;
    render();
    saveStore(true)
      .then(() => {
        state.busy = false;
        setMessage("场景已保存，并已同步到工具箱与快捷入口", "ok");
        render();
      })
      .catch((error) => {
        state.busy = false;
        setMessage("保存失败：" + error, "error");
        render();
      });
  }

  async function deleteScene(id) {
    const scene = sceneById(id);
    if (!scene) return;
    if (!window.confirm(`删除场景「${scene.name}」？`)) return;
    state.scenes = state.scenes.filter((item) => item.id !== id);
    try {
      await saveStore(true);
      setMessage(`已删除「${scene.name}」`, "ok");
    } catch (error) {
      setMessage("删除失败：" + error, "error");
    }
    render();
  }

  async function runScene(id) {
    const scene = sceneById(id);
    if (!scene || state.busy) return;
    state.busy = true;
    setMessage(`正在切换「${scene.name}」…`, "ok");
    render();
    try {
      const report = await api.invoke("native_call", {
        method: "scene_execute_plan",
        params: { launch: scene.launch, close: scene.close, graceMs: scene.graceMs },
      });
      state.lastRun = { at: Date.now(), sceneId: scene.id, sceneName: scene.name, report };
      await saveStore(false);
      const failed = [...(report.closed || []), ...(report.launched || [])].filter(
        (item) => item.status === "failed" || item.status === "protected",
      );
      if (failed.length || !report.ok) {
        setMessage(`「${scene.name}」部分完成，有 ${failed.length} 项失败或被保护`, "error");
      } else {
        setMessage(`已切换「${scene.name}」`, "ok");
      }
    } catch (error) {
      setMessage("切换失败：" + error, "error");
    }
    state.busy = false;
    render();
  }

  async function restoreLast() {
    const items = (state.lastRun && state.lastRun.report && state.lastRun.report.restorable) || [];
    if (!items.length || state.busy) return;
    state.busy = true;
    render();
    try {
      const result = await api.invoke("native_call", {
        method: "scene_restore_processes",
        params: { items },
      });
      state.lastRun.restored = result;
      await saveStore(false);
      setMessage(`已恢复 ${(result.restored || []).length} 个进程`, "ok");
    } catch (error) {
      setMessage("恢复失败：" + error, "error");
    }
    state.busy = false;
    render();
  }

  function ensureEditRow(kind) {
    if (!state.edit) return null;
    const list = kind === "launch" ? state.edit.launch : state.edit.close;
    return list;
  }

  function addRow(kind) {
    const list = ensureEditRow(kind);
    if (!list) return;
    if (kind === "launch") {
      list.push({ path: "", args: [], cwd: "", delayMs: 0 });
    } else {
      list.push({ path: "", force: false });
    }
    render();
  }

  function removeRow(kind, index) {
    const list = ensureEditRow(kind);
    if (!list || !Number.isInteger(index)) return;
    list.splice(index, 1);
    render();
  }

  async function openPicker(mode) {
    state.pickerMode = mode;
    state.pickerFilter = "";
    $("modal-title").textContent = mode === "launch" ? "选择要启动的程序" : "选择要关闭的进程";
    $("proc-filter").value = "";
    $("modal").hidden = false;
    $("proc-list").innerHTML = `<div class="empty">正在读取进程列表…</div>`;
    try {
      const result = await api.invoke("native_call", {
        method: "scene_list_processes",
        params: {},
      });
      state.processes = Array.isArray(result.processes) ? result.processes : [];
      renderProcesses();
    } catch (error) {
      $("proc-list").innerHTML = `<div class="empty">读取失败：${escapeHtml(error)}</div>`;
    }
  }

  function closePicker() {
    $("modal").hidden = true;
  }

  function renderProcesses() {
    const needle = state.pickerFilter.trim().toLowerCase();
    const mode = state.pickerMode;
    const list = state.processes.filter((proc) => {
      if (!needle) return true;
      return (
        String(proc.name || "").toLowerCase().includes(needle) ||
        String(proc.path || "").toLowerCase().includes(needle)
      );
    });
    if (!list.length) {
      $("proc-list").innerHTML = `<div class="empty">没有匹配的进程</div>`;
      return;
    }
    const rows = list
      .slice(0, 300)
      .map((proc) => {
        const disabled =
          proc.protected ||
          !proc.path ||
          (mode === "close" && proc.protected);
        const label = mode === "launch" ? "设为启动" : "设为关闭";
        const protectedTag = proc.protected ? `<span class="badge danger">受保护</span>` : "";
        return `<div class="proc-row">
          <div class="proc-main">
            <div class="proc-name">${escapeHtml(proc.name)} <span class="muted small">PID ${proc.pid}</span> ${protectedTag}</div>
            <div class="proc-path" title="${escapeHtml(proc.path)}">${escapeHtml(proc.path || "（无路径）")}</div>
          </div>
          <button class="btn ghost small" type="button" data-proc-action="add" data-path="${escapeHtml(proc.path || "")}" ${
            disabled ? "disabled" : ""
          }>${label}</button>
        </div>`;
      })
      .join("");
    $("proc-list").innerHTML = rows;
  }

  function addPickedProcess(path) {
    if (!state.edit || !path) return;
    if (state.pickerMode === "launch") {
      if (!state.edit.launch.some((item) => item.path === path)) {
        state.edit.launch.push({ path, args: [], cwd: "", delayMs: 0 });
      }
    } else if (!state.edit.close.some((item) => item.path === path)) {
      state.edit.close.push({ path, force: false });
    }
    closePicker();
    render();
  }

  function onContentClick(event) {
    const target = event.target.closest("[data-action]");
    if (!target) return;
    const action = target.dataset.action;
    const id = target.dataset.id;
    const index = Number(target.dataset.index);
    switch (action) {
      case "edit":
        openEditScene(id);
        break;
      case "delete":
        void deleteScene(id);
        break;
      case "run":
        void runScene(id);
        break;
      case "restore":
        void restoreLast();
        break;
      case "save":
        saveEditor();
        break;
      case "cancel":
        state.view = "list";
        state.edit = null;
        setMessage(null);
        render();
        break;
      case "add-launch":
        addRow("launch");
        break;
      case "add-close":
        addRow("close");
        break;
      case "remove-launch":
        removeRow("launch", index);
        break;
      case "remove-close":
        removeRow("close", index);
        break;
      case "pick-launch":
        void openPicker("launch");
        break;
      case "pick-close":
        void openPicker("close");
        break;
      default:
        break;
    }
  }

  function onContentInput(event) {
    const target = event.target;
    if (!state.edit) return;
    if (target.dataset.bind) {
      const field = target.dataset.bind;
      if (field === "graceMs") {
        state.edit.graceMs = Number(target.value) || 3000;
      } else {
        state.edit[field] = target.value;
      }
      return;
    }
    const kind = target.dataset.kind;
    const field = target.dataset.field;
    if (!kind || !field) return;
    const index = Number(target.dataset.index);
    const list = kind === "launch" ? state.edit.launch : state.edit.close;
    if (!list || !list[index]) return;
    if (kind === "close" && field === "force") {
      list[index].force = Boolean(target.checked);
    } else {
      list[index][field] = target.value;
    }
  }

  function onContentChange(event) {
    const target = event.target;
    if (
      target.dataset &&
      target.dataset.kind === "close" &&
      target.dataset.field === "force" &&
      state.edit
    ) {
      const index = Number(target.dataset.index);
      if (state.edit.close[index]) {
        state.edit.close[index].force = Boolean(target.checked);
      }
    }
  }

  function bindEvents() {
    $("content").addEventListener("click", onContentClick);
    $("content").addEventListener("input", onContentInput);
    $("content").addEventListener("change", onContentChange);
    $("btn-new").addEventListener("click", openNewScene);
    $("btn-refresh").addEventListener("click", () => {
      setMessage(null);
      void loadStore();
    });
    $("modal-close").addEventListener("click", closePicker);
    $("modal").addEventListener("click", (event) => {
      if (event.target === $("modal")) closePicker();
    });
    $("proc-filter").addEventListener("input", (event) => {
      state.pickerFilter = event.target.value || "";
      renderProcesses();
    });
    $("proc-list").addEventListener("click", (event) => {
      const button = event.target.closest("[data-proc-action='add']");
      if (!button || button.disabled) return;
      addPickedProcess(button.dataset.path || "");
    });
  }

  function initTheme() {
    let hostThemeControlled = false;
    const applyFallbackTheme = (theme) => {
      if (theme !== "dark" && theme !== "light") return;
      document.documentElement.dataset.theme = theme;
      document.documentElement.style.colorScheme = theme;
    };
    if (window.KitovaTheme) {
      const snapshot = window.KitovaTheme.get();
      if (snapshot) {
        hostThemeControlled = true;
        window.KitovaTheme.apply();
      }
      window.KitovaTheme.onChange(() => {
        hostThemeControlled = true;
        window.KitovaTheme.apply();
      });
    }
    if (!hostThemeControlled) {
      const params = new URLSearchParams(window.location.search);
      const theme = params.get("kt_theme");
      const skin = params.get("kt_skin");
      if (theme === "dark" || theme === "light") {
        hostThemeControlled = true;
        applyFallbackTheme(theme);
      }
      if (skin === "default" || skin === "acrylic" || skin === "liquid-glass" || skin === "custom") {
        document.documentElement.dataset.skin = skin;
      }
    }
    window.addEventListener("kitova:theme", (event) => {
      const detail = event.detail;
      if (detail?.theme !== "dark" && detail?.theme !== "light") return;
      hostThemeControlled = true;
      if (!window.KitovaTheme || detail.policy !== "follow-host") {
        applyFallbackTheme(detail.theme);
      }
    });
  }

  initTheme();
  bindEvents();
  void loadStore();
})();
