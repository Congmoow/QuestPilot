import { useContext, useMemo, useState } from 'react';
import { useNavigate } from '@tanstack/react-router';
import type { EChartsCoreOption } from 'echarts/core';
import {
  BookOpenCheck,
  Calendar,
  ChevronRight,
  Flame,
  Loader2,
  Play,
  Plus,
  Radar,
  RefreshCw,
  Upload,
} from 'lucide-react';
import { motion } from 'framer-motion';
import {
  BankGlyphIcon,
  DuotoneBookBookmark,
  DuotoneChartPieSlice,
  DuotoneClockCounterClockwise,
  DuotoneFiles,
  DuotoneStack,
  DuotoneTarget,
  DuotoneTrendUp,
} from '../components/MinimalIcons';
import {
  ActionButton,
  AlertBanner,
  ChartCard,
  EmptyState,
  PageHeader,
  SelectInput,
  StatCard,
  SurfaceCard,
  TimelineLog,
} from '../components/ui';
import Dialog from '../components/Dialog';
import { ThemeContext } from '../components/Layout';
import { TYPE_LABELS } from '../lib/questionLabels';
import { getAccuracyChartColor } from '../lib/semanticColors';
import EChartsCanvas from '../features/dashboard/components/EChartsCanvas';
import {
  TYPE_ORDER,
  TYPE_COLORS,
  TYPE_COLORS_DARK,
  formatOperationTime,
  formatNumber,
  useDashboard,
} from '../features/dashboard/hooks/useDashboard';

