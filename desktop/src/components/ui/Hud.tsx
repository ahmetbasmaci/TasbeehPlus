import type { CSSProperties, ReactNode } from 'react';
import type { HudAccent } from '../../types/models';
import { cx } from './cx';

interface HudFrameProps {
  tint: HudAccent;
  opacity: number;
  zoom: number;
  flash: boolean;
  children: ReactNode;
}

/** Window-sized, see-through frame of the floating counter. Always uses the dark values. */
export function HudFrame({ tint, opacity, zoom, flash, children }: HudFrameProps) {
  return (
    <div
      data-theme="dark"
      data-hud-tint={tint}
      style={{ zoom, '--hud-opacity': opacity } as CSSProperties}
      className="size-full overflow-hidden p-1.5 text-ink select-none"
    >
      <div
        className={cx(
          'hud-glass w-full rounded-card border px-3 py-2 transition-colors duration-200',
          flash ? 'border-accent' : 'border-line',
        )}
      >
        {children}
      </div>
    </div>
  );
}
