import React, {
  type ButtonHTMLAttributes,
  type ElementType,
  type HTMLAttributes,
  type ReactNode,
} from 'react';
import { AlertCircle, CheckCircle2, Info, Loader2, XCircle } from 'lucide-react';
import { cn } from '../../lib/utils';
import { Tooltip, TooltipContent, TooltipTrigger } from './tooltip';

type IconComponent = ElementType;
type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'success';
type BadgeVariant = 'primary' | 'success' | 'warning' | 'danger' | 'muted' | 'purple' | 'orange';

const buttonVariants = {
  primary:
    'bg-primary text-primary-foreground shadow-soft hover:bg-primary-hover active:bg-primary-active disabled:opacity-45',
  secondary:
    'border border-gray-200 bg-white text-gray-700 hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-gray-700 dark:bg-[#161616] dark:text-gray-200 dark:hover:border-gray-600 dark:hover:bg-gray-800 dark:hover:text-white',
  ghost:
    'text-gray-600 hover:bg-gray-100 hover:text-gray-900 dark:text-gray-400 dark:hover:bg-gray-800 dark:hover:text-gray-100',
  danger: 'bg-red-600 text-white hover:bg-red-700 disabled:opacity-45',
  success: 'bg-green-600 text-white hover:bg-green-700 disabled:opacity-45',
};

const badgeVariants = {
  primary:
    'border border-gray-300/80 bg-gray-100 text-gray-900 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-100',
  success:
    'border border-green-200/70 bg-green-50/80 text-green-800 dark:border-green-900/60 dark:bg-green-950/40 dark:text-green-300',
  warning:
    'border border-amber-200/70 bg-amber-50/80 text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300',
  danger:
    'border border-red-200/70 bg-red-50/80 text-red-700 dark:border-red-900/60 dark:bg-red-950/40 dark:text-red-300',
  muted:
    'border border-gray-200/80 bg-gray-50 text-gray-600 dark:border-gray-700 dark:bg-gray-800/80 dark:text-gray-300',
  purple:
    'border border-gray-200/80 bg-gray-100 text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300',
  orange:
    'border border-gray-200/80 bg-gray-100 text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300',
};

const alertVariants = {
  info: {
    icon: Info,
    className:
      'border-gray-200 bg-gray-50 text-gray-700 dark:border-gray-800 dark:bg-gray-800/70 dark:text-gray-200',
  },
  success: {
    icon: CheckCircle2,
    className:
      'border-green-200/80 bg-green-50/70 text-green-800 dark:border-green-900/60 dark:bg-green-950/40 dark:text-green-300',
  },
  warning: {
    icon: AlertCircle,
    className:
      'border-amber-200/80 bg-amber-50/70 text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300',
  },
  danger: {
    icon: XCircle,
    className:
      'border-red-200/80 bg-red-50/70 text-red-700 dark:border-red-900/60 dark:bg-red-950/40 dark:text-red-300',
  },
};

export function PageHeader({
  title,
  subtitle,
  actions,
  className,
}: {
  title?: ReactNode;
  subtitle?: ReactNode;
  actions?: ReactNode;
  className?: string;
}) {
  return (
    <header
      className={cn(
        'flex flex-col gap-4 border-b border-gray-200/80 pb-4 dark:border-gray-800/80 sm:flex-row sm:items-start sm:justify-between',
        className,
      )}
    >
      <div className="min-w-0">
        <h1 className="ui-title">{title}</h1>
        {subtitle && <p className="ui-subtitle mt-1.5">{subtitle}</p>}
      </div>
      {actions && <div className="flex shrink-0 flex-wrap items-center gap-2.5">{actions}</div>}
    </header>
  );
}

export function PageHeaderNoTitle({
  subtitle,
  actions,
  className,
}: {
  subtitle?: ReactNode;
  actions?: ReactNode;
  className?: string;
}) {
  return (
    <header
      className={cn(
        'flex flex-col gap-4 border-b border-gray-200/80 pb-4 dark:border-gray-800/80 sm:flex-row sm:items-center sm:justify-between',
        className,
      )}
    >
      <div className="min-w-0">{subtitle && <p className="ui-subtitle">{subtitle}</p>}</div>
      {actions && <div className="flex shrink-0 flex-wrap items-center gap-2.5">{actions}</div>}
    </header>
  );
}

export function SurfaceCard({
  children,
  className,
  hover = false,
  padding = 'p-6',
  as: Component = 'section',
  ...props
}: HTMLAttributes<HTMLElement> & {
  children?: ReactNode;
  className?: string;
  hover?: boolean;
  padding?: string;
  as?: ElementType;
}) {
  return (
    <Component className={cn('ui-card', hover && 'ui-card-hover', padding, className)} {...props}>
      {children}
    </Component>
  );
}

export function ToolbarCard({ children, className }: { children?: ReactNode; className?: string }) {
  return (
    <SurfaceCard className={cn('flex flex-col gap-4', className)} padding="p-4">
      {children}
    </SurfaceCard>
  );
}

