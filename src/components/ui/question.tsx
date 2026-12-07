import React, { type ButtonHTMLAttributes, type ElementType, type ReactNode } from 'react';
import { ArrowRight, CalendarDays, Edit3, Trash2 } from 'lucide-react';
import { getPublicAssetPath } from '../../lib/assets';
import { cn } from '../../lib/utils';
import { ActionButton, IconButton, SurfaceCard, StatusBadge } from './base';

const typeVariants: Record<
  string,
  'primary' | 'success' | 'warning' | 'danger' | 'muted' | 'purple' | 'orange'
> = {
  single: 'primary',
  multiple: 'success',
  boolean: 'orange',
  fill: 'purple',
  short: 'muted',
};

const QB_ICONS = [
  '/questionbank-icons/QBicon1.webp',
  '/questionbank-icons/QBicon2.webp',
  '/questionbank-icons/QBicon3.webp',
  '/questionbank-icons/QBicon4.webp',
  '/questionbank-icons/QBicon5.webp',
  '/questionbank-icons/QBicon6.webp',
  '/questionbank-icons/QBicon7.webp',
];

const getRandomIcon = (bankId: number | undefined) => {
  const seed = bankId ? bankId * 9301 + 49297 : Date.now();
  const index = seed % QB_ICONS.length;
  return getPublicAssetPath(QB_ICONS[index]);
};

export function QuestionBankCard({
  bank,
  icon: _Icon,
  onClick,
  onEdit,
  onDelete,
  formatDate,
  toneClass: _toneClass = 'bg-blue-50 text-primary',
}: {
  bank: {
    id: number;
    name: string;
    description?: string | null;
    createdAt: string;
    questionCount?: number;
    question_count?: number;
  };
  icon?: ElementType;
  onClick?: () => void;
  onEdit?: ButtonHTMLAttributes<HTMLButtonElement>['onClick'];
  onDelete?: ButtonHTMLAttributes<HTMLButtonElement>['onClick'];
  formatDate?: (v: string) => string;
  toneClass?: string;
}) {
  const iconSrc = getRandomIcon(bank.id);

  return (
    <SurfaceCard
      hover
      as="article"
      role="button"
      tabIndex={0}
      className="group flex h-full cursor-pointer flex-col overflow-hidden"
      padding="p-0"
      onClick={onClick}
      onKeyDown={(e) => {
        if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
          e.preventDefault();
          onClick?.();
        }
      }}
    >
      <div className="flex items-start gap-4">
        <div className="size-[72px] shrink-0 overflow-hidden rounded-br-2xl bg-gray-50 dark:bg-gray-900/40">
          <img src={iconSrc} alt="" className="h-full w-full object-cover dark:opacity-90" />
        </div>
        <div className="min-w-0 flex-1 py-4 pr-4">
          <h3 className="line-clamp-2 text-sm font-extrabold leading-5 text-gray-900 dark:text-white">
            {bank.name}
          </h3>
          <p className="mt-1 text-xs font-semibold text-primary dark:text-blue-300">
            {bank.questionCount || 0} 道题目
          </p>
        </div>
      </div>
      <p className="mt-3 line-clamp-2 min-h-[40px] flex-1 px-5 text-xs leading-5 text-gray-500 dark:text-gray-400">
        {bank.description || '暂无描述'}
      </p>
      <div className="mt-4 flex items-center justify-between border-t border-gray-100 px-5 py-3 dark:border-gray-700/80">
        <span className="inline-flex items-center gap-1.5 text-xs text-gray-400">
          <CalendarDays size={13} />
          创建于 {formatDate ? formatDate(bank.createdAt) : bank.createdAt}
        </span>
        <div className="flex items-center gap-1">
          <IconButton label="编辑题库" icon={Edit3} onClick={onEdit} />
          <IconButton
            label="删除题库"
            icon={Trash2}
            onClick={onDelete}
            className="hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
          />
        </div>
      </div>
    </SurfaceCard>
  );
}

