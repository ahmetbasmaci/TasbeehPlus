import { useEffect } from 'react';

/** Lets the desktop show through around a pop-up or floating window. */
export function useTransparentWindow() {
  useEffect(() => {
    document.documentElement.classList.add('overlay-mode');
    return () => document.documentElement.classList.remove('overlay-mode');
  }, []);
}
