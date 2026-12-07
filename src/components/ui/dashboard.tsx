import React, { type ReactNode } from 'react';
import { ArrowUpRight, Clock } from 'lucide-react';
import { DashboardStatIcon } from '../MinimalIcons';
import { cn } from '../../lib/utils';
import { SurfaceCard, StatusBadge } from './base';

export function StatCard({
  title,
  value,
  trend,
  iconIndex = 0,
  tone: _tone = 'neutral',
  onClick,
}: {
  title: ReactNode;
  value: ReactNode;
  trend?: { label: ReactNode; value?: ReactNode };
  iconIndex?: number;
  tone?: string;
  onClick?: () => void;
}) {
  const interactive = Boolean(onClick);

  const card = (
    <SurfaceCard hover={interactive} className="w-full text-left" padding="p-5">
      <div className="flex min-h-[76px] items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          <p className="truncate text-xs font-medium text-gray-500 dark:text-gray-400">{title}</p>
          <p className="mt-2 truncate text-2xl font-semibold tracking-tight text-gray-900 dark:text-gray-100">
            {value}
          </p>
          {trend && (
            <p className="mt-2 flex items-center gap-1 whitespace-nowrap text-xs font-medium text-gray-500 dark:text-gray-400">
              <span className="truncate">{trend.label}</span>
              {trend.value && (
                <span className="font-semibold text-gray-900 dark:text-gray-100">
                  {trend.value}
                </span>
              )}
              {trend.value && <ArrowUpRight size={13} className="shrink-0" />}
            </p>
          )}
        </div>
        <div className="ui-icon-tile size-11 shrink-0">
          <DashboardStatIcon index={iconIndex} size={20} />
        </div>
      </div>
    </SurfaceCard>
  );

  if (interactive) {
    return (
      <button
        type="button"
        onClick={onClick}
        className="block w-full cursor-pointer rounded-card text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-gray-400/50"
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
          {Icon && (
            <Icon size={16} strokeWidth={1.7} className="text-gray-600 dark:text-gray-300" />
          )}
          <h2 className="text-sm font-semibold text-gray-900 dark:text-gray-100">{title}</h2>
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
        <Clock size={28} strokeWidth={1.5} className="mb-3 opacity-60" />
        <p className="text-xs">{emptyText}</p>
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
                'size-2 rounded-full',
                getVariant(log.action) === 'success'
                  ? 'bg-success'
                  : getVariant(log.action) === 'danger'
                    ? 'bg-danger'
                    : 'bg-gray-900 dark:bg-gray-200',
              )}
            />
            {index < logs.length - 1 && (
              <span className="mt-2 h-full min-h-10 w-px bg-gray-200 dark:bg-gray-800" />
            )}
          </div>
          <div className="min-w-0 flex-1 pb-4">
            <div className="flex items-start justify-between gap-3">
              <StatusBadge variant={getVariant(log.action)}>{log.action}</StatusBadge>
              <span className="shrink-0 text-xs text-gray-400">
                {formatTime ? formatTime(log.createdAt) : log.createdAt}
              </span>
            </div>
            <p className="mt-1.5 line-clamp-2 text-xs leading-5 text-gray-600 dark:text-gray-300">
              {log.detail || '无详细信息'}
            </p>
          </div>
        </div>
      ))}
    </div>
  );
}
