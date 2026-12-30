import { useEffect, useState } from 'react';
import { BellOff, Clock, Mic, MicOff } from 'lucide-react';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { PipelineStatus } from '../types/models';
import { Badge, Button, LevelMeter } from './ui';

export const isLive = (status: PipelineStatus) => status.isListening && !status.isPaused;

export function statusText(status: PipelineStatus): string {
  if (!status.modelsReady) return APP_STRINGS.status.loading;
  if (status.snoozeUntilEpochMs) return APP_STRINGS.status.paused;
  if (status.isReconnecting) return APP_STRINGS.status.reconnecting;
  if (isLive(status)) return APP_STRINGS.status.listening;
  return APP_STRINGS.status.stopped;
}

export function ListenButton({ quiet = false }: { quiet?: boolean }) {
  const status = useTasbeehStore((s) => s.status);
  const { togglePrimaryListening, cancelSnooze } = useTasbeehStore.getState();
  const live = isLive(status);
  const snoozed = Boolean(status.snoozeUntilEpochMs);
  const label = live
    ? APP_STRINGS.actions.closeMic
    : snoozed
      ? APP_STRINGS.actions.snoozeCancel
      : APP_STRINGS.actions.start;
  return (
    <Button
      variant={live || quiet ? 'secondary' : 'primary'}
      icon={live ? MicOff : Mic}
      disabled={!status.modelsReady}
      onClick={() => void (snoozed ? cancelSnooze() : togglePrimaryListening())}
      className={quiet ? 'flex-1' : undefined}
    >
      {label}
    </Button>
  );
}

export function LiveLevel() {
  const level = useTasbeehStore((s) => s.audioLevel);
  const live = useTasbeehStore((s) => isLive(s.status));
  return <LevelMeter level={level} live={live} />;
}

/** Microphone state, meeting quiet badge, and timed snooze controls. */
export function ListenControl() {
  const status = useTasbeehStore((s) => s.status);
  const snoozeListening = useTasbeehStore((s) => s.snoozeListening);
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    if (!status.snoozeUntilEpochMs) return;
    const t = window.setInterval(() => setNowMs(Date.now()), 15_000);
    return () => window.clearInterval(t);
  }, [status.snoozeUntilEpochMs]);

  const snoozeMins = status.snoozeUntilEpochMs
    ? Math.max(1, Math.ceil((status.snoozeUntilEpochMs - nowMs) / 60_000))
    : null;

  return (
    <div className="space-y-2.5 rounded-card bg-sunken p-3.5">
      <p className="flex items-center justify-between gap-2 text-body font-semibold text-ink" role="status">
        <span>{statusText(status)}</span>
        <LiveLevel />
      </p>
      {snoozeMins !== null && (
        <Badge icon={Clock}>{APP_STRINGS.today.snoozedUntil(snoozeMins)}</Badge>
      )}
      {status.meetingQuietReason && (
        <Badge icon={BellOff}>{APP_STRINGS.today.meetingQuiet(status.meetingQuietReason)}</Badge>
      )}
      <div className="flex gap-2">
        <ListenButton quiet />
      </div>
      {isLive(status) && (
        <div className="grid grid-cols-2 gap-1.5">
          <Button size="sm" variant="quiet" onClick={() => void snoozeListening(UI_LIMITS.SNOOZE_MINUTES[0])}>
            {APP_STRINGS.actions.snooze30}
          </Button>
          <Button size="sm" variant="quiet" onClick={() => void snoozeListening(UI_LIMITS.SNOOZE_MINUTES[1])}>
            {APP_STRINGS.actions.snooze60}
          </Button>
        </div>
      )}
    </div>
  );
}
