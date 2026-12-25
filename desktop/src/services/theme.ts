import { useSyncExternalStore } from 'react';

export type ThemeChoice = 'dark' | 'light' | 'system';

const STORAGE_KEY = 'tasbeehplus.theme';
const systemLight = window.matchMedia('(prefers-color-scheme: light)');
const listeners = new Set<() => void>();

function readChoice(): ThemeChoice {
  const saved = localStorage.getItem(STORAGE_KEY);
  return saved === 'light' || saved === 'system' ? saved : 'dark';
}

function apply() {
  const choice = readChoice();
  const light = choice === 'light' || (choice === 'system' && systemLight.matches);
  document.documentElement.dataset.theme = light ? 'light' : 'dark';
  listeners.forEach((notify) => notify());
}

/** Applies the saved theme and keeps every window of the app on the same one. */
export function initTheme() {
  apply();
  systemLight.addEventListener('change', apply);
  window.addEventListener('storage', apply);
}

export function setTheme(choice: ThemeChoice) {
  localStorage.setItem(STORAGE_KEY, choice);
  apply();
}

export function useTheme(): ThemeChoice {
  return useSyncExternalStore((notify) => {
    listeners.add(notify);
    return () => listeners.delete(notify);
  }, readChoice);
}
