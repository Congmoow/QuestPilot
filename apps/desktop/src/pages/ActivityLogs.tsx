import { useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Loader2, RefreshCw } from 'lucide-react';
import { getOperationLogs } from '../api';
import { queryKeys } from '../api/queryKeys';
import { DuotoneClockCounterClockwise } from '../components/MinimalIcons';
import {
  ActionButton,
  AlertBanner,
  EmptyState,
  PageHeader,
  SearchInput,
  SelectInput,
  SurfaceCard,
  TimelineLog,
} from '../components/ui';
import { formatOperationTime } from '../features/dashboard/hooks/useDashboard';
import { cn } from '../lib/utils';

type LogCategory = 'all' | 'bank' | 'question' | 'practice' | 'ai_fsrs';

const CATEGORY_TABS: Array<{ id: LogCategory; label: string }> = [
  { id: 'all', label: '全部' },
  { id: 'bank', label: '题库' },
  { id: 'question', label: '题目与导入' },
  { id: 'practice', label: '练习与错题' },
  { id: 'ai_fsrs', label: 'AI / FSRS' },
];

function matchCategory(action: string, category: LogCategory): boolean {
  if (category === 'all') return true;
  if (category === 'bank') return action.includes('题库');
  if (category === 'question') {
    return (
      action.includes('题目') ||
      action.includes('导入') ||
      action.includes('删除') ||
      action.includes('恢复')
    );
  }
  if (category === 'practice') return action.includes('练习') || action.includes('错题');
  if (category === 'ai_fsrs') {
    return action.includes('FSRS') || action.includes('Prompt') || action.includes('AI');
  }
  return true;
}

const ActivityLogs = () => {
  const [limit, setLimit] = useState<number>(100);
  const [category, setCategory] = useState<LogCategory>('all');
  const [keyword, setKeyword] = useState('');

  const {
    data: logs = [],
    isLoading,
    isFetching,
    error,
    refetch,
  } = useQuery({
    queryKey: queryKeys.dashboard.operationLogs(limit),
    queryFn: () => getOperationLogs(limit),
  });

  const filteredLogs = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    return logs.filter((log) => {
      if (!matchCategory(log.action, category)) return false;
      if (!q) return true;
      return log.action.toLowerCase().includes(q) || (log.detail ?? '').toLowerCase().includes(q);
    });
  }, [logs, category, keyword]);

  return (
    <div className="space-y-5">
      <PageHeader
        title="操作日志"
        subtitle={`追踪题库变更、导入导出、刷题练习与 FSRS 优化历史（当前显示 ${filteredLogs.length} / ${logs.length} 条）`}
        actions={
          <div className="flex items-center gap-2">
            <SelectInput
              value={limit}
              onChange={(e) => setLimit(Number(e.target.value) || 100)}
              aria-label="日志加载上限"
              className="h-9 min-h-9 w-32 text-xs"
            >
              <option value={50}>最近 50 条</option>
              <option value={100}>最近 100 条</option>
              <option value={200}>最近 200 条</option>
              <option value={500}>最近 500 条</option>
            </SelectInput>
            <ActionButton
              variant="secondary"
              icon={RefreshCw}
              loading={isFetching}
              onClick={() => void refetch()}
            >
              刷新
            </ActionButton>
          </div>
        }
      />

      <SurfaceCard padding="p-4">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex flex-wrap items-center gap-1.5">
            {CATEGORY_TABS.map((tab) => (
              <button
                key={tab.id}
                type="button"
                onClick={() => setCategory(tab.id)}
                className={cn(
                  'rounded-lg px-3 py-1.5 text-xs font-medium transition-colors',
                  category === tab.id
                    ? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
                    : 'bg-gray-100/80 text-gray-600 hover:bg-gray-200/80 dark:bg-[#222222] dark:text-gray-400 dark:hover:bg-[#2c2c2c]',
                )}
              >
                {tab.label}
              </button>
            ))}
          </div>

          <SearchInput
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            onClear={() => setKeyword('')}
            placeholder="搜索操作类型或详情..."
            className="w-full sm:w-64"
          />
        </div>
      </SurfaceCard>

      {error ? (
        <AlertBanner type="danger" title="加载操作日志失败">
          {error instanceof Error ? error.message : '未知错误'}
        </AlertBanner>
      ) : isLoading ? (
        <SurfaceCard className="flex min-h-[260px] items-center justify-center" padding="p-8">
          <Loader2 className="size-6 animate-spin text-primary" />
          <span className="ml-2.5 text-sm text-gray-500 dark:text-gray-400">正在加载日志...</span>
        </SurfaceCard>
      ) : filteredLogs.length === 0 ? (
        <SurfaceCard padding="p-8">
          <EmptyState
            icon={DuotoneClockCounterClockwise}
            title={logs.length === 0 ? '暂无操作日志' : '没有匹配的日志记录'}
            description={
              logs.length === 0
                ? '创建题库、导入题目或完成练习后，这里会自动记录时间线动态。'
                : '请尝试清空筛选条件或放宽搜索关键词。'
            }
          />
        </SurfaceCard>
      ) : (
        <SurfaceCard padding="p-5">
          <TimelineLog
            logs={filteredLogs as Parameters<typeof TimelineLog>[0]['logs']}
            formatTime={formatOperationTime}
          />
        </SurfaceCard>
      )}
    </div>
  );
};

export default ActivityLogs;
