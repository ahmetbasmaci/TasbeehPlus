import { useEffect, useState } from 'react';
import { BeadRing, ProgressBar } from './ui';

const RING_TARGET = 33;

/** The misbaha counting by itself, slowly. */
export function CountingRing() {
  const [count, setCount] = useState(0);
  useEffect(() => {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return setCount(RING_TARGET);
    const timer = window.setInterval(() => setCount((n) => Math.min(RING_TARGET, n + 1)), 160);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <BeadRing value={count} target={RING_TARGET} level={0} live={false}>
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
          <p className="flex justify-between gap-4 text-body text-ink">
            <span className="font-semibold">{w.name}</span>
            <span className="text-ink-2 tabular-nums">
              <strong className="text-ink">{w.count}</strong> / {w.target}
            </span>
          </p>
          <ProgressBar value={w.count} target={w.target} label={w.name} />
        </div>
      ))}
    </div>
  );
}
