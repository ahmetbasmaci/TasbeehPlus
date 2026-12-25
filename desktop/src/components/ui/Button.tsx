import type { ButtonHTMLAttributes, ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import { cx } from './cx';

type Variant = 'primary' | 'secondary' | 'quiet' | 'danger';

const VARIANTS: Record<Variant, string> = {
  primary: 'bg-accent-fill text-on-accent hover:bg-accent-fill-hover',
  secondary: 'bg-raised text-ink hover:bg-line',
  quiet: 'text-ink-2 hover:bg-raised hover:text-ink',
  danger: 'text-danger hover:bg-danger-soft',
};

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: 'md' | 'sm';
  icon?: LucideIcon;
  children: ReactNode;
}

export function Button({
  variant = 'secondary',
  size = 'md',
  icon: Icon,
  className,
  children,
  ...rest
}: ButtonProps) {
  return (
    <button
      type="button"
      className={cx(
        'inline-flex items-center justify-center gap-2 rounded-control text-body font-semibold whitespace-nowrap transition duration-150 active:scale-98 disabled:pointer-events-none disabled:opacity-45',
        size === 'md' ? 'min-h-11 px-5' : 'min-h-9 px-3.5',
        VARIANTS[variant],
        className,
      )}
      {...rest}
    >
      {Icon && <Icon className="size-4 shrink-0" strokeWidth={2} aria-hidden />}
      <span>{children}</span>
    </button>
  );
}

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon: LucideIcon;
  /** Read by screen readers and shown on hover. */
  label: string;
  tone?: 'default' | 'danger';
  size?: 'md' | 'sm';
}

export function IconButton({
  icon: Icon,
  label,
  tone = 'default',
  size = 'md',
  className,
  ...rest
}: IconButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      className={cx(
        'inline-flex shrink-0 items-center justify-center rounded-control text-ink-2 transition duration-150 disabled:pointer-events-none disabled:opacity-45',
        size === 'md' ? 'size-10' : 'size-6',
        tone === 'danger' ? 'hover:bg-danger-soft hover:text-danger' : 'hover:bg-raised hover:text-ink',
        className,
      )}
      {...rest}
    >
      <Icon className={size === 'md' ? 'size-4.5' : 'size-3.5'} strokeWidth={1.9} aria-hidden />
    </button>
  );
}
