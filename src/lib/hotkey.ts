/**
 * 热键录入的纯逻辑。
 *
 * 原先全在 `HotkeyInput.vue` 的 `onKeydown` 里，靠一个 `KeyboardEvent` 直接改状态，
 * 测试够不着。这里把「一次按键该怎么理解」拆成纯判定：
 * 输入只用到 `code` 与四个修饰键布尔值，其余字段（`key`、`repeat`…）一概不看 ——
 * 存的是 **winit Code 风格**的物理键名（`KeyP` / `Digit1` / `Space` / `ArrowUp`），
 * 与宿主 Rust 侧解析的是同一套。
 */

/** 纯修饰键：按下去只表示"还在等主键"，不该产出热键值 */
export const MODIFIER_CODES: ReadonlySet<string> = new Set([
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
]);

/** 判定所需的按键信息（`KeyboardEvent` 结构上兼容，测试里可以只给这几个字段） */
export interface KeyLike {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** 一次按键的三种结论 */
export type HotkeyInputResult =
  /** 只按了修饰键 —— 继续等主键，什么都不做 */
  | { kind: "ignore" }
  /** 清除手势（Backspace / Escape，且没同时按修饰键） */
  | { kind: "clear" }
  /** 得到一个新的热键值 */
  | { kind: "set"; value: string };

/** 是不是「只按了修饰键」 */
export function isModifierOnly(e: KeyLike): boolean {
  return MODIFIER_CODES.has(e.code);
}

/**
 * 是不是清除手势。
 *
 * 要求**没按任何修饰键**：`Ctrl+Backspace` 是用户的组合键，不该被当成"清空"。
 */
export function isClearGesture(e: KeyLike): boolean {
  if (e.ctrlKey || e.altKey || e.metaKey) return false;
  return e.code === "Backspace" || e.code === "Escape";
}

/**
 * 把一次按键理解成结论。
 *
 * 修饰键的顺序固定为 `ctrl → alt → shift → super`，与 Rust 侧解析器一致 ——
 * 顺序不定的话同一个组合键会存出两种字符串，后端按精确串匹配就认不出来了。
 *
 * 注意 `Shift` 的处境：它既是修饰键又可能是主键。按下 `ShiftLeft` 本身会被当成
 * "还在等主键"忽略掉，但 `Shift` 与其他键同时按下时它作为修饰键写进结果。
 */
export function resolveHotkeyInput(e: KeyLike): HotkeyInputResult {
  if (isModifierOnly(e)) return { kind: "ignore" };
  if (isClearGesture(e)) return { kind: "clear" };

  const parts: string[] = [];
  if (e.ctrlKey) parts.push("ctrl");
  if (e.altKey) parts.push("alt");
  if (e.shiftKey) parts.push("shift");
  if (e.metaKey) parts.push("super");
  parts.push(e.code);
  return { kind: "set", value: parts.join("+") };
}

const HOTKEY_LABELS: Readonly<Record<string, string>> = {
  ctrl: "Ctrl",
  control: "Ctrl",
  ControlLeft: "Ctrl",
  ControlRight: "Ctrl",
  alt: "Alt",
  AltLeft: "Alt",
  AltRight: "Alt",
  shift: "Shift",
  ShiftLeft: "Shift",
  ShiftRight: "Shift",
  meta: "Win",
  super: "Win",
  MetaLeft: "Win",
  MetaRight: "Win",
  space: "Space",
  Space: "Space",
  Escape: "Esc",
  Backspace: "Backspace",
  Enter: "Enter",
  Tab: "Tab",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  PageUp: "Page Up",
  PageDown: "Page Down",
};

function displayHotkeyPart(part: string) {
  const known = HOTKEY_LABELS[part];
  if (known) return known;
  if (/^key[a-z]$/i.test(part)) return part.slice(3).toUpperCase();
  if (/^digit\d$/i.test(part)) return part.slice(5);
  if (/^F\d+$/.test(part)) return part;
  if (/^[a-z]$/.test(part)) return part.toUpperCase();
  return part;
}

/** 存储值 → 用户可读的键名列表；空串仍返回空数组。 */
export function formatHotkeyParts(v: string): string[] {
  if (!v) return [];
  return v.split("+").filter(Boolean).map(displayHotkeyPart);
}

/**
 * 存储值 → 显示值。
 *
 * 修饰键统一大小写，物理键码还原成用户看到的键名
 * （`ctrl+alt+KeyP` → `Ctrl + Alt + P`）。
 */
export function formatHotkey(v: string): string {
  return formatHotkeyParts(v).join(" + ");
}
