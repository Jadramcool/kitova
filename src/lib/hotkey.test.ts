import { describe, expect, it } from "vitest";

import {
  formatHotkey,
  formatHotkeyParts,
  isClearGesture,
  isModifierOnly,
  resolveHotkeyInput,
} from "./hotkey";
import type { KeyLike } from "./hotkey";

/** 造一个按键事件：只需要判定用得到的那几个字段 */
function key(code: string, mods: Partial<Omit<KeyLike, "code">> = {}): KeyLike {
  return {
    code,
    ctrlKey: mods.ctrlKey ?? false,
    altKey: mods.altKey ?? false,
    shiftKey: mods.shiftKey ?? false,
    metaKey: mods.metaKey ?? false,
  };
}

describe("isModifierOnly", () => {
  it("左右两侧的修饰键都算", () => {
    for (const c of ["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight"]) {
      expect(isModifierOnly(key(c))).toBe(true);
    }
    expect(isModifierOnly(key("MetaRight"))).toBe(true);
  });

  it("普通键不算", () => {
    expect(isModifierOnly(key("KeyP"))).toBe(false);
    expect(isModifierOnly(key("Space"))).toBe(false);
  });
});

describe("isClearGesture", () => {
  it("Backspace 与 Escape 是清除", () => {
    expect(isClearGesture(key("Backspace"))).toBe(true);
    expect(isClearGesture(key("Escape"))).toBe(true);
  });

  it("⬅ 带修饰键时不是清除 —— Ctrl+Backspace 是用户的组合键，不该把热键抹掉", () => {
    expect(isClearGesture(key("Backspace", { ctrlKey: true }))).toBe(false);
    expect(isClearGesture(key("Escape", { altKey: true }))).toBe(false);
  });

  it("Shift+Backspace 仍然算清除（Shift 不参与这个判断）", () => {
    // 与原先的实现一致：只挡 ctrl / alt / meta 三个
    expect(isClearGesture(key("Backspace", { shiftKey: true }))).toBe(true);
  });

  it("别的键不是清除", () => {
    expect(isClearGesture(key("Delete"))).toBe(false);
  });
});

describe("resolveHotkeyInput", () => {
  it("只按修饰键 → 继续等主键", () => {
    expect(resolveHotkeyInput(key("ControlLeft", { ctrlKey: true }))).toEqual({ kind: "ignore" });
  });

  it("Backspace → 清除", () => {
    expect(resolveHotkeyInput(key("Backspace"))).toEqual({ kind: "clear" });
  });

  it("单个键（无修饰）也成立：F5 / Space", () => {
    expect(resolveHotkeyInput(key("F5"))).toEqual({ kind: "set", value: "F5" });
    expect(resolveHotkeyInput(key("Space"))).toEqual({ kind: "set", value: "Space" });
  });

  it("组合键按 ctrl → alt → shift → super 的固定顺序拼", () => {
    const e = key("KeyP", { ctrlKey: true, altKey: true, shiftKey: true, metaKey: true });
    expect(resolveHotkeyInput(e)).toEqual({ kind: "set", value: "ctrl+alt+shift+super+KeyP" });
  });

  it("顺序与按键先后无关 —— 同一个组合键只能有一种字符串", () => {
    // 后端按精确串匹配，顺序不定就认不出同一个热键
    expect(resolveHotkeyInput(key("KeyP", { altKey: true, ctrlKey: true }))).toEqual(
      resolveHotkeyInput(key("KeyP", { ctrlKey: true, altKey: true })),
    );
  });

  it("Meta 写成 super（与 Rust 侧一致）", () => {
    expect(resolveHotkeyInput(key("KeyP", { metaKey: true }))).toEqual({
      kind: "set",
      value: "super+KeyP",
    });
  });

  it("存的是物理键名（e.code 风格），不是字符", () => {
    // 这样不受键盘布局影响：同一物理键在中文/英文布局下都是 Digit1
    expect(resolveHotkeyInput(key("Digit1", { ctrlKey: true }))).toEqual({
      kind: "set",
      value: "ctrl+Digit1",
    });
  });

  it("Ctrl+Backspace 产出组合键，而不是清除", () => {
    expect(resolveHotkeyInput(key("Backspace", { ctrlKey: true }))).toEqual({
      kind: "set",
      value: "ctrl+Backspace",
    });
  });
});

describe("formatHotkey", () => {
  it("修饰键与物理键码转成可读键名", () => {
    expect(formatHotkey("ctrl+alt+KeyP")).toBe("Ctrl + Alt + P");
  });

  it("单段原样", () => {
    expect(formatHotkey("F5")).toBe("F5");
  });

  it("空串给空串", () => {
    expect(formatHotkey("")).toBe("");
  });

  it("兼容历史遗留的小写 space 拼写", () => {
    expect(formatHotkey("space")).toBe("Space");
    expect(formatHotkey("ctrl+space")).toBe("Ctrl + Space");
  });

  it("录入路径产出的大写 Space 本来就不用转换", () => {
    expect(formatHotkey("ctrl+Space")).toBe("Ctrl + Space");
  });

  it("键帽逐段显示，数字与方向键也可读", () => {
    expect(formatHotkeyParts("ctrl+shift+Digit1")).toEqual(["Ctrl", "Shift", "1"]);
    expect(formatHotkeyParts("ctrl+alt+keyt")).toEqual(["Ctrl", "Alt", "T"]);
    expect(formatHotkeyParts("ctrl+ArrowUp")).toEqual(["Ctrl", "Up"]);
    expect(formatHotkeyParts("")).toEqual([]);
  });
});
