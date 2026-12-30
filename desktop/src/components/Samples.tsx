import { useEffect, useState } from 'react';
import { UI_LIMITS } from '../constants/config';
import { APP_STRINGS } from '../constants/strings';
import { BeadRing, ProgressBar } from './ui';

/** The misbaha counting by itself, then stopping cleanly at 33. */
export function CountingRing() {
  const [count, setCount] = useState(0);
  useEffect(() => {
    const target = UI_LIMITS.SAMPLE_RING_TARGET;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      setCount(target);
      return;
    }
    const timer = window.setInterval(() => {
      setCount((n) => {
        if (n + 1 >= target) {
          window.clearInterval(timer);
          return target;
        }
        return n + 1;
      });
    }, UI_LIMITS.SAMPLE_RING_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <BeadRing value={count} target={UI_LIMITS.SAMPLE_RING_TARGET} level={0} live={false}>
      <p className="text-count font-bold text-ink tabular-nums">{count}</p>
    </BeadRing>
  );
}

/** Example wirds with their progress, for the welcome screen and the download page. */
export function SampleWirds({ rows }: { rows: readonly { name: string; count: number; target: number }[] }) {
  return (
    <div className="w-full space-y-4">
      {rows.map((w) => (
        <div key={w.name} className="space-y-1.5">
          <p className="flex items-baseline justify-between gap-4 text-body text-ink">
            <span className="font-dhikr text-dhikr font-bold leading-relaxed">{w.name}</span>
            <span className="shrink-0 text-ink-2 tabular-nums">
              <strong className="text-ink">{w.count}</strong> {APP_STRINGS.today.ofTarget(w.target)}
            </span>
          </p>
          <ProgressBar value={w.count} target={w.target} label={w.name} />
        </div>
      ))}
    </div>
  );
}