function formatIsoDate(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

const Dashboard = () => {
  const navigate = useNavigate();
  const { resolvedTheme } = useContext(ThemeContext);
  const isDark = resolvedTheme === 'dark';

  const {
    banks,
    loading,
    error,
    dashboardStats,
    operationLogs,
    allLogsOpen,
    setAllLogsOpen,
    allOperationLogs,
    loadingAllLogs,
    selectedBankId,
    setSelectedBankId,
    isBankManuallySelected: _isBankManuallySelected,
    setIsBankManuallySelected,
    loadingRecords,
    trendBanks,
    selectedTypeBankId,
    setSelectedTypeBankId,
    typeDistribution,
    totalPracticeCount,
    practicedBankCount,
    overallAvgAccuracy,
    totalWrongCount,
    wrongBankCount,
    latestPracticedBankName,
    bankOverviewList,
    selectedBankSummary,
    practiceChartData,
    reviewForecast,
    activityHeatmap,
    knowledgeMastery,
    refetchAll,
  } = useDashboard();

  const [todayText] = useState(() =>
    new Date()
      .toLocaleDateString('zh-CN', {
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
      })
      .replace(/\//g, '-'),
  );

  const [heatmapRange] = useState<[string, string]>(() => {
    const end = new Date();
    const start = new Date();
    start.setDate(end.getDate() - 89);
    return [formatIsoDate(start), formatIsoDate(end)];
  });

  const intakeTrendText =
    dashboardStats.todayQuestions > 0
      ? `今日 +${formatNumber(dashboardStats.todayQuestions)} · 本周 +${formatNumber(dashboardStats.weekQuestions)}`
      : dashboardStats.weekQuestions > 0
        ? `本周新增 +${formatNumber(dashboardStats.weekQuestions)} · 共 ${banks.length} 个题库`
        : `共 ${banks.length} 个题库`;

  const stats = [
    {
      title: '总题目数',
      value: formatNumber(dashboardStats.totalQuestions),
      icon: DuotoneStack,
      trend: { label: intakeTrendText },
      onClick: () => void navigate({ to: '/question-preview' }),
    },
    {
      title: '待复习错题',
      value: formatNumber(totalWrongCount),
      icon: DuotoneBookBookmark,
      trend: {
        label: totalWrongCount > 0 ? `分布于 ${wrongBankCount} 个题库` : '暂无错题，继续保持',
      },
      onClick: () => void navigate({ to: '/wrong-book' }),
    },
    {
      title: '累计练习',
      value: `${formatNumber(totalPracticeCount)} 次`,
      icon: DuotoneTarget,
      trend: {
        label:
          practicedBankCount > 0
            ? `已覆盖 ${practicedBankCount} / ${banks.length} 个题库`
            : '尚未开始刷题',
      },
      onClick: () => void navigate({ to: '/practice' }),
    },
    {
      title: '平均正确率',
      value: overallAvgAccuracy !== null ? `${overallAvgAccuracy}%` : '—',
      icon: DuotoneTrendUp,
      trend: {
        label: latestPracticedBankName ? `最近：${latestPracticedBankName}` : '完成首轮练习后统计',
      },
      onClick: () => void navigate({ to: '/practice' }),
    },
  ];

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
  const distributionTotal = selectedTypeBankId
    ? currentTotalQuestions
    : dashboardStats.totalQuestions;

  const gridColor = isDark ? '#292929' : '#E5E5E5';
  const tickColor = isDark ? '#A3A3A3' : '#737373';
  const tooltipBg = isDark ? '#1c1c1c' : '#ffffff';
  const tooltipBorder = isDark ? '#323232' : '#e5e7eb';
  const tooltipText = isDark ? '#f3f4f6' : '#111827';
  const pieStroke = isDark ? '#1C1C1C' : '#FAFAFA';
  const emptyPieFill = isDark ? '#292929' : '#E5E5E5';
  const pieColors = isDark ? TYPE_COLORS_DARK : TYPE_COLORS;

  const accuracyValues = practiceChartData.map((item) => Number(item.accuracy || 0));
  const latestAccuracy = accuracyValues.length > 0 ? accuracyValues[accuracyValues.length - 1] : 0;
  const latestAccuracyColor = getAccuracyChartColor(latestAccuracy, isDark);

  const accuracyOption = useMemo<EChartsCoreOption>(
    () => ({
      animation: false,
      grid: { top: 14, right: 16, bottom: 24, left: 42 },
      tooltip: {
        trigger: 'axis',
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        formatter: (params: unknown) => {
          const list = Array.isArray(params) ? params : [params];
          const first = list[0] as { dataIndex?: number } | undefined;
          const item =
            typeof first?.dataIndex === 'number' ? practiceChartData[first.dataIndex] : undefined;
          if (!item) return '';
          return `<div><strong>${item.fullDate || item.date}</strong> ${item.time}<br/>正确率：<b>${item.accuracy}%</b>（${item.correctCount}/${item.totalQuestions}）</div>`;
        },
      },
      xAxis: {
        type: 'category',
        boundaryGap: false,
        data: practiceChartData.map((item) => item.date),
        axisLine: { lineStyle: { color: gridColor } },
        axisTick: { show: false },
        axisLabel: { color: tickColor, fontSize: 11 },
      },
      yAxis: {
        type: 'value',
        min: 0,
        max: 100,
        interval: 25,
        splitLine: { lineStyle: { color: gridColor, type: 'dashed' } },
        axisLabel: { color: tickColor, fontSize: 11, formatter: '{value}%' },
      },
      series: [
        {
          type: 'line',
          smooth: 0.3,
          symbol: 'circle',
          symbolSize: 7,
          lineStyle: { width: 2.5, color: latestAccuracyColor },
          areaStyle: {
            color: {
              type: 'linear',
              x: 0,
              y: 0,
              x2: 0,
              y2: 1,
              colorStops: [
                { offset: 0, color: `${latestAccuracyColor}40` },
                { offset: 1, color: `${latestAccuracyColor}02` },
              ],
            },
          },
          data: practiceChartData.map((item) => {
            const color = getAccuracyChartColor(Number(item.accuracy || 0), isDark);
            return {
              value: item.accuracy,
              itemStyle: {
                color: isDark ? '#161616' : '#ffffff',
                borderColor: color,
                borderWidth: 2,
              },
            };
          }),
        },
      ],
    }),
    [
      gridColor,
      isDark,
      latestAccuracyColor,
      practiceChartData,
      tickColor,
      tooltipBg,
      tooltipBorder,
      tooltipText,
    ],
  );

  const pieOption = useMemo<EChartsCoreOption>(() => {
    const data =
      chartData.length > 0
        ? chartData.map((entry) => ({
            name: entry.name,
            value: entry.value,
            itemStyle: {
              color: pieColors[TYPE_ORDER.indexOf(entry.type) % pieColors.length],
              borderColor: pieStroke,
              borderWidth: 2.5,
            },
          }))
        : [{ name: '暂无数据', value: 1, itemStyle: { color: emptyPieFill, borderWidth: 0 } }];

    return {
      animation: false,
      tooltip:
        chartData.length > 0
          ? {
              trigger: 'item',
              backgroundColor: tooltipBg,
              borderColor: tooltipBorder,
              textStyle: { color: tooltipText, fontSize: 12 },
              formatter: '{b}：{c} 题 ({d}%)',
            }
          : { show: false },
      series: [
        {
          type: 'pie',
          radius: ['62%', '88%'],
          center: ['50%', '50%'],
          padAngle: chartData.length > 1 ? 2 : 0,
          label: { show: false },
          emphasis: { scale: chartData.length > 0, scaleSize: 4 },
          data,
        },
      ],
    };
  }, [chartData, emptyPieFill, pieColors, pieStroke, tooltipBg, tooltipBorder, tooltipText]);

  const forecastTotalDue = useMemo(
    () => reviewForecast.reduce((sum, day) => sum + Number(day.dueCount || 0), 0),
    [reviewForecast],
  );

  const forecastOption = useMemo<EChartsCoreOption>(
    () => ({
      animation: false,
      grid: { top: 14, right: 12, bottom: 26, left: 36 },
      tooltip: {
        trigger: 'axis',
        axisPointer: { type: 'shadow' },
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        formatter: (params: unknown) => {
          const list = Array.isArray(params) ? params : [params];
          const first = list[0] as { dataIndex?: number } | undefined;
          const item =
            typeof first?.dataIndex === 'number' ? reviewForecast[first.dataIndex] : undefined;
          if (!item) return '';
          return `<div><strong>${item.date}</strong><br/>待复习：<b>${item.dueCount}</b> 题</div>`;
        },
      },
      xAxis: {
        type: 'category',
        data: reviewForecast.map((d, idx) => (idx === 0 ? '今天' : d.date.slice(5))),
        axisLine: { lineStyle: { color: gridColor } },
        axisTick: { show: false },
        axisLabel: { color: tickColor, fontSize: 10 },
      },
      yAxis: {
        type: 'value',
        minInterval: 1,
        splitLine: { lineStyle: { color: gridColor, type: 'dashed' } },
        axisLabel: { color: tickColor, fontSize: 11 },
      },
      series: [
        {
          type: 'bar',
          barMaxWidth: 20,
          data: reviewForecast.map((d, idx) => ({
            value: d.dueCount,
            itemStyle: {
              borderRadius: [4, 4, 0, 0],
              color: idx === 0 ? (isDark ? '#f59e0b' : '#d97706') : isDark ? '#38bdf8' : '#2563eb',
            },
          })),
        },
      ],
    }),
    [gridColor, isDark, reviewForecast, tickColor, tooltipBg, tooltipBorder, tooltipText],
  );

  const totalHeatmapAttempts = useMemo(
    () => activityHeatmap.reduce((sum, item) => sum + Number(item.attemptCount || 0), 0),
    [activityHeatmap],
  );

  const heatmapOption = useMemo<EChartsCoreOption>(() => {
    const maxVal = Math.max(4, ...activityHeatmap.map((item) => Number(item.attemptCount || 0)));
    return {
      animation: false,
      tooltip: {
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        formatter: (params: unknown) => {
          const val = (params as { value?: [string, number] })?.value;
          if (!val) return '';
          return `<div><strong>${val[0]}</strong><br/>作答：<b>${val[1]}</b> 题</div>`;
        },
      },
      visualMap: {
        show: false,
        min: 0,
        max: maxVal,
        inRange: {
          color: isDark
            ? ['#1f2937', '#14532d', '#15803d', '#22c55e', '#4ade80']
            : ['#f1f5f9', '#bbf7d0', '#4ade80', '#16a34a', '#15803d'],
        },
      },
      calendar: {
        top: 24,
        left: 26,
        right: 14,
        bottom: 8,
        cellSize: ['auto', 15],
        range: heatmapRange,
        itemStyle: {
          borderWidth: 2,
          borderColor: isDark ? '#161616' : '#ffffff',
          borderRadius: 3,
        },
        yearLabel: { show: false },
        monthLabel: { color: tickColor, fontSize: 10 },
        dayLabel: { color: tickColor, fontSize: 10, nameMap: 'ZH' },
        splitLine: { show: false },
      },
      series: [
        {
          type: 'heatmap',
          coordinateSystem: 'calendar',
          data: activityHeatmap.map((item) => [item.date, item.attemptCount]),
        },
      ],
    };
  }, [activityHeatmap, heatmapRange, isDark, tickColor, tooltipBg, tooltipBorder, tooltipText]);

  const radarOption = useMemo<EChartsCoreOption>(() => {
    const items = knowledgeMastery.slice(0, 8);
    return {
      animation: false,
      tooltip: {
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
      },
      radar: {
        radius: '68%',
        indicator: items.map((kp) => ({ name: kp.name, max: 100 })),
        axisName: { color: tickColor, fontSize: 11 },
        splitLine: { lineStyle: { color: gridColor } },
        splitArea: { areaStyle: { color: ['transparent'] } },
      },
      series: [
        {
          type: 'radar',
          data: [
            {
              name: '知识点掌握度 (%)',
              value: items.map((kp) => Math.round((kp.pMastered ?? 0.2) * 100)),
              areaStyle: { color: isDark ? 'rgba(56, 189, 248, 0.24)' : 'rgba(37, 99, 235, 0.18)' },
              lineStyle: { color: isDark ? '#38bdf8' : '#2563eb', width: 2 },
              itemStyle: { color: isDark ? '#38bdf8' : '#2563eb' },
            },
          ],
        },
      ],
    };
  }, [gridColor, isDark, knowledgeMastery, tickColor, tooltipBg, tooltipBorder, tooltipText]);

  const summarySubtitle = `${todayText} · 共 ${banks.length} 个题库、${formatNumber(dashboardStats.totalQuestions)} 道题目${
    totalWrongCount > 0 ? `，${formatNumber(totalWrongCount)} 道错题待复习` : ''
  }`;

  if (loading) {
    return (
      <SurfaceCard className="flex min-h-[360px] items-center justify-center" padding="p-8">
        <Loader2 className="size-7 animate-spin text-primary" />
        <span className="ml-3 text-sm font-semibold text-gray-500 dark:text-gray-400">
          正在加载数据看板...
        </span>
      </SurfaceCard>
    );
  }

  if (error) {
    return (
      <SurfaceCard className="space-y-5" padding="p-8">
        <AlertBanner type="danger" title="数据加载失败">
          {error}
        </AlertBanner>
        <ActionButton icon={RefreshCw} onClick={() => void refetchAll()}>
          重新加载
        </ActionButton>
      </SurfaceCard>
    );
  }

  return (
    <div className="space-y-5">
      <PageHeader
        title="数据看板"
        subtitle={summarySubtitle}
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <ActionButton icon={Play} onClick={() => void navigate({ to: '/practice' })}>
              开始刷题
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={BookOpenCheck}
              onClick={() => void navigate({ to: '/wrong-book' })}
            >
              错题复习{totalWrongCount > 0 ? ` (${formatNumber(totalWrongCount)})` : ''}
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={Upload}
              onClick={() => void navigate({ to: '/ai-import' })}
            >
              题目导入
            </ActionButton>
          </div>
        }
      />

      <div className="grid grid-cols-2 gap-3.5 lg:grid-cols-4">
        {stats.map((stat, index) => (
          <motion.div
            key={stat.title}
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: index * 0.03 }}
          >
            <StatCard {...stat} />
          </motion.div>
        ))}
      </div>

      <div className="grid grid-cols-1 gap-5 xl:grid-cols-[minmax(0,1fr)_336px]">
        <div className="min-w-0 space-y-5">
          <ChartCard
            title="练习正确率趋势"
            icon={DuotoneTrendUp}
            action={
              <div className="flex flex-wrap items-center justify-end gap-2.5">
                {selectedBankSummary && (
                  <div className="hidden items-center gap-2 rounded-control border border-gray-200/80 bg-white px-2.5 py-1 text-[11px] font-medium text-gray-500 dark:border-[#292929] dark:bg-[#161616] dark:text-gray-400 sm:inline-flex">
                    <span>
                      最近{' '}
                      <strong className="font-semibold text-gray-900 dark:text-gray-100">
                        {selectedBankSummary.latest}%
                      </strong>
                    </span>
                    <span className="text-gray-300 dark:text-gray-700">|</span>
                    <span>
                      均值{' '}
                      <strong className="font-semibold text-gray-900 dark:text-gray-100">
                        {selectedBankSummary.avg}%
                      </strong>
                    </span>
                  </div>
                )}
                <SelectInput
                  value={selectedBankId || ''}
                  onChange={(e) => {
                    setIsBankManuallySelected(true);
                    setSelectedBankId(Number(e.target.value) || null);
                  }}
                  aria-label="选择正确率趋势题库"
                  className="h-9 min-h-9 w-44 text-xs sm:w-52"
                >
                  {trendBanks.length === 0 && <option value="">暂无题库</option>}
                  {trendBanks.map((bank) => (
                    <option key={bank.id} value={bank.id}>
                      {bank.name}
                    </option>
                  ))}
                </SelectInput>
              </div>
            }
          >
            {loadingRecords ? (
              <div className="flex h-[210px] items-center justify-center">
                <Loader2 className="size-6 animate-spin text-primary" />
              </div>
            ) : !selectedBankId ? (
              <EmptyState
                icon={DuotoneTrendUp}
                title="暂无可展示的题库"
                description="请先创建题库并完成练习，这里会展示正确率变化趋势。"
                className="min-h-[210px] bg-white/70 dark:bg-[#161616]"
              />
            ) : practiceChartData.length === 0 ? (
              <EmptyState
                icon={DuotoneTrendUp}
                title="暂无练习记录"
                description="完成一次练习后，这里会展示正确率变化趋势。"
                action={
                  <ActionButton
                    size="sm"
                    icon={Play}
                    onClick={() => void navigate({ to: '/practice' })}
                  >
                    立即开始练习
                  </ActionButton>
                }
                className="min-h-[210px] bg-white/70 dark:bg-[#161616]"
              />
            ) : (
              <EChartsCanvas option={accuracyOption} height={210} ariaLabel="练习正确率趋势图" />
            )}
          </ChartCard>

          {/* M6/M8 FSRS 14天复习预测 + 90天学习活跃度热力图 */}
          <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
            <ChartCard
              title="FSRS 未来 14 天复习预测"
              icon={Calendar}
              action={
                <span className="text-xs font-medium text-gray-500 dark:text-gray-400">
                  14 天共{' '}
                  <strong className="font-semibold text-gray-900 dark:text-gray-100">
                    {formatNumber(forecastTotalDue)}
                  </strong>{' '}
                  题
                </span>
              }
            >
              {reviewForecast.length === 0 ? (
                <div className="flex h-[180px] items-center justify-center text-xs text-gray-400">
                  暂无 FSRS 排期数据，完成刷题或错题复习后自动生成
                </div>
              ) : (
                <EChartsCanvas
                  option={forecastOption}
                  height={180}
                  ariaLabel="FSRS 未来14天复习负荷预测柱状图"
                />
              )}
            </ChartCard>

            <ChartCard
              title="近 90 天学习热力图"
              icon={Flame}
              action={
                <span className="text-xs font-medium text-gray-500 dark:text-gray-400">
                  累计作答{' '}
                  <strong className="font-semibold text-gray-900 dark:text-gray-100">
                    {formatNumber(totalHeatmapAttempts)}
                  </strong>{' '}
                  次
                </span>
              }
            >
              <EChartsCanvas option={heatmapOption} height={180} ariaLabel="近90天学习热力图" />
            </ChartCard>
          </div>

          <ChartCard
            title="题型分布"
            icon={DuotoneChartPieSlice}
            action={
              <SelectInput
                value={selectedTypeBankId || ''}
                onChange={(e) =>
                  setSelectedTypeBankId(e.target.value ? Number(e.target.value) : null)
                }
                aria-label="筛选题型分布题库"
                className="h-9 min-h-9 w-40 text-xs sm:w-44"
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
            <div className="grid items-center gap-6 md:grid-cols-[176px_minmax(0,1fr)]">
              <div className="relative mx-auto h-[176px] w-[176px] shrink-0">
                <EChartsCanvas option={pieOption} height={176} ariaLabel="题型分布环形图" />
                <div className="pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 text-center">
                  <p className="text-[11px] font-medium text-gray-400">
                    {selectedTypeBankId ? '题库题数' : '总题数'}
                  </p>
                  <p className="mt-0.5 text-2xl font-semibold tracking-tight text-gray-900 dark:text-gray-100">
                    {formatNumber(distributionTotal)}
                  </p>
                </div>
              </div>

              <div className="space-y-2.5">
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
                            style={{ backgroundColor: pieColors[index] }}
                          />
                          {TYPE_LABELS[type as keyof typeof TYPE_LABELS]}
                        </span>
                        <span className="tabular-nums text-gray-500 dark:text-gray-400">
                          <strong className="font-semibold text-gray-900 dark:text-gray-100">
                            {formatNumber(count)}
                          </strong>{' '}
                          题 · {percentage}%
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-gray-200/80 dark:bg-[#292929]">
                        <div
                          className="h-full rounded-full transition-all duration-300"
                          style={{
                            width: `${Math.min(100, ratio)}%`,
                            backgroundColor: pieColors[index],
                          }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </ChartCard>

          {knowledgeMastery.length > 0 && (
            <ChartCard title="知识点掌握度（BKT 模型）" icon={Radar}>
              {knowledgeMastery.length >= 3 ? (
                <EChartsCanvas option={radarOption} height={230} ariaLabel="知识点掌握度雷达图" />
              ) : (
                <div className="space-y-2.5">
                  {knowledgeMastery.map((kp) => {
                    const pct = Math.round((kp.pMastered ?? 0.2) * 100);
                    return (
                      <div key={kp.kpId} className="space-y-1">
                        <div className="flex items-center justify-between text-xs">
                          <span className="font-medium text-gray-800 dark:text-gray-200">
                            {kp.name}
                          </span>
                          <span className="tabular-nums text-gray-500 dark:text-gray-400">
                            掌握度 {pct}% · {kp.evidenceCount} 次证据
                          </span>
                        </div>
                        <div className="h-2 w-full overflow-hidden rounded-full bg-gray-200 dark:bg-[#292929]">
                          <div
                            className="h-full rounded-full bg-blue-500 transition-all"
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </ChartCard>
          )}
        </div>

        <div className="min-w-0 space-y-5">
          <SurfaceCard padding="p-5">
            <div className="mb-3.5 flex items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <DuotoneFiles size={18} className="shrink-0 text-gray-700 dark:text-gray-300" />
                <h2 className="text-sm font-semibold text-gray-900 dark:text-gray-100">题库快览</h2>
              </div>
              <button
                type="button"
                onClick={() => void navigate({ to: '/question-preview' })}
                className="text-xs font-medium text-gray-500 transition-colors hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
              >
                全部 ({banks.length})
              </button>
            </div>

            {bankOverviewList.length === 0 ? (
              <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-gray-200 bg-white px-4 py-6 text-center dark:border-[#292929] dark:bg-[#161616]">
                <p className="text-xs text-gray-500 dark:text-gray-400">还没有题库，先创建一个吧</p>
                <ActionButton
                  size="sm"
                  icon={Plus}
                  onClick={() => void navigate({ to: '/question-preview' })}
                  className="mt-3"
                >
                  前往创建题库
                </ActionButton>
              </div>
            ) : (
              <div className="space-y-2">
                {bankOverviewList.map((bank) => (
                  <button
                    key={bank.id}
                    type="button"
                    onClick={() =>
                      void navigate({ to: '/question-preview', search: { bankId: bank.id } })
                    }
                    className="group flex w-full items-center gap-3 rounded-xl border border-gray-200/85 bg-white px-3 py-2.5 text-left transition-colors hover:border-gray-300 hover:bg-gray-50/70 dark:border-[#292929] dark:bg-[#161616] dark:hover:border-[#3d3d3d] dark:hover:bg-[#202020]"
                  >
                    <BankGlyphIcon
                      bankId={bank.id}
                      size={18}
                      className="shrink-0 text-gray-500 transition-colors group-hover:text-gray-800 dark:text-gray-400 dark:group-hover:text-gray-200"
                    />
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-xs font-semibold text-gray-900 dark:text-gray-100">
                        {bank.name}
                      </p>
                      <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-gray-500 dark:text-gray-400">
                        <span>{formatNumber(bank.questionCount)} 题</span>
                        <span>·</span>
                        <span>
                          {bank.avgAccuracy !== null ? `均分 ${bank.avgAccuracy}%` : '待练习'}
                        </span>
                        {bank.wrongCount > 0 && (
                          <>
                            <span>·</span>
                            <span className="font-medium text-gray-700 dark:text-gray-300">
                              {bank.wrongCount} 错题
                            </span>
                          </>
                        )}
                      </div>
                    </div>
                    <ChevronRight
                      size={14}
                      className="shrink-0 text-gray-300 transition-transform duration-150 group-hover:translate-x-0.5 group-hover:text-gray-700 dark:text-gray-600 dark:group-hover:text-gray-200"
                    />
                  </button>
                ))}
              </div>
            )}
          </SurfaceCard>

          <SurfaceCard padding="p-5">
            <div className="mb-3.5 flex items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <DuotoneClockCounterClockwise
                  size={18}
                  className="shrink-0 text-gray-700 dark:text-gray-300"
                />
                <h2 className="text-sm font-semibold text-gray-900 dark:text-gray-100">最近动态</h2>
              </div>
              {operationLogs.length > 0 && (
                <button
                  type="button"
                  onClick={() => setAllLogsOpen(true)}
                  className="text-xs font-medium text-gray-500 transition-colors hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
                >
                  查看全部
                </button>
              )}
            </div>
            <TimelineLog
              logs={operationLogs.slice(0, 5) as Parameters<typeof TimelineLog>[0]['logs']}
              formatTime={formatOperationTime}
              compact
            />
          </SurfaceCard>
        </div>
      </div>

      <Dialog
        open={allLogsOpen}
        onClose={() => setAllLogsOpen(false)}
        title="全部操作日志（最近 50 条）"
        size="lg"
      >
        {loadingAllLogs ? (
          <div className="flex min-h-[200px] items-center justify-center">
            <Loader2 className="size-6 animate-spin text-primary" />
          </div>
        ) : (
          <TimelineLog
            logs={allOperationLogs as Parameters<typeof TimelineLog>[0]['logs']}
            formatTime={formatOperationTime}
          />
        )}
      </Dialog>
    </div>
  );
};

export default Dashboard;
