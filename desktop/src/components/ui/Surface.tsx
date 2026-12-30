import type { ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import { ChevronDown } from 'lucide-react';
import { cx } from './cx';

interface CardProps {
  title?: string;
  hint?: string;
  action?: ReactNode;
  className?: string;
  children?: ReactNode;
}

export function Card({ title, hint, action, className, children }: CardProps) {
  return (
    <section className={cx('rounded-card border border-line bg-surface p-6', className)}>
      {title && (
        <header className={cx('flex items-start justify-between gap-4', Boolean(children) && 'mb-4')}>
          <div>
            <h2 className="text-title font-bold text-ink">{title}</h2>
            {hint && <p className="max-w-prose text-body text-ink-2">{hint}</p>}
          </div>
          {action}
        </header>
      )}
      {children}
    </section>
  );
}

export function PageHeader({ title, hint, action }: { title: string; hint?: string; action?: ReactNode }) {
  return (
    <header className="flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 className="text-heading font-bold text-ink">{title}</h1>
        {hint && <p className="max-w-prose text-body text-ink-2">{hint}</p>}
      </div>
      {action}
    </header>
  );
}

/** Names a group of cards on a long page. */
export function SectionTitle({ children }: { children: ReactNode }) {
  return <h2 className="text-heading font-bold text-ink">{children}</h2>;
}

/** Optional detail that stays folded until asked for. */
export function Disclosure({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <details className="group rounded-card border border-line bg-surface">
      <summary className="flex list-none items-center justify-between gap-4 rounded-card px-6 py-4">
        <span>
          <span className="block text-title font-bold text-ink">{title}</span>
          {hint && <span className="block text-body text-ink-2">{hint}</span>}
        </span>
        <ChevronDown className="size-5 text-ink-2 transition-transform group-open:rotate-180" aria-hidden />
      </summary>
      <div className="px-6 pb-6">{children}</div>
    </details>
  );
}

export function EmptyState({ icon: Icon, text, action }: { icon: LucideIcon; text: string; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-4 px-6 py-10 text-center">
      <Icon className="size-7 text-ink-3" strokeWidth={1.6} aria-hidden />
      <p className="max-w-prose text-body text-ink-2">{text}</p>
      {action}
    </div>
  );
}

type Tone = 'neutral' | 'accent' | 'done' | 'danger';

const TONES: Record<Tone, string> = {
  neutral: 'bg-raised text-ink-2',
  accent: 'bg-accent-soft text-accent',
  done: 'bg-done-soft text-done',
  danger: 'bg-danger-soft text-danger',
};

export function Badge({ tone = 'neutral', icon: Icon, children }: { tone?: Tone; icon?: LucideIcon; children: ReactNode }) {
  return (
    <span
      className={cx(
        'inline-flex shrink-0 items-center gap-1.5 rounded-pill px-3 py-0.5 text-caption font-semibold whitespace-nowrap tabular-nums',
        TONES[tone],
      )}
    >
      {Icon && <Icon className="size-3.5" strokeWidth={2} aria-hidden />}
      {children}
    </span>
  );
}

/** Subtle loading placeholder while views or reports fetch data. */
export function Skeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div role="status" className="space-y-3" aria-busy="true">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="h-14 animate-pulse rounded-card border border-line bg-surface" />
      ))}
    </div>
  );
}

/** Problem that stays until it is solved or dismissed. */
export function Alert({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div role="alert" className="flex items-center justify-between gap-4 rounded-control bg-danger-soft px-4 py-2 text-body text-danger">
      <span>{children}</span>
      {action}
    </div>
  );
}
