const NAMED_KEYS = ['Space', 'Tab', 'Home', 'End', 'Insert', 'Delete', 'PageUp', 'PageDown'];

/** "Ctrl+Alt+0" from a key press, or null while it is not a usable shortcut yet. */
export function shortcutFromEvent(e: KeyboardEvent): string | null {
  const key =
    /^(?:Digit|Numpad)([0-9])$/.exec(e.code)?.[1] ??
    /^Key([A-Z])$/.exec(e.code)?.[1] ??
    /^F(?:[1-9]|1[0-2])$/.exec(e.code)?.[0] ??
    (NAMED_KEYS.includes(e.code) ? e.code : null);
  if (!key) return null;
  const modifiers = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter(Boolean);
  const isFunctionKey = /^F\d+$/.test(key);
  return modifiers.length || isFunctionKey ? [...modifiers, key].join('+') : null;
}
