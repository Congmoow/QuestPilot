import { useMemo } from 'react';
import { DuotoneChartPieSlice } from '../../../components/MinimalIcons';
import { ChartCard, SelectInput } from '../../../components/ui';
import { TYPE_LABELS } from '../../../lib/questionLabels';
import { TYPE_ORDER, formatNumber } from '../hooks/useDashboard';
import { buildTypePieOption, type ChartThemeTokens } from '../utils/chartOptions';
import EChartsCanvas from './EChartsCanvas';

export interface TypeDistributionCardProps {
  banks: ReadonlyArray<{ id: number; name: string }>;
  selectedTypeBankId: number | null;
  onSelectTypeBankId: (bankId: number | null) => void;
  typeDistribution: ReadonlyArray<{ type: string; count: number }>;
  totalQuestions: number;
  chartTokens: ChartThemeTokens;
}

export function TypeDistributionCard({
  banks,
  selectedTypeBankId,
  onSelectTypeBankId,
  typeDistribution,
  totalQuestions,
  chartTokens,
}: TypeDistributionCardProps) {
  const chartData = useMemo(
    () =>
      TYPE_ORDER.map((type) => {
        const found = typeDistribution.find((item) => item.type === type);
        return {
          name: TYPE_LABELS[type as keyof typeof TYPE_LABELS],
          value: found ? found.count : 0,
          type,
        };
      }).filter((item) => item.value > 0),
    [typeDistribution],
  );

  const currentTotalQuestions = typeDistribution.reduce((sum, item) => sum + item.count, 0);
  const distributionTotal = selectedTypeBankId ? currentTotalQuestions : totalQuestions;
  const pieOption = useMemo(
    () => buildTypePieOption(chartData, chartTokens),
    [chartData, chartTokens],
  );

  return (
    <ChartCard
      className="lg:col-span-5"
      title="题型分布"
      icon={DuotoneChartPieSlice}
      action={
        <SelectInput
          value={selectedTypeBankId || ''}
          onChange={(e) => onSelectTypeBankId(e.target.value ? Number(e.target.value) : null)}
          aria-label="筛选题型分布题库"
          className="h-8 min-h-8 w-36 text-xs sm:w-40"
        >
          <option value="">全部题库</option>
          {banks.map((bank) => (
            <option key={bank.id} value={bank.id}>
              {bank.name}
            </option>
          ))}
        </SelectInput>
      }
    >
      <div className="grid items-center gap-5 sm:grid-cols-[160px_minmax(0,1fr)]">
        <div className="relative mx-auto h-[160px] w-[160px] shrink-0">
          <EChartsCanvas option={pieOption} height={160} ariaLabel="题型分布环形图" />
          <div className="pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 text-center">
            <p className="text-[11px] font-medium text-gray-400">
              {selectedTypeBankId ? '题库题数' : '总题数'}
            </p>
            <p className="mt-0.5 text-xl font-semibold tracking-tight tabular-nums text-gray-900 dark:text-gray-100">
              {formatNumber(distributionTotal)}
            </p>
          </div>
        </div>

        <div className="space-y-2">
          {TYPE_ORDER.map((type, index) => {
            const found = typeDistribution.find((item) => item.type === type);
            const count = found ? found.count : 0;
            const ratio = distributionTotal > 0 ? (count / distributionTotal) * 100 : 0;
            const percentage = ratio.toFixed(1);

            return (
              <div key={type} className="space-y-1">
                <div className="flex items-center justify-between gap-2 text-xs">
                  <span className="flex items-center gap-2 font-medium text-gray-700 dark:text-gray-300">
                    <span
                      className="size-2 shrink-0 rounded-full"
                      style={{ backgroundColor: chartTokens.pieColors[index] }}
                    />
                    {TYPE_LABELS[type as keyof typeof TYPE_LABELS]}
                  </span>
                  <span className="tabular-nums text-gray-500 dark:text-gray-400">
                    <strong className="font-semibold text-gray-900 dark:text-gray-100">
                      {formatNumber(count)}
                    </strong>{' '}
                    · {percentage}%
                  </span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-gray-200/80 dark:bg-[#292929]">
                  <div
                    className="h-full rounded-full transition-all duration-300"
                    style={{
                      width: `${Math.min(100, ratio)}%`,
                      backgroundColor: chartTokens.pieColors[index],
                    }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </ChartCard>
  );
}

export default TypeDistributionCard;
