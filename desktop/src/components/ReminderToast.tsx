import { useEffect, useState } from 'react';
import { Bell, X } from 'lucide-react';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import type { ReminderPayload } from '../types/models';

interface ReminderToastProps {
  payload: ReminderPayload;
  onDismiss: () => void;
}

const RING_RADIUS = 13;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

export function ReminderToast({ payload, onDismiss }: ReminderToastProps) {
  const durationMs = UI_LIMITS.REMINDER_AUTO_DISMISS_MS;
  const [remainingMs, setRemainingMs] = useState<number>(durationMs);

  useEffect(() => {
    setRemainingMs(durationMs);
    const start = performance.now();
    let rafId = 0;

    const tick = (now: number) => {
      const elapsed = now - start;
      const left = Math.max(0, durationMs - elapsed);
      setRemainingMs(left);
      if (left <= 0) {
        onDismiss();
        return;
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [payload, durationMs, onDismiss]);

  const ratio = Math.max(0, Math.min(1, remainingMs / durationMs));
  const strokeDashoffset = RING_CIRCUMFERENCE * (1 - ratio);
  const secondsLeft = Math.ceil(remainingMs / 1000);

  const hasWirdTarget = payload.dailyTarget !== null && payload.dailyTarget > 0;
  const wirdPct = hasWirdTarget
    ? Math.min(100, Math.round(((payload.todayCount ?? 0) / (payload.dailyTarget ?? 1)) * 100))
    : 0;

  return (
    <aside
      role="status"
      aria-live="polite"
      className="fixed bottom-5 right-5 z-40 max-w-sm w-full p-4 rounded-2xl bg-[#10171c] border border-emerald-500/45 shadow-2xl space-y-3"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-[#f3c872] text-xs font-semibold">
          <Bell className="w-4 h-4" strokeWidth={1.8} />
          <span>{APP_STRINGS.reminder.header}</span>
        </div>

        {/* Circular countdown progress ring + close button */}
        <div className="flex items-center gap-2">
          <div className="relative w-8 h-8 flex items-center justify-center" aria-hidden="true">
            <svg width="32" height="32" className="-rotate-90">
              <circle
                cx="16"
                cy="16"
                r={RING_RADIUS}
                fill="none"
                stroke="rgba(236, 243, 240, 0.12)"
                strokeWidth="2.5"
              />
              <circle
                cx="16"
                cy="16"
                r={RING_RADIUS}
                fill="none"
                stroke="#10b981"
                strokeWidth="2.5"
                strokeLinecap="round"
                strokeDasharray={RING_CIRCUMFERENCE}
                strokeDashoffset={strokeDashoffset}
              />
            </svg>
            <span className="absolute text-[11px] font-bold tabular-nums text-[#ecf3f0]">
              {secondsLeft}
            </span>
          </div>

          <button
            type="button"
            onClick={onDismiss}
            aria-label={APP_STRINGS.actions.close}
            className="p-1.5 rounded-lg text-[#9cb3aa] hover:text-[#ecf3f0] hover:bg-[#1c2830] transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      <p className="font-dhikr text-2xl font-bold text-[#ecf3f0] leading-snug">{payload.phrase}</p>

      <p className="text-xs text-emerald-300 font-medium leading-relaxed">{payload.subtitle}</p>

      {hasWirdTarget && (
        <div className="space-y-1">
          <div className="h-1.5 w-full rounded-full bg-[#090d10] overflow-hidden">
            <div
              className="h-full rounded-full bg-emerald-500 transition-all duration-300"
              style={{ width: `${wirdPct}%` }}
            />
          </div>
          <div className="flex items-center justify-between text-[11px] text-[#9cb3aa] tabular-nums">
            <span>
              {payload.todayCount ?? 0} / {payload.dailyTarget}
            </span>
            <span>{wirdPct}%</span>
          </div>
        </div>
      )}
    </aside>
  );
}
