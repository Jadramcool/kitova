/* Kitova 插件右键菜单（宿主动态注入，不依赖插件自带样式） */
(function () {
  "use strict";

  if (window.KitovaContextMenu) return;

  var providers = [];
  var host = null;
  var shadow = null;
  var menu = null;
  var menuItems = [];
  var activeIndex = -1;
  var isOpen = false;
  var requestSequence = 0;
  var previousFocus = null;

  function isEditable(element) {
    if (!element || !element.tagName) return false;
    var tag = element.tagName.toLowerCase();
    if (element.isContentEditable) return true;
    if (tag === "textarea") return !element.disabled && !element.readOnly;
    if (tag !== "input") return false;
    return (
      !element.disabled &&
      !element.readOnly &&
      [
        "button",
        "checkbox",
        "color",
        "file",
        "hidden",
        "radio",
        "range",
        "reset",
        "submit",
      ].indexOf(element.type) === -1
    );
  }

  function elementSelectionText(element) {
    if (!element) return "";
    var tag = element.tagName && element.tagName.toLowerCase();
    if (tag === "input" || tag === "textarea") {
      var start = typeof element.selectionStart === "number" ? element.selectionStart : 0;
      var end = typeof element.selectionEnd === "number" ? element.selectionEnd : start;
      return element.value.slice(start, end);
    }
    var selection = window.getSelection();
    return selection ? selection.toString() : "";
  }

  function clonedRange() {
    var selection = window.getSelection();
    if (!selection || selection.rangeCount === 0) return null;
    return selection.getRangeAt(0).cloneRange();
  }

  function restoreRange(range) {
    if (!range) return false;
    var selection = window.getSelection();
    if (!selection) return false;
    selection.removeAllRanges();
    selection.addRange(range);
    return true;
  }

  function exec(command) {
    try {
      return document.execCommand(command);
    } catch (_) {
      return false;
    }
  }

  function copyText(text) {
    if (!text) return Promise.resolve(false);
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).then(
        function () {
          return true;
        },
        function () {
          return legacyCopy(text);
        },
      );
    }
    return Promise.resolve(legacyCopy(text));
  }

  function legacyCopy(text) {
    try {
      var field = document.createElement("textarea");
      field.value = text;
      field.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0";
      document.body.appendChild(field);
      field.select();
      var copied = exec("copy");
      field.remove();
      return copied;
    } catch (_) {
      return false;
    }
  }

  function readClipboardText() {
    if (!navigator.clipboard || !navigator.clipboard.readText) return Promise.resolve("");
    return navigator.clipboard.readText().catch(function () {
      return "";
    });
  }

  function replaceInputSelection(element, text) {
    var start = typeof element.selectionStart === "number" ? element.selectionStart : 0;
    var end = typeof element.selectionEnd === "number" ? element.selectionEnd : start;
    element.setRangeText(text, start, end, "end");
    element.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText" }));
  }

  function selectAll(element) {
    var tag = element && element.tagName && element.tagName.toLowerCase();
    if (tag === "input" || tag === "textarea") {
      element.focus({ preventScroll: true });
      element.select();
      return;
    }
    var selection = window.getSelection();
    if (!selection) return;
    selection.removeAllRanges();
    var range = document.createRange();
    range.selectNodeContents(element || document.body);
    selection.addRange(range);
  }

  function defaultItems(context) {
    var target = context.target;
    var editable = context.editable;
    var selectionText = context.selectionText;
    var savedRange = context.range;
    var inputStart = context.inputStart;
    var inputEnd = context.inputEnd;
    var items = [];

    if (editable) {
      items.push(
        {
          label: "撤销",
          shortcut: "Ctrl+Z",
          action: function () {
            target.focus({ preventScroll: true });
            exec("undo");
          },
        },
        {
          label: "重做",
          shortcut: "Ctrl+Y",
          action: function () {
            target.focus({ preventScroll: true });
            exec("redo");
          },
        },
        { separator: true },
      );
    }

    items.push(
      {
        label: "剪切",
        shortcut: "Ctrl+X",
        disabled: !editable || !selectionText,
        action: function () {
          return copyText(selectionText).then(function (ok) {
            if (!ok || !target) return;
            target.focus({ preventScroll: true });
            if (target.tagName && /^(input|textarea)$/i.test(target.tagName)) {
              var start = inputStart == null ? 0 : inputStart;
              var end = inputEnd == null ? start : inputEnd;
              target.setRangeText("", start, end, "end");
              target.dispatchEvent(
                new InputEvent("input", { bubbles: true, inputType: "deleteContentBackward" }),
              );
            } else if (restoreRange(savedRange)) {
              exec("delete");
            }
          });
        },
      },
      {
        label: "复制",
        shortcut: "Ctrl+C",
        disabled: !selectionText,
        action: function () {
          return copyText(selectionText);
        },
      },
      {
        label: "粘贴",
        shortcut: "Ctrl+V",
        disabled: !editable,
        action: function () {
          return readClipboardText().then(function (text) {
            if (!text || !target) return;
            target.focus({ preventScroll: true });
            if (target.tagName && /^(input|textarea)$/i.test(target.tagName)) {
              replaceInputSelection(target, text);
            } else {
              restoreRange(savedRange);
              exec("insertText", false, text);
            }
          });
        },
      },
      { separator: true },
      {
        label: "全选",
        shortcut: "Ctrl+A",
        action: function () {
          selectAll(target);
        },
      },
      { separator: true },
      {
        label: "重新加载插件界面",
        action: function () {
          location.reload();
        },
      },
    );

    return items;
  }

  function buildContext(event, target) {
    var editable = isEditable(target);
    var inputStart = null;
    var inputEnd = null;
    var tag = target && target.tagName && target.tagName.toLowerCase();
    if (tag === "input" || tag === "textarea") {
      inputStart = target.selectionStart;
      inputEnd = target.selectionEnd;
    }
    return {
      x: event.clientX,
      y: event.clientY,
      target: target,
      editable: editable,
      selectionText: elementSelectionText(target),
      range: clonedRange(),
      inputStart: inputStart,
      inputEnd: inputEnd,
    };
  }

  function normalizeItems(items) {
    if (!Array.isArray(items)) return [];
    var result = [];
    for (var i = 0; i < items.length; i += 1) {
      var item = items[i];
      if (!item) continue;
      if (item === "-" || item.separator === true || item.kind === "separator") {
        if (result.length && result[result.length - 1].separator !== true) {
          result.push({ separator: true });
        }
        continue;
      }
      if (typeof item.label !== "string" || !item.label.trim()) continue;
      result.push(item);
    }
    if (result.length && result[result.length - 1].separator === true) result.pop();
    return result;
  }

  function actionable(item) {
    return item && item.separator !== true && !item.disabled && typeof item.label === "string";
  }

  function ensureHost() {
    if (host) return;
    host = document.createElement("div");
    host.id = "kitova-plugin-context-menu";
    host.style.cssText =
      "all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647";
    shadow = host.attachShadow({ mode: "closed" });
    var style = document.createElement("style");
    style.textContent = [
      ":host { color-scheme: light; }",
      ":host(.kt-dark) { color-scheme: dark; }",
      ".menu{--bg:#fff;--bg-hover:#f1f4f4;--border:#ced4d7;--text:#131719;--muted:#626b70;--accent:#1b6c80;--danger:#b4232c;position:fixed;min-width:196px;max-width:320px;max-height:420px;overflow:auto;padding:4px;background:var(--bg);border:1px solid var(--border);border-radius:8px;box-shadow:0 10px 28px rgba(16,20,23,.2);font:13px/1.4 'Segoe UI Variable Text','Segoe UI','Microsoft YaHei UI',sans-serif;color:var(--text);user-select:none}",
      ":host(.kt-dark) .menu{--bg:#1a1e20;--bg-hover:#262c2f;--border:#3b4448;--text:#f3f5f5;--muted:#969da0;--accent:#66b4c5;--danger:#ef6b76}",
      ".item{display:grid;grid-template-columns:16px auto minmax(72px,1fr) auto;align-items:center;gap:6px;width:100%;min-height:30px;padding:4px 8px 4px 4px;border:0;border-radius:6px;background:transparent;color:inherit;text-align:left;font:inherit;cursor:default}",
      ".item:hover,.item:focus-visible{background:var(--bg-hover);outline:0}",
      ".item.danger{color:var(--danger)}",
      ".item:disabled{color:var(--muted);opacity:.55}",
      ".check{width:16px;text-align:center;color:var(--accent);font-size:11px}",
      ".icon{font-family:'Segoe Fluent Icons','Segoe MDL2 Assets';font-size:14px}",
      ".label{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}",
      ".shortcut{padding-left:18px;color:var(--muted);font-size:11px;white-space:nowrap}",
      ".sep{height:1px;margin:4px 6px;background:var(--border)}",
      "@media (prefers-reduced-motion:no-preference){.menu{animation:kt-menu-in 120ms cubic-bezier(.2,.8,.2,1)}}",
      "@keyframes kt-menu-in{from{opacity:0;transform:scale(.98)}to{opacity:1;transform:scale(1)}}",
    ].join("");
    shadow.appendChild(style);
    document.documentElement.appendChild(host);
  }

  function close(restoreFocus) {
    if (!isOpen) return;
    isOpen = false;
    activeIndex = -1;
    menuItems = [];
    if (menu) {
      menu.remove();
      menu = null;
    }
    if (restoreFocus && previousFocus && typeof previousFocus.focus === "function") {
      previousFocus.focus({ preventScroll: true });
    }
    previousFocus = null;
  }

  function focusIndex(index) {
    if (!menu) return;
    activeIndex = index;
    var target = menu.querySelector('[data-index="' + index + '"]');
    if (target) target.focus({ preventScroll: true });
  }

  function moveActive(step) {
    if (!menuItems.length) return;
    var index = activeIndex;
    for (var attempt = 0; attempt < menuItems.length; attempt += 1) {
      index = (index + step + menuItems.length) % menuItems.length;
      if (actionable(menuItems[index])) {
        focusIndex(index);
        return;
      }
    }
  }

  function runItem(item) {
    if (!actionable(item)) return;
    close(false);
    var action = item.action || item.run || item.onSelect;
    if (typeof action !== "function") return;
    try {
      Promise.resolve(action()).catch(function (error) {
        console.error("[Kitova] 右键菜单操作失败:", error);
      });
    } catch (error) {
      console.error("[Kitova] 右键菜单操作失败:", error);
    }
  }

  function render(items, x, y) {
    ensureHost();
    close(false);
    menuItems = normalizeItems(items);
    if (!menuItems.length) return;
    previousFocus = document.activeElement;
    host.classList.toggle(
      "kt-dark",
      document.documentElement.dataset.theme === "dark" ||
        (document.documentElement.dataset.theme !== "light" &&
          window.matchMedia &&
          window.matchMedia("(prefers-color-scheme: dark)").matches),
    );

    menu = document.createElement("div");
    menu.className = "menu";
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", "右键菜单");
    menu.addEventListener("contextmenu", function (event) {
      event.preventDefault();
      event.stopPropagation();
    });
    menu.addEventListener("pointerdown", function (event) {
      event.stopPropagation();
    });
    menu.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        close(true);
      } else if (event.key === "ArrowDown") {
        event.preventDefault();
        moveActive(1);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        moveActive(-1);
      } else if (event.key === "Home") {
        event.preventDefault();
        activeIndex = -1;
        moveActive(1);
      } else if (event.key === "End") {
        event.preventDefault();
        activeIndex = menuItems.length;
        moveActive(-1);
      } else if (event.key === "Tab") {
        close(false);
      }
    });

    for (var i = 0; i < menuItems.length; i += 1) {
      var item = menuItems[i];
      if (item.separator === true) {
        var separator = document.createElement("div");
        separator.className = "sep";
        separator.setAttribute("role", "separator");
        menu.appendChild(separator);
        continue;
      }
      var button = document.createElement("button");
      button.type = "button";
      button.className = "item" + (item.danger ? " danger" : "");
      button.setAttribute("role", "menuitem");
      button.setAttribute("data-index", String(i));
      button.disabled = Boolean(item.disabled);
      button.tabIndex = -1;

      var check = document.createElement("span");
      check.className = "check";
      check.textContent = item.checked ? "✓" : "";
      button.appendChild(check);

      if (item.icon) {
        var icon = document.createElement("span");
        icon.className = "icon";
        icon.textContent = item.icon;
        button.appendChild(icon);
      } else {
        var blankIcon = document.createElement("span");
        button.appendChild(blankIcon);
      }

      var label = document.createElement("span");
      label.className = "label";
      label.textContent = item.label;
      button.appendChild(label);

      if (item.shortcut) {
        var shortcut = document.createElement("span");
        shortcut.className = "shortcut";
        shortcut.textContent = item.shortcut;
        button.appendChild(shortcut);
      }

      button.addEventListener(
        "mouseenter",
        (function (index) {
          return function () {
            activeIndex = index;
          };
        })(i),
      );
      button.addEventListener(
        "click",
        (function (current) {
          return function () {
            runItem(current);
          };
        })(item),
      );
      menu.appendChild(button);
    }

    shadow.appendChild(menu);
    isOpen = true;
    var rect = menu.getBoundingClientRect();
    var width = rect.width || 210;
    var height = rect.height || Math.max(44, menuItems.length * 31);
    menu.style.left = Math.round(Math.max(8, Math.min(x, window.innerWidth - width - 8))) + "px";
    menu.style.top = Math.round(Math.max(8, Math.min(y, window.innerHeight - height - 8))) + "px";
    activeIndex = -1;
    moveActive(1);
  }

  async function handleContextMenu(event) {
    if (event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();

    var target = event.target;
    var context = buildContext(event, target);
    var sequence = ++requestSequence;
    var items = null;
    for (var i = providers.length - 1; i >= 0; i -= 1) {
      try {
        var candidate = await providers[i](context);
        if (sequence !== requestSequence) return;
        if (candidate !== null && candidate !== undefined) {
          items = candidate;
          break;
        }
      } catch (error) {
        console.error("[Kitova] 插件右键菜单 provider 失败:", error);
      }
    }
    if (sequence !== requestSequence) return;
    render(items === null ? defaultItems(context) : items, event.clientX, event.clientY);
  }

  window.addEventListener("contextmenu", handleContextMenu, false);
  window.addEventListener(
    "pointerdown",
    function (event) {
      if (!isOpen) return;
      if (host && event.composedPath && event.composedPath().indexOf(host) !== -1) return;
      close(false);
    },
    true,
  );
  window.addEventListener("blur", function () {
    close(false);
  });
  window.addEventListener("resize", function () {
    close(false);
  });
  document.addEventListener(
    "scroll",
    function () {
      close(false);
    },
    true,
  );

  window.KitovaContextMenu = {
    /**
     * 注册当前页面的右键菜单来源。返回清理函数。
     * provider 返回 null / undefined 时交给更早注册的 provider 或默认菜单。
     */
    use: function (provider) {
      if (typeof provider !== "function") {
        throw new TypeError("KitovaContextMenu.use 需要函数");
      }
      providers.push(provider);
      return function () {
        var index = providers.indexOf(provider);
        if (index >= 0) providers.splice(index, 1);
      };
    },
    /** 直接显示菜单；坐标省略时使用当前视口中心。 */
    show: function (items, options) {
      options = options || {};
      var x = typeof options.x === "number" ? options.x : Math.round(window.innerWidth / 2);
      var y = typeof options.y === "number" ? options.y : Math.round(window.innerHeight / 2);
      render(items, x, y);
    },
    close: close,
  };
})();
