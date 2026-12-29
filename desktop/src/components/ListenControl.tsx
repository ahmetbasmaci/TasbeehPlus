import { Mic, MicOff, Pause } from 'lucide-react';
import { APP_STRINGS } from '../constants/strings';
import { useTasbeehStore } from '../store/useTasbeehStore';
import type { PipelineStatus } from '../types/models';
import { Button, IconButton, LevelMeter } from './ui';

export const isLive = (status: PipelineStatus) => status.isListening && !status.isPaused;

export function statusText(status: PipelineStatus): string {
  if (!status.modelsReady) return APP_STRINGS.status.loading;
  if (status.isReconnecting) return APP_STRINGS.status.reconnecting;
  if (isLive(status)) return APP_STRINGS.status.listening;
  return status.isListening ? APP_STRINGS.status.paused : APP_STRINGS.status.stopped;
}

export function ListenButton({ quiet = false }: { quiet?: boolean }) {
  const status = useTasbeehStore((s) => s.status);
  const toggle = useTasbeehStore((s) => s.togglePrimaryListening);
  const live = isLive(status);
  const label = live
    ? APP_STRINGS.actions.pause
    : status.isListening
      ? APP_STRINGS.actions.resume
      : APP_STRINGS.actions.start;
  return (
    <Button
      variant={live || quiet ? 'secondary' : 'primary'}
      icon={live ? Pause : Mic}
      disabled={!status.modelsReady}
      onClick={() => void toggle()}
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

/** Microphone state and control, on every page. */
export function ListenControl() {
  const status = useTasbeehStore((s) => s.status);
  const stop = useTasbeehStore((s) => s.stopListening);
  return (
    <div className="space-y-3 rounded-card bg-sunken p-4">
      <p className="flex items-center justify-between gap-3 text-body font-semibold text-ink" role="status">
        {statusText(status)}
        <LiveLevel />
      </p>
      <div className="flex gap-2">
        <ListenButton quiet />
        {status.isListening && (
          <IconButton icon={MicOff} label={APP_STRINGS.actions.closeMic} onClick={() => void stop()} />
        )}
      </div>
    </div>
  );
}
