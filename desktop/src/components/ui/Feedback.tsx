import { useEffect, useRef, type ReactNode } from 'react';
import { X } from 'lucide-react';
import { APP_STRINGS } from '../../constants/strings';
import { Button, IconButton } from './Button';

interface ToastProps {
  /** A new id restarts the timer. */
  id: number;
  text: string;
  durationMs: number;
  actionLabel?: string;
  onAction?: () => void;
  onClose: () => void;
}

/** Says what just happened and offers the way back. Pauses auto-dismiss while hovered. */
export function Toast({ id, text, durationMs, actionLabel, onAction, onClose }: ToastProps) {
  const timerRef = useRef(0);
  const pausedRef = useRef(false);

  useEffect(() => {
    pausedRef.current = false;
    timerRef.current = window.setTimeout(() => {
      if (!pausedRef.current) onClose();
    }, durationMs);
    return () => window.clearTimeout(timerRef.current);
  }, [id, durationMs, onClose]);

  const pause = () => {
    pausedRef.current = true;
    window.clearTimeout(timerRef.current);
  };
  const resume = () => {
    pausedRef.current = false;
    window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(onClose, Math.min(durationMs, 3500));
  };

  return (
    <div
      key={id}
      role="status"
      onMouseEnter={pause}
      onMouseLeave={resume}
      className="fixed inset-x-0 bottom-6 z-40 mx-auto flex w-fit max-w-lg animate-rise items-center gap-3 rounded-card border border-line bg-surface py-2 ps-5 pe-2 shadow-float"
    >
      <span className="text-body text-ink">{text}</span>
      {actionLabel && onAction && (
        <Button size="sm" onClick={onAction}>
          {actionLabel}
        </Button>
      )}
      <IconButton icon={X} label={APP_STRINGS.actions.close} onClick={onClose} />
    </div>
  );
}

/** Good news that waits quietly, for as long as needed, for one press. */
export function Notice({ title, hint, action }: { title: string; hint: string; action: ReactNode }) {
  return (
    <div role="status" className="flex animate-rise flex-col gap-3 rounded-card border border-line bg-sunken p-4">
      <div>
        <p className="text-body font-semibold text-ink">{title}</p>
        <p className="text-caption text-ink-2">{hint}</p>
      </div>
      {action}
    </div>
  );
}

export function Dialog({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const pointerDownOnBackdrop = useRef(false);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (!dialog.open) {
      dialog.showModal();
    }
    return () => {
      if (dialog.open) dialog.close();
    };
  }, []);

  return (
    <dialog
      ref={ref}
      aria-label={title}
      onClose={onClose}
      onPointerDown={(e) => {
        pointerDownOnBackdrop.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (pointerDownOnBackdrop.current && e.target === e.currentTarget) {
          e.currentTarget.close();
        }
        pointerDownOnBackdrop.current = false;
      }}
      className="m-auto max-h-screen w-full max-w-lg overflow-y-auto rounded-card border border-line bg-surface p-0 text-ink shadow-float backdrop:bg-scrim open:animate-rise"
    >
      <div className="p-6">
        <header className="mb-4 flex items-center justify-between gap-4">
          <h2 className="text-title font-bold">{title}</h2>
          <IconButton icon={X} label={APP_STRINGS.actions.close} onClick={() => ref.current?.close()} />
        </header>
        {children}
      </div>
    </dialog>
  );
}

/** A line that empties while a self-closing card waits. */
export function CountdownLine({ durationMs, onEnd }: { durationMs: number; onEnd: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (!reduced) {
      ref.current?.animate([{ transform: 'scaleX(1)' }, { transform: 'scaleX(0)' }], {
        duration: durationMs,
        fill: 'forwards',
      });
    }
    const timer = window.setTimeout(onEnd, durationMs);
    return () => window.clearTimeout(timer);
  }, [durationMs, onEnd]);
  return <div ref={ref} className="h-0.5 origin-right rounded-pill bg-field-line" />;
}

/** Beads scattering once, for a finished wird. Skipped when the system asks for less motion. */
export function BeadBurst() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    canvas.width = canvas.clientWidth;
    canvas.height = canvas.clientHeight;
    const style = getComputedStyle(canvas);
    const colors = ['--progress-start', '--progress-middle', '--progress-near', '--done-fill'].map((name) =>
      style.getPropertyValue(name),
    );
    const beads = Array.from({ length: 66 }, (_, i) => {
      const angle = Math.random() * Math.PI * 2;
      const speed = 2 + Math.random() * 6;
      return {
        x: canvas.width / 2,
        y: canvas.height * 0.42,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed - 2,
        r: 2.5 + Math.random() * 3,
        color: colors[i % colors.length],
      };
    });
    const start = performance.now();
    let frame = 0;
    const draw = (now: number) => {
      const life = 1 - (now - start) / 1700;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      if (life <= 0) return;
      ctx.globalAlpha = life;
      for (const b of beads) {
        b.x += b.vx;
        b.y += b.vy;
        b.vy += 0.1;
        ctx.fillStyle = b.color;
        ctx.beginPath();
        ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2);
        ctx.fill();
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);
  return <canvas ref={ref} className="pointer-events-none absolute inset-0 size-full" aria-hidden />;
}
