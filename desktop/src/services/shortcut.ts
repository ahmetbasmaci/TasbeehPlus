const NAMED_KEYS = ['Space', 'Tab', 'Home', 'End', 'Insert', 'Delete', 'PageUp', 'PageDown'];
const RESERVED = new Set([
  'ctrl+c',
  'ctrl+v',
  'ctrl+x',
  'ctrl+z',
  'ctrl+y',
  'ctrl+a',
  'ctrl+s',
  'ctrl+p',
  'alt+tab',
  'alt+f4',
  'shift+tab',
]);

export function isForbiddenShortcut(spec: string): boolean {
  const norm = spec.trim().toLowerCase().replace(/\s+/g, '');
  if (!norm) return false;
  if (RESERVED.has(norm)) return true;
  const parts = norm.split('+');
  const hasSafeMod = parts.some((p) => p === 'ctrl' || p === 'alt');
  const hasShift = parts.includes('shift');
  const key = parts[parts.length - 1] ?? '';
  return hasShift && !hasSafeMod && /^[a-z0-9]$/.test(key);
}

/** "Ctrl+Alt+0" from a key press, or null while it is not a usable or safe shortcut. */
export function shortcutFromEvent(e: KeyboardEvent): string | null {
  const key =
    /^(?:Digit|Numpad)([0-9])$/.exec(e.code)?.[1] ??
    /^Key([A-Z])$/.exec(e.code)?.[1] ??
    /^F(?:[1-9]|1[0-2])$/.exec(e.code)?.[0] ??
    (NAMED_KEYS.includes(e.code) ? e.code : null);
  if (!key) return null;
  const modifiers = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter(Boolean);
  const isFunctionKey = /^F\d+$/.test(key);
  if (!modifiers.length && !isFunctionKey) return null;
  const candidate = [...modifiers, key].join('+');
  return isForbiddenShortcut(candidate) ? null : candidate;
}
