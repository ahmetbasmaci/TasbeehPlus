import type { ReactNode } from 'react';
import { cx } from './cx';

export const percentOf = (value: number, target: number) =>
  Math.min(100, Math.round((value / Math.max(1, target)) * 100));

/** Warm spiritual progression: sand/amber at start -> gold -> olive-gold -> emerald when done. */
function goalColor(value: number, target: number): string {
  if (value >= target) return 'var(--done-fill)';
  const percent = (value / Math.max(1, target)) * 100;
  return percent < 50
    ? `color-mix(in oklab, var(--progress-middle) ${percent * 2}%, var(--progress-start))`
    : `color-mix(in oklab, var(--progress-near) ${percent * 2 - 100}%, var(--progress-middle))`;
}

interface ProgressBarProps {
  value: number;
  target: number;
  label: string;
  thin?: boolean;
  /** A measure that is not a goal (a share, a recording) stays neutral. */
  plain?: boolean;
}

export function ProgressBar({ value, target, label, thin = false, plain = false }: ProgressBarProps) {
  const percent = percentOf(value, target);
  const valueText = `${value} / ${target} (${percent}%)`;
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      aria-valuetext={valueText}
      className={cx('w-full overflow-hidden rounded-pill bg-bead', thin ? 'h-1' : 'h-1.5')}
    >
      <div
        className="h-full origin-right rounded-pill transition duration-300 ease-settle"
        style={{
          transform: `scaleX(${percent / 100})`,
          backgroundColor: plain ? 'var(--accent-fill)' : goalColor(value, target),
        }}
      />
    </div>
  );
}

/** Where you are in a short sequence of screens. */
export function StepDots({ label, step, total }: { label: string; step: number; total: number }) {
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={1}
      aria-valuemax={total}
      aria-valuenow={step + 1}
      className="flex items-center gap-2"
    >
      {Array.from({ length: total }, (_, i) => (
        <span
          key={i}
          className={cx('h-2 rounded-pill transition-all duration-300 ease-settle', i === step ? 'w-6 bg-accent-fill' : 'w-2 bg-field-line')}
        />
      ))}
    </div>
  );
}

const BEADS = 33;
const VIEW = 360;
const RADIUS = 164;

interface BeadRingProps {
  value: number;
  target: number;
  /** Microphone level, 0–1. */
  level: number;
  live: boolean;
  children: ReactNode;
}

/** The app's signature: a 33-bead misbaha that fills toward today's target, whatever the target is. */
export function BeadRing({ value, target, level, live, children }: BeadRingProps) {
  const complete = value >= target;
  const progress = Math.min(1, value / Math.max(1, target)) * BEADS;
  const filled = Math.floor(progress);
  return (
    <div className="relative aspect-square w-full max-w-88">
      <svg viewBox={`0 0 ${VIEW} ${VIEW}`} className="size-full" style={{ color: goalColor(value, target) }} aria-hidden>
        <circle cx={VIEW / 2} cy={VIEW / 2} r={RADIUS} className="fill-none stroke-line" strokeWidth={1.5} />
        <circle
          cx={VIEW / 2}
          cy={VIEW / 2}
          r={132}
          className="origin-center fill-accent-soft transition-transform duration-100"
          style={{ transform: `scale(${live ? 0.86 + Math.min(1, level) * 0.14 : 0.86})` }}
          opacity={live ? 0.55 : 0}
        />
        {Array.from({ length: BEADS }, (_, i) => {
          const angle = -Math.PI / 2 - (i / BEADS) * Math.PI * 2;
          const isNext = !complete && i === filled;
          return (
            <circle
              key={i}
              cx={VIEW / 2 + Math.cos(angle) * RADIUS}
              cy={VIEW / 2 + Math.sin(angle) * RADIUS}
              r={i < filled || complete ? 10 : isNext ? 6.5 + (progress - filled) * 3.5 : 6.5}
              className={cx(
                'transition-all duration-300 ease-settle',
                complete || i < filled ? 'fill-current' : 'fill-bead',
                isNext && live && 'stroke-current',
              )}
              strokeWidth={2}
            />
          );
        })}
      </svg>
      <div className="absolute inset-12 flex flex-col items-center justify-center text-center">{children}</div>
    </div>
  );
}

const BARS = [0.55, 0.85, 1, 0.8, 0.5];

export function LevelMeter({ level, live }: { level: number; live: boolean }) {
  return (
    <span className="flex h-4 items-center gap-0.5" aria-hidden>
      {BARS.map((weight, i) => (
        <span
          key={i}
          className={cx('h-full w-0.75 rounded-pill transition-transform duration-75', live ? 'bg-accent' : 'bg-field-line')}
          style={{ transform: `scaleY(${live ? Math.min(1, 0.2 + level * 1.3 * weight) : 0.2})` }}
        />
      ))}
    </span>
  );
}
