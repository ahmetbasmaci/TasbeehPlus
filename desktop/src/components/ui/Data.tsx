import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { cx } from './cx';

interface StatTileProps {
  label: string;
  value: number;
  unit?: string;
  /** One line of context under the number. */
  note?: string;
}

export function StatTile({ label, value, unit, note }: StatTileProps) {
  return (
    <div className="rounded-card border border-line bg-surface px-5 py-4">
      <p className="text-body text-ink-2">{label}</p>
      <p className="text-heading font-bold tabular-nums text-ink">
        {value.toLocaleString('en-US')} {unit && <span className="text-body font-medium text-ink-2">{unit}</span>}
      </p>
      {note && <p className="text-caption text-ink-2 tabular-nums">{note}</p>}
    </div>
  );
}

interface BarChartProps {
  label: string;
  data: readonly { key: string; label: string; count: number }[];
}

/** One series over time, oldest on the right. Only the highest bar is labelled; the rest answer on hover. */
export function BarChart({ label, data }: BarChartProps) {
  const max = Math.max(1, ...data.map((d) => d.count));
  const peak = data.findIndex((d) => d.count === max);
  const stride = data.length > 20 ? 4 : data.length > 12 ? 2 : 1;
  return (
    <div role="img" aria-label={label} className="flex h-56 gap-0.5">
      {data.map((d, i) => (
        <div key={d.key} className="group relative flex min-w-0 flex-1 flex-col items-center">
          <div className="flex w-full flex-1 flex-col items-center justify-end border-b border-line pt-8 group-hover:bg-raised">
            <div
              className={cx('relative w-full max-w-6 rounded-t-bar', d.count > 0 && 'min-h-1 bg-accent-fill')}
              style={{ height: `${(d.count / max) * 100}%` }}
            >
              {i === peak && d.count > 0 && (
                <span className="absolute inset-x-0 bottom-full flex justify-center text-caption font-semibold tabular-nums text-ink group-hover:hidden">
                  {d.count}
                </span>
              )}
            </div>
          </div>
          <span className="h-6 pt-1 text-caption whitespace-nowrap tabular-nums text-ink-2">
            {i % stride === 0 ? d.label : ''}
          </span>
          <span className={TIP}>
            {d.label} · <strong>{d.count}</strong>
          </span>
        </div>
      ))}
    </div>
  );
}

const TIP =
  'pointer-events-none absolute top-0 z-10 hidden rounded-control border border-line bg-surface px-2.5 py-1 text-caption whitespace-nowrap tabular-nums text-ink shadow-float group-hover:block';

