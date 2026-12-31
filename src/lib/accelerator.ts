/** Turning a key press into the accelerator text the Rust side parses. */

type Press = Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

// Physical keys, so a shortcut does not change with the keyboard language.
const NAMED: Record<string, string> = {
  Space: "Space", Tab: "Tab", Enter: "Enter", Delete: "Delete", Insert: "Insert", Home: "Home", End: "End",
  PageUp: "PageUp", PageDown: "PageDown", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left",
  ArrowRight: "Right", Comma: "Comma", Period: "Period", Minus: "Minus"
};

function keyName(code: string): string | null {
  const single = /^(?:Key([A-Z])|Digit(\d))$/.exec(code);
  if (single) return single[1] ?? single[2];
  if (/^F([1-9]|1\d|2[0-4])$/.test(code)) return code;
  return NAMED[code] ?? null;
}

/** The modifiers held, in the order Owl writes them. */
export function heldModifiers(press: Press): string[] {
  return [press.ctrlKey && "Ctrl", press.altKey && "Alt", press.shiftKey && "Shift", press.metaKey && "Win"]
    .filter((name): name is string => Boolean(name));
}

/** The whole chord, or null while only modifiers (or an unusable key) are down. */
export function toAccelerator(press: Press): string | null {
  const key = keyName(press.code);
  return key === null ? null : [...heldModifiers(press), key].join("+");
}

export function showKeys(accelerator: string): string {
  return accelerator.split("+").join(" + ");
}
