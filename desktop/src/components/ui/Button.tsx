import type { AnchorHTMLAttributes, ButtonHTMLAttributes, ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import { cx } from './cx';

type Variant = 'primary' | 'secondary' | 'quiet' | 'danger';

const VARIANTS: Record<Variant, string> = {
  primary: 'bg-accent-fill text-on-accent hover:bg-accent-fill-hover',
  secondary: 'bg-raised text-ink hover:bg-line',
  quiet: 'text-ink-2 hover:bg-raised hover:text-ink',
  danger: 'text-danger hover:bg-danger-soft',
};

type Size = 'lg' | 'md' | 'sm';

const SIZES: Record<Size, string> = {
  lg: 'min-h-14 px-7 text-title',
  md: 'min-h-11 px-5 text-body',
  sm: 'min-h-9 px-3.5 text-body',
};

interface ButtonLook {
  variant?: Variant;
  /** `lg` is for the download page only. */
  size?: Size;
  icon?: LucideIcon;
  wrap?: boolean;
  children: ReactNode;
}

const buttonClass = (variant: Variant, size: Size, wrap: boolean, className?: string) =>
  cx(
    'inline-flex max-w-full items-center justify-center gap-2 rounded-control font-semibold transition duration-150 active:scale-98 disabled:pointer-events-none disabled:opacity-45',
    wrap ? 'py-2 text-start whitespace-normal' : 'whitespace-nowrap',
    SIZES[size],
    VARIANTS[variant],
    className,
  );

type ButtonProps = ButtonLook & ButtonHTMLAttributes<HTMLButtonElement>;

export function Button({
  variant = 'secondary',
  size = 'md',
  icon: Icon,
  wrap = false,
  className,
  children,
  ...rest
}: ButtonProps) {
  return (
    <button
      type="button"
      className={buttonClass(variant, size, wrap, className)}
      {...rest}
    >
      {Icon && <Icon className="size-4 shrink-0" strokeWidth={2} aria-hidden />}
      <span className={wrap ? 'min-w-0 leading-snug' : undefined}>{children}</span>
    </button>
  );
}

/** Looks like a button, opens an address: only for the download page. */
export function ButtonLink({
  variant = 'secondary',
  size = 'md',
  icon: Icon,
  wrap = false,
  className,
  children,
  ...rest
}: ButtonLook & AnchorHTMLAttributes<HTMLAnchorElement>) {
  return (
    <a className={buttonClass(variant, size, wrap, className)} {...rest}>
      {Icon && <Icon className="size-4 shrink-0" strokeWidth={2} aria-hidden />}
      <span>{children}</span>
    </a>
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
        size === 'md' ? 'size-10' : 'size-7',
        tone === 'danger' ? 'hover:bg-danger-soft hover:text-danger' : 'hover:bg-raised hover:text-ink',
        className,
      )}
      {...rest}
    >
      <Icon className={size === 'md' ? 'size-4.5' : 'size-3.5'} strokeWidth={1.9} aria-hidden />
    </button>
  );
}
