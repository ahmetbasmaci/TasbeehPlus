import type { WirdProgress } from '../types/models';

/** Closest to its goal first; a finished wird goes under everything still open. */
export function byCloseness(a: WirdProgress, b: WirdProgress): number {
  return (
    Number(a.isCompletedToday) - Number(b.isCompletedToday) || b.todayCount / b.dailyTarget - a.todayCount / a.dailyTarget
  );
}

/** The recognizer only knows Arabic, so a dhikr has Arabic letters and no letters of another language. */
export function isArabicPhrase(phrase: string): boolean {
  return /\p{Script=Arabic}/u.test(phrase) && !/(?!\p{Script=Arabic})\p{L}/u.test(phrase);
}
