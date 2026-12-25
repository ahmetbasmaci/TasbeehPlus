import { Bell, CheckCircle2, X } from 'lucide-react';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import type { CelebrationPayload, ReminderPayload } from '../types/models';
import { BeadBurst, Button, CountdownLine, cx, IconButton, ProgressBar } from './ui';

const FRAME = 'relative flex w-full max-w-md flex-col overflow-hidden rounded-card border bg-surface p-5 shadow-float';

/** Shown inside the app and in the desktop pop-up window. */
export function CelebrationCard({ payload, onClose, fill = false }: { payload: CelebrationPayload; onClose: () => void; fill?: boolean }) {
  const text = APP_STRINGS.celebration;
  return (
    <div role="alertdialog" aria-label={text.one} className={cx(FRAME, 'items-center justify-between gap-3 border-done text-center', fill && 'h-full')}>
      <BeadBurst />
      <p className="flex items-center gap-2 text-title font-bold text-done">
        <CheckCircle2 className="size-5" aria-hidden />
        {payload.allWirdsCompleted ? text.all : text.one}
      </p>
      <div>
        <p className="font-dhikr text-dhikr-lg font-bold text-ink">{payload.dhikrName}</p>
        <p className="text-body text-ink-2 tabular-nums">
          {payload.dailyTarget} · {text.wish}
        </p>
      </div>
      <Button variant="primary" onClick={onClose}>
        {APP_STRINGS.actions.praise}
      </Button>
      <div className="w-full">
        <CountdownLine durationMs={UI_LIMITS.OVERLAY_AUTO_DISMISS_MS} onEnd={onClose} />
      </div>
    </div>
  );
}

export function ReminderCard({ payload, onClose, fill = false }: { payload: ReminderPayload; onClose: () => void; fill?: boolean }) {
  return (
    <div role="status" className={cx(FRAME, 'justify-between gap-3 border-line', fill && 'h-full')}>
      <div className="flex items-center justify-between">
        <p className="flex items-center gap-2 text-body font-semibold text-ink-2">
          <Bell className="size-4" aria-hidden />
          {APP_STRINGS.reminder.title}
        </p>
        <IconButton icon={X} label={APP_STRINGS.actions.close} onClick={onClose} />
      </div>
      <p className="line-clamp-2 font-dhikr text-dhikr-lg font-bold text-ink">{payload.phrase}</p>
      <p className="text-body text-ink-2">{payload.subtitle}</p>
      {payload.dailyTarget !== null && payload.dailyTarget > 0 && (
        <ProgressBar value={payload.todayCount ?? 0} target={payload.dailyTarget} label={payload.dhikrName} />
      )}
      <CountdownLine durationMs={UI_LIMITS.REMINDER_AUTO_DISMISS_MS} onEnd={onClose} />
    </div>
  );
}
