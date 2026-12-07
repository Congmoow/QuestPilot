import React, { type ReactNode } from 'react';
import { ArrowUpRight, Clock } from 'lucide-react';
import { getPublicAssetPath } from '../../lib/assets';
import { cn } from '../../lib/utils';
import { SurfaceCard, StatusBadge } from './base';

const DASHBOARD_ICONS = [
  '/dashboard-icons/iocn-1.webp',
  '/dashboard-icons/icon-2.webp',
  '/dashboard-icons/icon-3.webp',
  '/dashboard-icons/icon-4.webp',
];

export function StatCard({
  title,
  value,
  trend,
  iconIndex = 0,
  tone: _tone = 'blue',
  onClick,
}: {
  title: ReactNode;
  value: ReactNode;
  trend?: { label: ReactNode; value?: ReactNode };
  iconIndex?: number;
  tone?: string;
  onClick?: () => void;
}) {
  const iconSrc = getPublicAssetPath(DASHBOARD_ICONS[iconIndex % DASHBOARD_ICONS.length]);
  const interactive = Boolean(onClick);

  const card = (
    <SurfaceCard hover={interactive} className="w-full text-left" padding="p-5">
      <div className="flex min-h-[80px] items-center justify-between gap-4">
        <div className="min-w-0 flex-1">
          <p className="truncate text-xs font-semibold text-gray-500 dark:text-gray-400">{title}</p>
          <p className="mt-2 truncate text-2xl font-extrabold text-gray-900 dark:text-white">
            {value}
          </p>
          {trend && (
            <p className="mt-2.5 flex items-center gap-1 whitespace-nowrap text-xs font-semibold text-success dark:text-green-400">
              <span className="truncate text-gray-400 dark:text-gray-400">{trend.label}</span>
              {trend.value && <span>{trend.value}</span>}
              {trend.value && <ArrowUpRight size={13} className="shrink-0" />}
            </p>
          )}
        </div>
        <div className="size-20 shrink-0 overflow-hidden rounded-2xl bg-gray-50/80 dark:bg-gray-900/40 sm:size-[88px]">
          <img
            src={iconSrc}
            alt=""
            className="h-full w-full object-cover dark:opacity-90 dark:brightness-95"
          />
        </div>
      </div>
    </SurfaceCard>
  );

  if (interactive) {
    return (
      <button
        type="button"
        onClick={onClick}
        className="block w-full cursor-pointer rounded-card text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40"
      >
        {card}
      </button>
    );
  }

  return card;
}

export function ChartCard({
  title,
  icon: Icon,
  action,
  children,
  className,
}: {
  title: ReactNode;
  icon?: React.ElementType;
  action?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <SurfaceCard className={className} padding="p-5">
      <div className="mb-4 flex items-center justify-between gap-4">
        <div className="flex min-w-0 items-center gap-2">
          {Icon && <Icon size={18} className="text-primary" />}
          <h2 className="text-sm font-bold text-gray-900 dark:text-white">{title}</h2>
        </div>
        {action}
      </div>
      {children}
    </SurfaceCard>
  );
}

export function TimelineLog({
  logs,
  formatTime,
  emptyText = '暂无操作记录',
  className,
}: {
  logs?: Array<{ id?: number; action: string; detail?: string; createdAt: string }>;
  formatTime?: (value: string) => string;
  emptyText?: ReactNode;
  className?: string;
}) {
  const getVariant = (action = '') => {
    if (action.includes('删除')) return 'danger';
    if (action.includes('添加') || action.includes('新增')) return 'success';
    if (action.includes('更新') || action.includes('更改')) return 'primary';
    return 'muted';
  };

  if (!logs || logs.length === 0) {
    return (
      <div
        className={cn(
          'flex min-h-[220px] flex-col items-center justify-center text-center text-gray-400',
          className,
        )}
      >
        <Clock size={34} className="mb-3 opacity-60" />
        <p>{emptyText}</p>
      </div>
    );
  }

  return (
    <div className={cn('space-y-0', className)}>
      {logs.map((log, index) => (
        <div key={log.id || index} className="flex gap-3">
          <div className="flex flex-col items-center pt-2">
            <span
              className={cn(
                'size-2.5 rounded-full',
                getVariant(log.action) === 'success'
                  ? 'bg-success'
                  : getVariant(log.action) === 'danger'
                    ? 'bg-danger'
                    : 'bg-primary',
              )}
            />
            {index < logs.length - 1 && (
              <span className="mt-2 h-full min-h-11 w-px bg-gray-200 dark:bg-gray-700" />
            )}
          </div>
          <div className="min-w-0 flex-1 pb-4">
            <div className="flex items-start justify-between gap-3">
              <StatusBadge variant={getVariant(log.action)}>{log.action}</StatusBadge>
              <span className="shrink-0 text-xs text-gray-400">
                {formatTime ? formatTime(log.createdAt) : log.createdAt}
              </span>
            </div>
            <p className="mt-2 line-clamp-2 text-sm leading-6 text-gray-600 dark:text-gray-300">
              {log.detail || '无详细信息'}
            </p>
          </div>
        </div>
      ))}
    </div>
  );
}
