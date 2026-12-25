import { useId, type InputHTMLAttributes, type ReactNode, type SelectHTMLAttributes } from 'react';
import { cx } from './cx';

const CONTROL =
  'min-h-11 w-full rounded-control border border-field-line bg-sunken px-4 text-body text-ink placeholder:text-ink-3 transition-colors hover:border-ink-2';

interface FieldProps {
  label: string;
  error?: string | null;
}

export function TextField({
  label,
  error,
  dhikr = false,
  className,
  ...rest
}: FieldProps & { dhikr?: boolean } & InputHTMLAttributes<HTMLInputElement>) {
  const id = useId();
  return (
    <div className={cx('space-y-1.5', className)}>
      <label htmlFor={id} className="block text-body font-semibold text-ink">
        {label}
      </label>
      <input
        id={id}
        aria-invalid={Boolean(error)}
        aria-describedby={error ? `${id}-error` : undefined}
        className={cx(CONTROL, dhikr && 'font-dhikr text-dhikr', rest.type === 'number' && 'tabular-nums')}
        {...rest}
      />
      {error && (
        <p id={`${id}-error`} role="alert" className="text-body text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

export function SelectField({
  label,
  hideLabel = false,
  children,
  className,
  ...rest
}: { label: string; hideLabel?: boolean } & SelectHTMLAttributes<HTMLSelectElement>) {
  const id = useId();
  return (
    <div className={cx('space-y-1.5', className)}>
      <label htmlFor={id} className={hideLabel ? 'sr-only' : 'block text-body font-semibold text-ink'}>
        {label}
      </label>
      <select id={id} className={CONTROL} {...rest}>
        {children}
      </select>
    </div>
  );
}

export function Switch({ label, checked, onChange }: { label: string; checked: boolean; onChange: (next: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={cx(
        'flex h-7 w-12 shrink-0 items-center rounded-pill border px-1 transition-colors duration-150',
        checked ? 'justify-end border-accent-fill bg-accent-fill' : 'justify-start border-field-line bg-sunken',
      )}
    >
      <span className={cx('size-4.5 rounded-pill', checked ? 'bg-on-accent' : 'bg-field-line')} />
    </button>
  );
}

interface SegmentedProps<T extends string | number> {
  label: string;
  value: T | null;
  options: readonly { value: T; label: string }[];
  onChange: (next: T) => void;
}

export function Segmented<T extends string | number>({ label, value, options, onChange }: SegmentedProps<T>) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex flex-wrap gap-1 rounded-control border border-line bg-sunken p-1">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          onClick={() => onChange(option.value)}
          className={cx(
            'min-h-9 rounded-control px-4 text-body font-semibold tabular-nums transition-colors duration-150',
            option.value === value ? 'bg-accent-soft text-accent' : 'text-ink-2 hover:text-ink',
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onChange: (next: number) => void;
}

/** Follows the pointer, saves once it is released. */
export function Slider({ label, value, min, max, step, format, onChange }: SliderProps) {
  return (
    <label className="flex w-64 items-center gap-3">
      <input
        key={value}
        type="range"
        aria-label={label}
        defaultValue={value}
        min={min}
        max={max}
        step={step}
        onInput={(e) => {
          e.currentTarget.nextElementSibling!.textContent = format(Number(e.currentTarget.value));
        }}
        onPointerUp={(e) => onChange(Number(e.currentTarget.value))}
        onKeyUp={(e) => onChange(Number(e.currentTarget.value))}
        className="h-7 min-w-0 flex-1 accent-accent-fill"
      />
      <span className="w-14 text-body tabular-nums text-ink-2">{format(value)}</span>
    </label>
  );
}

export function SettingRow({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-t border-line py-4 first:border-t-0 first:pt-0 last:pb-0">
      <div className="min-w-56 flex-1">
        <p className="text-body font-semibold text-ink">{title}</p>
        {hint && <p className="max-w-prose text-body text-ink-2">{hint}</p>}
      </div>
      {children}
    </div>
  );
}

/** A list line that can be picked. */
export function SelectRow({ selected, onSelect, children }: { selected: boolean; onSelect: () => void; children: ReactNode }) {
  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key !== 'Enter' && e.key !== ' ') return;
        e.preventDefault();
        onSelect();
      }}
      className={cx(
        'cursor-pointer space-y-1.5 rounded-control px-3 py-2.5 transition-colors duration-150',
        selected ? 'bg-raised' : 'hover:bg-sunken',
      )}
    >
      {children}
    </div>
  );
}