export function PracticeCard({
  bank,
  icon: _Icon,
  index: _index = 0,
  selected = false,
  onSelect,
  onStart,
}: {
  bank: { id: number; name: string; questionCount?: number; question_count?: number };
  icon?: ElementType;
  index?: number;
  selected?: boolean;
  onSelect?: () => void;
  onStart?: ButtonHTMLAttributes<HTMLButtonElement>['onClick'];
}) {
  const iconSrc = getRandomIcon(bank.id);

  return (
    <SurfaceCard
      hover
      as="article"
      className={cn(
        'group flex h-full cursor-pointer flex-col overflow-hidden',
        selected && 'ring-2 ring-primary/40',
      )}
      padding="p-0"
      onClick={onSelect}
    >
      <div className="flex flex-1 items-center gap-4">
        <div className="size-[72px] shrink-0 overflow-hidden rounded-br-2xl bg-gray-50 dark:bg-gray-900/40">
          <img src={iconSrc} alt="" className="h-full w-full object-cover dark:opacity-90" />
        </div>
        <div className="min-w-0 flex-1 py-4 pr-4">
          <h3 className="line-clamp-2 text-sm font-extrabold text-gray-900 dark:text-white">
            {bank.name}
          </h3>
          <p className="mt-2 text-xs font-semibold text-gray-500 dark:text-gray-400">
            {bank.questionCount || 0} 道题目
          </p>
        </div>
      </div>
      <div className="mx-5 mb-5 mt-3">
        <button
          type="button"
          onClick={onStart}
          className="flex w-full items-center justify-between gap-3 rounded-2xl bg-primary-soft p-2 pl-4 text-left text-sm font-bold text-primary transition-colors hover:bg-blue-100/90 dark:text-blue-300 dark:hover:bg-blue-900/40"
        >
          <span>开始练习</span>
          <span className="inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-white text-primary shadow-sm dark:bg-gray-800 dark:text-blue-300">
            <ArrowRight size={17} />
          </span>
        </button>
      </div>
    </SurfaceCard>
  );
}

export function QuestionCard({
  children,
  selected = false,
  className,
}: {
  children?: ReactNode;
  selected?: boolean;
  className?: string;
}) {
  return (
    <SurfaceCard className={cn(selected && 'ring-2 ring-primary/25', className)} padding="p-6">
      {children}
    </SurfaceCard>
  );
}

export function QuizShell({
  current,
  total,
  answeredCount,
  headerActions,
  leftActions,
  children,
  actions,
  className,
}: {
  current: number;
  total: number;
  answeredCount?: number;
  headerActions?: ReactNode;
  leftActions?: ReactNode;
  children?: ReactNode;
  actions?: ReactNode;
  className?: string;
}) {
  const completed = answeredCount !== undefined ? answeredCount : Math.max(0, current - 1);
  const progress = total > 0 ? Math.min(100, Math.round((completed / total) * 100)) : 0;
  return (
    <div className={cn('mx-auto max-w-3xl space-y-5', className)}>
      <div>
        <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-sm font-semibold text-gray-500 dark:text-gray-400">
          <div className="flex items-center gap-3">
            <span>
              第 {current} 题 / 共 {total} 题
            </span>
            <span className="text-xs text-gray-400">
              已完成 {completed}/{total} ({progress}%)
            </span>
          </div>
          {headerActions && <div className="flex items-center gap-2">{headerActions}</div>}
        </div>
        <div className="h-2 overflow-hidden rounded-full bg-blue-100 dark:bg-gray-700">
          <div
            className="h-full rounded-full bg-primary transition-all duration-200"
            style={{ width: `${progress}%` }}
          />
        </div>
      </div>
      <SurfaceCard padding="p-6 sm:p-7">
        {children}
        {(leftActions || actions) && (
          <div className="mt-6 flex flex-wrap items-center justify-between gap-3 border-t border-gray-100 pt-5 dark:border-gray-700">
            <div className="flex items-center gap-2">{leftActions}</div>
            <div className="flex items-center gap-3">{actions}</div>
          </div>
        )}
      </SurfaceCard>
    </div>
  );
}

