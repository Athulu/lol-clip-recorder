/** Klawisze o stałych nazwach; te same nazwy i kody zna `src-tauri/src/hotkey.rs`. */
const NAMED_KEYS: Record<number, string> = {
  19: "Pause",
  32: "Space",
  33: "PageUp",
  34: "PageDown",
  35: "End",
  36: "Home",
  37: "Left",
  38: "Up",
  39: "Right",
  40: "Down",
  45: "Insert",
  46: "Delete",
  186: ";",
  187: "=",
  188: ",",
  189: "-",
  190: ".",
  191: "/",
  192: "`",
  219: "[",
  220: "\\",
  221: "]",
  222: "'",
};

/** `keyCode` w WebView2 to kod klawisza Windows, którego potrzebuje `RegisterHotKey`. */
function keyName(code: number): string | null {
  const isLetterOrDigit = (code >= 65 && code <= 90) || (code >= 48 && code <= 57);
  if (isLetterOrDigit) return String.fromCharCode(code);
  if (code >= 96 && code <= 105) return `Num${code - 96}`;
  // F12 rezerwuje system dla debuggerów.
  if (code >= 112 && code <= 122) return `F${code - 111}`;
  return NAMED_KEYS[code] ?? null;
}

export type KeyPress = Pick<
  KeyboardEvent,
  "keyCode" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey"
>;

export type HeldModifiers = Pick<KeyPress, "ctrlKey" | "altKey" | "shiftKey">;

export const modifierNames = (press: HeldModifiers): string[] => [
  ...(press.ctrlKey ? ["Ctrl"] : []),
  ...(press.altKey ? ["Alt"] : []),
  ...(press.shiftKey ? ["Shift"] : []),
];

/** Sam Ctrl, Alt, Shift lub Win to dopiero początek skrótu. */
export const isModifier = (press: KeyPress) => [16, 17, 18, 91, 92].includes(press.keyCode);

/** Skrót w postaci zapisywanej w ustawieniach, np. `Ctrl+F3`. `null`, gdy się nie nadaje. */
export function hotkeyFrom(press: KeyPress): string | null {
  const key = keyName(press.keyCode);
  // Skróty z klawiszem Windows należą do systemu.
  if (!key || press.metaKey) return null;
  return [...modifierNames(press), key].join("+");
}

export const hotkeyLabel = (hotkey: string) => hotkey.split("+").join(" + ");
