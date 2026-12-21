import { useMemo, useState } from 'react';
import { Flame } from 'lucide-react';
import type { DailyActivityPoint } from '../../../api';
import { ChartCard } from '../../../components/ui';
import { cn } from '../../../lib/utils';
import { formatNumber } from '../hooks/useDashboard';
import {
  buildHeatmapOption,
  prevIsoDate,
  subtractIsoDays,
  type ChartThemeTokens,
} from '../utils/chartOptions';
import EChartsCanvas from './EChartsCanvas';

export interface ActivityHeatmapCardProps {
  activeHeatmapItems: readonly DailyActivityPoint[];
  recent90Range: [string, string];
  chartTokens: ChartThemeTokens;
}

export function ActivityHeatmapCard({
  activeHeatmapItems,
  recent90Range,
  chartTokens,
}: ActivityHeatmapCardProps) {
  const [heatmapWindow, setHeatmapWindow] = useState<'auto' | '90d' | 'active'>('auto');

  const hasRecent90Activity = useMemo(
    () => activeHeatmapItems.some((item) => item.date >= recent90Range[0]),
    [activeHeatmapItems, recent90Range],
  );
  const hasHistoricalOnlyActivity = !hasRecent90Activity && activeHeatmapItems.length > 0;
  const resolvedHeatmapWindow: '90d' | 'active' =
    heatmapWindow === 'auto' ? (hasHistoricalOnlyActivity ? 'active' : '90d') : heatmapWindow;

  const effectiveHeatmapRange = useMemo<[string, string]>(() => {
    if (resolvedHeatmapWindow === 'active' && activeHeatmapItems.length > 0) {
      const latestDate = activeHeatmapItems[activeHeatmapItems.length - 1].date;
      const earliestDate = activeHeatmapItems[0].date;
      const candidateStart = subtractIsoDays(latestDate, 179);
      const start = earliestDate > candidateStart ? subtractIsoDays(latestDate, 179) : earliestDate;
      return [start, latestDate];
    }
    return recent90Range;
  }, [activeHeatmapItems, recent90Range, resolvedHeatmapWindow]);

  const visibleHeatmapItems = useMemo(
    () =>
      activeHeatmapItems.filter(
        (item) => item.date >= effectiveHeatmapRange[0] && item.date <= effectiveHeatmapRange[1],
      ),
    [activeHeatmapItems, effectiveHeatmapRange],
  );

  const totalHeatmapAttempts = useMemo(
    () => visibleHeatmapItems.reduce((sum, item) => sum + Number(item.attemptCount || 0), 0),
    [visibleHeatmapItems],
  );
  const activeStudyDays = visibleHeatmapItems.length;

  const { currentStreakDays, todayAttempts } = useMemo(() => {
    const attemptByDate = new Map<string, number>();
    for (const item of activeHeatmapItems) {
      attemptByDate.set(item.date, Number(item.attemptCount || 0));
    }
    const todayKey = recent90Range[1];
    const todayCount = attemptByDate.get(todayKey) ?? 0;

    let streak = 0;
    let cursorKey = todayCount > 0 ? todayKey : prevIsoDate(todayKey);
    while (attemptByDate.has(cursorKey)) {
      streak += 1;
      cursorKey = prevIsoDate(cursorKey);
    }
    return { currentStreakDays: streak, todayAttempts: todayCount };
  }, [activeHeatmapItems, recent90Range]);

  const heatmapOption = useMemo(
    () => buildHeatmapOption(visibleHeatmapItems, effectiveHeatmapRange, chartTokens),
    [chartTokens, effectiveHeatmapRange, visibleHeatmapItems],
  );

  return (
    <ChartCard
      className="lg:col-span-6"
      title={resolvedHeatmapWindow === 'active' ? '学习热力图' : '近 90 天学习热力图'}
      icon={Flame}
      action={
        <div className="flex flex-wrap items-center gap-2 text-xs text-gray-500 dark:text-gray-400">
          {hasHistoricalOnlyActivity && (
            <div className="inline-flex rounded-md border border-gray-200/80 bg-gray-100/70 p-0.5 text-[11px] dark:border-[#2a2a2a] dark:bg-[#1f1f1f]">
              <button
                type="button"
                onClick={() => setHeatmapWindow('active')}
                className={cn(
                  'rounded px-1.5 py-0.5 font-medium transition-colors',
                  resolvedHeatmapWindow === 'active'
                    ? 'bg-white text-gray-900 shadow-xs dark:bg-[#2c2c2c] dark:text-gray-100'
                    : 'text-gray-500 hover:text-gray-800 dark:text-gray-400 dark:hover:text-gray-200',
                )}
              >
                活跃期
              </button>
              <button
                type="button"
                onClick={() => setHeatmapWindow('90d')}
                className={cn(
                  'rounded px-1.5 py-0.5 font-medium transition-colors',
                  resolvedHeatmapWindow === '90d'
                    ? 'bg-white text-gray-900 shadow-xs dark:bg-[#2c2c2c] dark:text-gray-100'
                    : 'text-gray-500 hover:text-gray-800 dark:text-gray-400 dark:hover:text-gray-200',
                )}
              >
                近90天
              </button>
            </div>
          )}
          <span className="rounded-md bg-emerald-50 px-2 py-0.5 text-[11px] font-semibold text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300">
            {currentStreakDays > 0
              ? `连续 ${currentStreakDays} 天${todayAttempts === 0 ? '（待打卡）' : ''}`
              : todayAttempts > 0
                ? `今日 ${todayAttempts} 题`
                : '今日待打卡'}
          </span>
          <span>
            活跃{' '}
            <strong className="font-semibold tabular-nums text-gray-900 dark:text-gray-100">
              {activeStudyDays}
            </strong>{' '}
            天 ·{' '}
            <strong className="font-semibold tabular-nums text-gray-900 dark:text-gray-100">
              {formatNumber(totalHeatmapAttempts)}
            </strong>{' '}
            题
          </span>
        </div>
      }
    >
      <EChartsCanvas option={heatmapOption} height={200} ariaLabel="学习活跃热力图" />
    </ChartCard>
  );
}

export default ActivityHeatmapCard;
