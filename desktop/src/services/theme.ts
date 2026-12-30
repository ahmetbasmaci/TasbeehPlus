import { useSyncExternalStore } from 'react';
import type { PaletteChoice, ThemeChoice } from '../types/models';

export type { PaletteChoice, ThemeChoice };

const THEME_KEY = 'tasbeehplus.theme';
const PALETTE_KEY = 'tasbeehplus.palette';
const systemLight = window.matchMedia('(prefers-color-scheme: light)');
const listeners = new Set<() => void>();

function readTheme(): ThemeChoice {
  const saved = localStorage.getItem(THEME_KEY);
  return saved === 'light' || saved === 'system' ? saved : 'dark';
}

function readPalette(): PaletteChoice {
  const saved = localStorage.getItem(PALETTE_KEY);
  return saved === 'warm' || saved === 'emerald' ? saved : 'slate';
}

function apply() {
  const theme = readTheme();
  const palette = readPalette();
  const light = theme === 'light' || (theme === 'system' && systemLight.matches);
  document.documentElement.dataset.theme = light ? 'light' : 'dark';
  document.documentElement.dataset.palette = palette;
  listeners.forEach((notify) => notify());
}

/** Applies the saved theme & palette and keeps every window of the app on the same look. */
export function initTheme() {
  apply();
  systemLight.addEventListener('change', apply);
  window.addEventListener('storage', apply);
}

export function setTheme(choice: ThemeChoice) {
  localStorage.setItem(THEME_KEY, choice);
  apply();
}

export function setPalette(choice: PaletteChoice) {
  localStorage.setItem(PALETTE_KEY, choice);
  apply();
}

export function syncAppearance(theme: ThemeChoice, palette: PaletteChoice) {
  if (readTheme() !== theme) localStorage.setItem(THEME_KEY, theme);
  if (readPalette() !== palette) localStorage.setItem(PALETTE_KEY, palette);
  apply();
}

export function useTheme(): ThemeChoice {
  return useSyncExternalStore((notify) => {
    listeners.add(notify);
    return () => listeners.delete(notify);
  }, readTheme);
}

export function usePalette(): PaletteChoice {
  return useSyncExternalStore((notify) => {
    listeners.add(notify);
    return () => listeners.delete(notify);
  }, readPalette);
}