export function ActionButton({
  children,
  variant = 'primary',
  size = 'md',
  icon: Icon,
  loading = false,
  className,
  type = 'button',
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  children?: ReactNode;
  variant?: ButtonVariant;
  size?: 'sm' | 'md' | 'lg';
  icon?: IconComponent;
  loading?: boolean;
  className?: string;
}) {
  const sizes = {
    sm: 'h-8 px-3 text-xs',
    md: 'h-9 px-3.5 text-xs',
    lg: 'h-10 px-4 text-sm',
  };

  return (
    <button
      type={type}
      className={cn(
        'inline-flex items-center justify-center gap-2 rounded-control font-medium transition-colors duration-150 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-60',
        buttonVariants[variant] || buttonVariants.primary,
        sizes[size] || sizes.md,
        className,
      )}
      {...props}
    >
      {loading ? (
        <Loader2 size={15} className="animate-spin" />
      ) : Icon ? (
        <Icon size={15} strokeWidth={1.75} />
      ) : null}
      {children}
    </button>
  );
}

export function IconButton({
  label,
  icon: Icon,
  variant = 'ghost',
  className,
  type = 'button',
  tooltip = true,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  label: string;
  icon?: IconComponent;
  variant?: ButtonVariant;
  className?: string;
  tooltip?: boolean;
}) {
  const button = (
    <button
      type={type}
      aria-label={label}
      title={!tooltip ? label : props.title}
      className={cn(
        'inline-flex size-9 items-center justify-center rounded-control transition-colors duration-150 active:scale-95 disabled:cursor-not-allowed disabled:opacity-50',
        buttonVariants[variant] || buttonVariants.ghost,
        className,
      )}
      {...props}
    >
      {Icon && <Icon size={16} strokeWidth={1.7} />}
    </button>
  );

  if (!tooltip || !label) {
    return button;
  }

  return (
    <Tooltip>
      <TooltipTrigger asChild>{button}</TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );
}

export function StatusBadge({
  children,
  variant = 'primary',
  className,
}: {
  children?: ReactNode;
  variant?: BadgeVariant;
  className?: string;
}) {
  return (
    <span
      className={cn(
        'inline-flex items-center rounded-chip px-2 py-0.5 text-xs font-medium',
        badgeVariants[variant] || badgeVariants.primary,
        className,
      )}
    >
      {children}
    </span>
  );
}

export function AlertBanner({
  type = 'info',
  title,
  children,
  className,
}: {
  type?: 'info' | 'success' | 'warning' | 'danger';
  title?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  const config = alertVariants[type] || alertVariants.info;
  const Icon = config.icon;

  return (
    <div
      className={cn(
        'flex items-start gap-3 rounded-card border px-4 py-3 text-xs',
        config.className,
        className,
      )}
    >
      <Icon size={15} strokeWidth={1.8} className="mt-0.5 shrink-0" />
      <div className="min-w-0 flex-1">
        {title && <p className="font-semibold">{title}</p>}
        {children && <div className={cn(title && 'mt-1')}>{children}</div>}
      </div>
    </div>
  );
}

export function EmptyState({
  icon: Icon = Info,
  title,
  description,
  action,
  className,
  bareIcon,
}: {
  icon?: IconComponent;
  title?: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
  bareIcon?: boolean;
}) {
  return (
    <div
      className={cn(
        'flex min-h-[240px] flex-col items-center justify-center rounded-card px-6 py-12 text-center',
        className,
      )}
    >
      {bareIcon ? (
        <div className="mb-4 inline-flex size-16 items-center justify-center rounded-2xl border border-gray-200/90 bg-white text-gray-700 dark:border-gray-800 dark:bg-[#161616] dark:text-gray-300">
          <Icon size={34} />
        </div>
      ) : (
        <div className="mb-4 inline-flex size-14 items-center justify-center rounded-2xl border border-gray-200 bg-white text-gray-600 dark:border-gray-800 dark:bg-[#161616] dark:text-gray-300">
          <Icon size={26} strokeWidth={1.6} />
        </div>
      )}
      <h3 className="text-sm font-semibold text-gray-900 dark:text-gray-100">{title}</h3>
      {description && (
        <p className="mt-1.5 max-w-md text-xs leading-5 text-gray-500 dark:text-gray-400">
          {description}
        </p>
      )}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function SegmentedTabs<T extends string = string>({
  tabs,
  value,
  onChange,
  className,
}: {
  tabs: Array<{
    id: T;
    label: ReactNode;
    icon?: IconComponent;
    disabled?: boolean;
    title?: string;
  }>;
  value: T;
  onChange: (id: T) => void;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'inline-flex rounded-control border border-gray-200 bg-gray-50 p-1 dark:border-gray-800 dark:bg-[#121212]',
        className,
      )}
    >
      {tabs.map((tab) => {
        const Icon = tab.icon;
        const active = value === tab.id;
        return (
          <button
            key={tab.id}
            type="button"
            onClick={() => !tab.disabled && onChange(tab.id)}
            disabled={tab.disabled}
            title={tab.title}
            className={cn(
              'inline-flex h-8 items-center justify-center gap-1.5 rounded-[7px] px-3.5 text-xs font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50',
              active
                ? 'bg-white text-gray-900 shadow-sm dark:bg-gray-800 dark:text-gray-100'
                : 'text-gray-500 hover:text-gray-900 dark:text-gray-400 dark:hover:text-gray-100',
            )}
          >
            {Icon && <Icon size={15} strokeWidth={1.7} />}
            {tab.label}
          </button>
        );
      })}
    </div>
  );
}