export function AnswerOptionCard({
  children,
  state = 'default',
  onClick,
  disabled,
}: {
  children?: ReactNode;
  state?: 'default' | 'selected' | 'correct' | 'wrong';
  onClick?: () => void;
  disabled?: boolean;
}) {
  const stateClass = {
    default:
      'border-gray-200 bg-white text-gray-900 hover:border-primary hover:bg-blue-50/60 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-100 dark:hover:border-blue-500/70 dark:hover:bg-gray-700/80',
    selected:
      'border-primary bg-primary-soft text-primary dark:border-blue-400 dark:bg-primary-soft dark:text-blue-200',
    correct:
      'border-green-300 bg-green-50 text-green-800 dark:border-green-700 dark:bg-green-900/30 dark:text-green-200',
    wrong:
      'border-red-300 bg-red-50 text-red-800 dark:border-red-700 dark:bg-red-900/30 dark:text-red-200',
  };
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={cn(
        'w-full rounded-2xl border p-4 text-left transition-all active:scale-[0.99] disabled:cursor-default',
        stateClass[state] || stateClass.default,
      )}
    >
      {children}
    </button>
  );
}

export function ResultSummary({
  title,
  subtitle,
  stats,
  score,
  actions,
  icon: Icon,
}: {
  title: ReactNode;
  subtitle?: ReactNode;
  stats: Array<{ label: string; value: ReactNode; className?: string }>;
  score?: number | null;
  actions?: ReactNode;
  icon?: ElementType;
}) {
  return (
    <SurfaceCard className="mx-auto max-w-2xl text-center" padding="p-8">
      {Icon && (
        <div className="ui-icon-tile mx-auto mb-6 size-20 bg-primary-soft text-primary dark:text-blue-300">
          <Icon size={38} />
        </div>
      )}
      <h2 className="text-2xl font-extrabold text-gray-900 dark:text-white">{title}</h2>
      {subtitle && <p className="mt-2 text-gray-500 dark:text-gray-400">{subtitle}</p>}
      <div className="my-8 grid grid-cols-1 gap-4 sm:grid-cols-3">
        {stats.map((item) => (
          <div
            key={item.label}
            className={cn('rounded-2xl p-4', item.className || 'bg-gray-50 dark:bg-gray-700')}
          >
            <p className="text-3xl font-extrabold">{item.value}</p>
            <p className="mt-1 text-sm text-gray-500 dark:text-gray-400">{item.label}</p>
          </div>
        ))}
      </div>
      {score != null && (
        <div className="mb-8">
          <p className="text-6xl font-extrabold text-primary dark:text-blue-400">{score}%</p>
          <p className="mt-2 text-gray-500 dark:text-gray-400">正确率</p>
        </div>
      )}
      {actions && <div className="flex flex-wrap justify-center gap-3">{actions}</div>}
    </SurfaceCard>
  );
}

export function Pagination({
  page,
  totalPages,
  onPageChange,
  className,
}: {
  page: number;
  totalPages: number;
  onPageChange: (page: number) => void;
  className?: string;
}) {
  if (!totalPages || totalPages <= 1) return null;
  return (
    <div className={cn('flex items-center justify-center gap-2', className)}>
      <ActionButton
        variant="secondary"
        size="sm"
        disabled={page <= 1}
        onClick={() => onPageChange(page - 1)}
      >
        上一页
      </ActionButton>
      <span className="px-3 text-sm font-semibold text-gray-500">
        {page} / {totalPages}
      </span>
      <ActionButton
        variant="secondary"
        size="sm"
        disabled={page >= totalPages}
        onClick={() => onPageChange(page + 1)}
      >
        下一页
      </ActionButton>
    </div>
  );
}

export function TypeBadge({ type, label }: { type: string; label: ReactNode }) {
  return <StatusBadge variant={typeVariants[type] ?? 'muted'}>{label}</StatusBadge>;
}