/** The running total over time, oldest on the right. The last value is labelled; the rest answer on hover. */
export function GrowthChart({ label, data }: BarChartProps) {
  let sum = 0;
  const points = data.map((d) => ({ ...d, total: (sum += d.count) }));
  const x = (i: number) => 100 - ((i + 0.5) / points.length) * 100;
  const y = (total: number) => 100 - (total / Math.max(1, sum)) * 100;
  const line = points.map((p, i) => `${x(i)},${y(p.total)}`).join(' ');
  const stride = data.length > 20 ? 4 : data.length > 12 ? 2 : 1;
  return (
    <div role="img" aria-label={label}>
      <p className="h-8 text-end text-body font-semibold tabular-nums text-ink">{sum.toLocaleString('en-US')}</p>
      <div className="relative h-48">
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-x-0 top-0 h-42 w-full overflow-visible" aria-hidden>
          <polygon points={`${x(0)},100 ${line} ${x(points.length - 1)},100`} className="fill-accent-soft" />
          <polyline points={line} fill="none" strokeWidth={2} vectorEffect="non-scaling-stroke" strokeLinejoin="round" className="stroke-accent-fill" />
        </svg>
        <div className="absolute inset-0 flex">
          {points.map((p, i) => (
            <div key={p.key} className="group relative flex min-w-0 flex-1 flex-col items-center">
              <div className="flex h-42 w-full shrink-0 justify-center border-b border-line">
                <span className="hidden h-full w-px bg-field-line group-hover:block" />
              </div>
              <span className="h-6 pt-1 text-caption whitespace-nowrap tabular-nums text-ink-2">{i % stride === 0 ? p.label : ''}</span>
              <span className={TIP}>
                {p.label} · <strong>{p.total.toLocaleString('en-US')}</strong>
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

/** One square per day in weeks that start on Saturday; the busier the day, the stronger the square. */
export function DayCalendar({ label, weekdays, data }: BarChartProps & { weekdays: readonly string[] }) {
  const max = Math.max(1, ...data.map((d) => d.count));
  const column = (day: number) => (day + 1) % 7;
  const lead = data.length ? column(new Date(`${data[0].key}T12:00`).getDay()) : 0;
  return (
    <div role="group" aria-label={label} className="grid grid-cols-7 gap-1">
      {weekdays.map((_, i) => (
        <span key={i} className="pb-1 text-center text-caption text-ink-2">
          {weekdays[(i + 6) % 7]}
        </span>
      ))}
      {Array.from({ length: lead }, (_, i) => (
        <span key={`lead-${i}`} />
      ))}
      {data.map((d) => (
        <div
          key={d.key}
          className="flex flex-col items-center rounded-control border border-line py-1.5 text-ink tabular-nums"
          style={{ backgroundColor: `color-mix(in oklab, var(--accent-fill) ${(d.count / max) * 30}%, var(--surface))` }}
        >
          <span className="text-caption">{d.label}</span>
          <strong className="text-body">{d.count > 0 ? d.count.toLocaleString('en-US') : '–'}</strong>
        </div>
      ))}
    </div>
  );
}

/** The shape of one row over the period, for a table cell. */
export function TrendBars({ label, values }: { label: string; values: readonly number[] }) {
  const max = Math.max(1, ...values);
  return (
    <span role="img" aria-label={label} className="flex h-8 w-32 items-end gap-px border-b border-line">
      {values.map((v, i) => (
        <span
          key={i}
          className={cx('min-w-0 max-w-3 flex-1 rounded-t-bar', v > 0 && 'min-h-0.5 bg-accent-fill')}
          style={{ height: `${(v / max) * 100}%` }}
        />
      ))}
    </span>
  );
}

interface ReorderListProps {
  rows: readonly { key: number; content: ReactNode }[];
  /** Rows shown at once; the rest scroll. */
  visibleRows?: number;
  /** Back to the first rows when the pointer leaves, for a list that is only glanced at. */
  returnsToTop?: boolean;
}

/** Rows that glide to their new place when the order changes, instead of jumping. */
export function ReorderList({ rows, visibleRows, returnsToTop = false }: ReorderListProps) {
  const list = useRef<HTMLUListElement>(null);
  const tops = useRef(new Map<string, number>());
  const order = rows.map((r) => r.key).join();
  const scrolls = visibleRows !== undefined && rows.length > visibleRows;

  useLayoutEffect(() => {
    const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const next = new Map<string, number>();
    for (const row of list.current?.children ?? []) {
      if (!(row instanceof HTMLElement) || !row.dataset.key) continue;
      const before = tops.current.get(row.dataset.key);
      next.set(row.dataset.key, row.offsetTop);
      if (still || before === undefined || before === row.offsetTop) continue;
      row.animate([{ transform: `translateY(${before - row.offsetTop}px)` }, { transform: 'none' }], {
        duration: 320,
        easing: 'cubic-bezier(0.2, 0, 0, 1)',
      });
    }
    tops.current = next;
  }, [order]);

  useLayoutEffect(() => {
    const el = list.current;
    if (!el) return;
    const first = el.children[0];
    const last = scrolls ? el.children[visibleRows - 1] : undefined;
    el.style.maxHeight =
      first instanceof HTMLElement && last instanceof HTMLElement
        ? `${last.offsetTop + last.offsetHeight - first.offsetTop}px`
        : '';
  }, [order, scrolls, visibleRows]);

  return (
    <ul
      ref={list}
      onPointerLeave={() => returnsToTop && scrolls && list.current?.scrollTo({ top: 0, behavior: 'smooth' })}
      className={cx('space-y-2', scrolls && 'overflow-y-auto overscroll-contain pe-2')}
    >
      {rows.map((r) => (
        <li key={r.key} data-key={r.key}>
          {r.content}
        </li>
      ))}
    </ul>
  );
}

export function DataTable({ columns, rows }: { columns: readonly string[]; rows: readonly { key: string | number; cells: readonly ReactNode[] }[] }) {
  return (
    <table className="w-full text-start text-body">
      <thead>
        <tr>
          {columns.map((c) => (
            <th key={c} scope="col" className="pb-2 pe-4 text-start font-semibold text-ink-2">
              {c}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.key} className="border-t border-line">
            {row.cells.map((cell, i) => (
              <td key={i} className="py-2.5 pe-4 tabular-nums text-ink">
                {cell}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
