import { lazy, Suspense, useMemo, useState } from 'react';
import { useNavigate } from '@tanstack/react-router';
import type { EChartsCoreOption } from 'echarts/core';
import {
  BarChart3,
  BookOpenCheck,
  Calendar,
  Flame,
  Loader2,
  Play,
  Radar,
  RefreshCw,
  SlidersHorizontal,
} from 'lucide-react';
import {
  DuotoneBookBookmark,
  DuotoneChartPieSlice,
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
  SurfaceCard,
} from '../components/ui';
import { useIsDarkTheme } from '../shared/theme/ThemeContext';
import { TYPE_LABELS } from '../lib/questionLabels';
import { buildAccuracyHorizontalStops, interpolateAccuracyColor } from '../lib/semanticColors';
import EChartsCanvas from '../features/dashboard/components/EChartsCanvas';
import {
  TYPE_ORDER,
  TYPE_COLORS,
  TYPE_COLORS_DARK,
  formatNumber,
  useDashboard,
} from '../features/dashboard/hooks/useDashboard';
import { cn } from '../lib/utils';

const KnowledgeManageDialog = lazy(
  () => import('../entities/knowledge/components/KnowledgeManageDialog'),
);

function formatIsoDate(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

function prevIsoDate(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number);
  if (d > 1) {
    return `${y}-${String(m).padStart(2, '0')}-${String(d - 1).padStart(2, '0')}`;
  }
  const prevMonth = m === 1 ? 12 : m - 1;
  const prevYear = m === 1 ? y - 1 : y;
  const isLeap = (prevYear % 4 === 0 && prevYear % 100 !== 0) || prevYear % 400 === 0;
  const daysInMonth = [31, isLeap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][prevMonth - 1];
  return `${prevYear}-${String(prevMonth).padStart(2, '0')}-${String(daysInMonth).padStart(2, '0')}`;
}

function subtractIsoDays(iso: string, days: number): string {
  let cursor = iso;
  for (let i = 0; i < days; i += 1) {
    cursor = prevIsoDate(cursor);
  }
  return cursor;
}

function truncateLabel(text: string, maxLen = 7): string {
  return text.length > maxLen ? `${text.slice(0, maxLen)}…` : text;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

const Dashboard = () => {
  const navigate = useNavigate();
  const isDark = useIsDarkTheme();

  const {
    banks,
    loading,
    error,
    dashboardStats,
    selectedBankId,
    setSelectedBankId,
    isBankManuallySelected: _isBankManuallySelected,
    setIsBankManuallySelected,
    loadingRecords,
    trendBanks,
    selectedTypeBankId,
    setSelectedTypeBankId,
    selectedKnowledgeBankId,
    setSelectedKnowledgeBankId,
    typeDistribution,
    totalPracticeCount,
    practicedBankCount,
    overallAvgAccuracy,
    totalWrongCount,
    wrongBankCount,
    latestPracticedBankName,
    bankAnalyticsList,
    selectedBankSummary,
    practiceChartData,
    reviewForecast,
    activityHeatmap,
    knowledgeMastery,
    refetchMastery,
    refetchAll,
  } = useDashboard();

  const [insightTab, setInsightTab] = useState<'auto' | 'daily' | 'mastery'>('auto');
  const [heatmapWindow, setHeatmapWindow] = useState<'auto' | '90d' | 'active'>('auto');
  const [knowledgeDialogOpen, setKnowledgeDialogOpen] = useState(false);

  const [todayText] = useState(() =>
    new Date()
      .toLocaleDateString('zh-CN', {
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
      })
      .replace(/\//g, '-'),
  );

  const [recent90Range] = useState<[string, string]>(() => {
    const end = new Date();
    const start = new Date();
    start.setDate(end.getDate() - 89);
    return [formatIsoDate(start), formatIsoDate(end)];
  });

  const resolvedInsightMode: 'daily' | 'mastery' =
    insightTab === 'auto' ? (knowledgeMastery.length > 0 ? 'mastery' : 'daily') : insightTab;

  const compactMetrics = [
    {
      label: '总题量',
      value: formatNumber(dashboardStats.totalQuestions),
      meta:
        dashboardStats.todayQuestions > 0
          ? `今日 +${formatNumber(dashboardStats.todayQuestions)}`
          : `${banks.length} 个题库`,
      icon: DuotoneStack,
      onClick: () => void navigate({ to: '/question-preview' }),
    },
    {
      label: '待复错题',
      value: formatNumber(totalWrongCount),
      meta: totalWrongCount > 0 ? `${wrongBankCount} 个题库` : '已清空',
      icon: DuotoneBookBookmark,
      onClick: () => void navigate({ to: '/wrong-book' }),
    },
    {
      label: '累计练习',
      value: `${formatNumber(totalPracticeCount)} 次`,
      meta: `覆盖 ${practicedBankCount}/${banks.length} 库`,
      icon: DuotoneTarget,
      onClick: () => void navigate({ to: '/practice' }),
    },
    {
      label: '平均正确率',
      value: overallAvgAccuracy !== null ? `${overallAvgAccuracy}%` : '—',
      meta: latestPracticedBankName ? truncateLabel(latestPracticedBankName, 10) : '待统计',
      icon: DuotoneTrendUp,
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

  const gridColor = isDark ? 'rgba(255, 255, 255, 0.06)' : 'rgba(0, 0, 0, 0.06)';
  const axisLineColor = isDark ? 'rgba(255, 255, 255, 0.1)' : 'rgba(0, 0, 0, 0.1)';
  const tickColor = isDark ? '#8e8e93' : '#737373';
  const tooltipBg = isDark ? '#1f1f1f' : '#ffffff';
  const tooltipBorder = isDark ? '#333333' : '#e5e7eb';
  const tooltipText = isDark ? '#f3f4f6' : '#111827';
  const tooltipExtraCss = isDark
    ? 'box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45); border-radius: 10px;'
    : 'box-shadow: 0 8px 24px rgba(0, 0, 0, 0.08); border-radius: 10px;';
  const pieStroke = isDark ? '#161616' : '#ffffff';
  const emptyPieFill = isDark ? '#242424' : '#E5E5E5';
  const pieColors = isDark ? TYPE_COLORS_DARK : TYPE_COLORS;

  const accuracyGradientStops = useMemo(() => {
    const values = practiceChartData.map((item) => Number(item.accuracy || 0));
    return buildAccuracyHorizontalStops(values, isDark).map((stop) => ({
      offset: Math.max(0, Math.min(1, Number.parseFloat(stop.offset) / 100)),
      color: stop.color,
    }));
  }, [isDark, practiceChartData]);

  // 1. 练习正确率趋势（按 60%/70% 语义阈值分段映射红/绿折线与下方区域填充）
  const accuracyOption = useMemo<EChartsCoreOption>(
    () => ({
      animation: false,
      grid: { top: 16, right: 16, bottom: 26, left: 42 },
      tooltip: {
        trigger: 'axis',
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        extraCssText: tooltipExtraCss,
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
        axisLine: { lineStyle: { color: axisLineColor } },
        axisTick: { show: false },
        axisLabel: { color: tickColor, fontSize: 11 },
      },
      yAxis: {
        type: 'value',
        min: 0,
        max: 100,
        interval: 25,
        splitLine: { lineStyle: { color: gridColor, width: 1 } },
        axisLabel: { color: tickColor, fontSize: 11, formatter: '{value}%' },
      },
      series: [
        {
          type: 'line',
          smooth: 0.3,
          symbol: 'circle',
          symbolSize: 7,
          lineStyle: {
            width: 2.5,
            color: {
              type: 'linear',
              x: 0,
              y: 0,
              x2: 1,
              y2: 0,
              colorStops: accuracyGradientStops,
            },
          },
          areaStyle: {
            opacity: isDark ? 0.2 : 0.22,
            color: {
              type: 'linear',
              x: 0,
              y: 0,
              x2: 1,
              y2: 0,
              colorStops: accuracyGradientStops,
            },
          },
          data: practiceChartData.map((item) => {
            const color = interpolateAccuracyColor(Number(item.accuracy || 0), isDark);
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
      accuracyGradientStops,
      axisLineColor,
      gridColor,
      isDark,
      practiceChartData,
      tickColor,
      tooltipBg,
      tooltipBorder,
      tooltipExtraCss,
      tooltipText,
    ],
  );

  // 2. 题型分布环形图
  const pieOption = useMemo<EChartsCoreOption>(() => {
    const data =
      chartData.length > 0
        ? chartData.map((entry) => ({
            name: entry.name,
            value: entry.value,
            itemStyle: {
              color: pieColors[TYPE_ORDER.indexOf(entry.type) % pieColors.length],
              borderColor: pieStroke,
              borderWidth: 2,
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
              extraCssText: tooltipExtraCss,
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
  }, [
    chartData,
    emptyPieFill,
    pieColors,
    pieStroke,
    tooltipBg,
    tooltipBorder,
    tooltipExtraCss,
    tooltipText,
  ]);

  // 3. FSRS 未来 14 天复习负荷预测
  const forecastTotalDue = useMemo(
    () => reviewForecast.reduce((sum, day) => sum + Number(day.dueCount || 0), 0),
    [reviewForecast],
  );

  const forecastOption = useMemo<EChartsCoreOption>(
    () => ({
      animation: false,
      grid: { top: 16, right: 14, bottom: 26, left: 36 },
      tooltip: {
        trigger: 'axis',
        axisPointer: { type: 'shadow' },
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        extraCssText: tooltipExtraCss,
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
        axisLine: { lineStyle: { color: axisLineColor } },
        axisTick: { show: false },
        axisLabel: { color: tickColor, fontSize: 10 },
      },
      yAxis: {
        type: 'value',
        splitNumber: 3,
        minInterval: 1,
        splitLine: { lineStyle: { color: gridColor, width: 1 } },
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
    [
      axisLineColor,
      gridColor,
      isDark,
      reviewForecast,
      tickColor,
      tooltipBg,
      tooltipBorder,
      tooltipExtraCss,
      tooltipText,
    ],
  );

  // 4. 学习活跃度热力图（默认近 90 天；若近 90 天为空但一年内有真实历史记录，自动定位到最近活跃半年窗口）
  const activeHeatmapItems = useMemo(
    () =>
      activityHeatmap
        .filter((item) => Number(item.attemptCount || 0) > 0)
        .slice()
        .sort((a, b) => a.date.localeCompare(b.date)),
    [activityHeatmap],
  );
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

  const heatmapOption = useMemo<EChartsCoreOption>(() => {
    const maxVal = Math.max(
      4,
      ...visibleHeatmapItems.map((item) => Number(item.attemptCount || 0)),
    );
    const emptyCellColor = isDark ? '#1f2329' : '#f1f5f9';
    return {
      animation: false,
      tooltip: {
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        extraCssText: tooltipExtraCss,
        formatter: (params: unknown) => {
          const val = (params as { value?: [string, number] })?.value;
          if (!val) return '';
          const match = visibleHeatmapItems.find((item) => item.date === val[0]);
          const rate =
            match && match.attemptCount > 0
              ? ` · 正确率 ${Math.round((match.correctCount / match.attemptCount) * 100)}%`
              : '';
          return `<div><strong>${val[0]}</strong><br/>作答：<b>${val[1]}</b> 题${rate}</div>`;
        },
      },
      visualMap: {
        show: false,
        min: 0,
        max: maxVal,
        inRange: {
          color: isDark
            ? [emptyCellColor, '#14532d', '#15803d', '#22c55e', '#4ade80']
            : [emptyCellColor, '#bbf7d0', '#4ade80', '#16a34a', '#15803d'],
        },
      },
      calendar: {
        top: 26,
        left: 28,
        right: 16,
        bottom: 10,
        cellSize: ['auto', 16],
        range: effectiveHeatmapRange,
        itemStyle: {
          color: emptyCellColor,
          borderWidth: 3,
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
          data: visibleHeatmapItems.map((item) => [item.date, item.attemptCount]),
        },
      ],
    };
  }, [
    effectiveHeatmapRange,
    isDark,
    tickColor,
    tooltipBg,
    tooltipBorder,
    tooltipExtraCss,
    tooltipText,
    visibleHeatmapItems,
  ]);

  // 5. 各题库题量、错题与平均正确率双轴对比图
  const bankComparisonOption = useMemo<EChartsCoreOption>(
    () => ({
      animation: false,
      grid: { top: 34, right: 44, bottom: 28, left: 40 },
      legend: {
        top: 0,
        right: 0,
        itemWidth: 10,
        itemHeight: 10,
        textStyle: { color: tickColor, fontSize: 11 },
      },
      tooltip: {
        trigger: 'axis',
        axisPointer: { type: 'shadow' },
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        extraCssText: tooltipExtraCss,
        formatter: (params: unknown) => {
          const list = Array.isArray(params) ? params : [params];
          const first = list[0] as { dataIndex?: number } | undefined;
          const item =
            typeof first?.dataIndex === 'number' ? bankAnalyticsList[first.dataIndex] : undefined;
          if (!item) return '';
          const accText = item.avgAccuracy !== null ? `${item.avgAccuracy}%` : '暂未练习';
          const selectedTag = item.id === selectedBankId ? ' · 当前已联动' : ' · 点击查看趋势';
          return `<div><strong>${item.name}</strong><span style="opacity:.65;font-size:11px">${selectedTag}</span><br/>总题数：<b>${item.questionCount}</b> 题<br/>待复错题：<b>${item.wrongCount}</b> 题<br/>平均正确率：<b>${accText}</b></div>`;
        },
      },
      xAxis: {
        type: 'category',
        data: bankAnalyticsList.map((b) => truncateLabel(b.name, 6)),
        axisLine: { lineStyle: { color: axisLineColor } },
        axisTick: { show: false },
        axisLabel: { color: tickColor, fontSize: 11 },
      },
      yAxis: [
        {
          type: 'value',
          splitNumber: 3,
          minInterval: 1,
          splitLine: { lineStyle: { color: gridColor, width: 1 } },
          axisLabel: { color: tickColor, fontSize: 11 },
        },
        {
          type: 'value',
          min: 0,
          max: 100,
          interval: 50,
          splitLine: { show: false },
          axisLabel: { color: tickColor, fontSize: 11, formatter: '{value}%' },
        },
      ],
      series: [
        {
          name: '总题数',
          type: 'bar',
          barMaxWidth: 22,
          itemStyle: {
            borderRadius: [4, 4, 0, 0],
            color: isDark ? '#60a5fa' : '#3b82f6',
          },
          data: bankAnalyticsList.map((b) => ({
            value: b.questionCount,
            itemStyle:
              b.id === selectedBankId
                ? {
                    borderRadius: [4, 4, 0, 0],
                    color: isDark ? '#38bdf8' : '#2563eb',
                    borderColor: isDark ? 'rgba(255, 255, 255, 0.28)' : 'rgba(30, 58, 138, 0.28)',
                    borderWidth: 1,
                  }
                : undefined,
          })),
        },
        {
          name: '待复错题',
          type: 'bar',
          barMaxWidth: 22,
          itemStyle: {
            borderRadius: [4, 4, 0, 0],
            color: isDark ? '#f87171' : '#ef4444',
          },
          data: bankAnalyticsList.map((b) => b.wrongCount),
        },
        {
          name: '平均正确率',
          type: 'line',
          yAxisIndex: 1,
          smooth: 0.25,
          symbol: 'circle',
          symbolSize: 7,
          lineStyle: { width: 2.2, color: isDark ? '#34d399' : '#059669' },
          itemStyle: { color: isDark ? '#34d399' : '#059669' },
          data: bankAnalyticsList.map((b) => b.avgAccuracy),
        },
      ],
    }),
    [
      axisLineColor,
      bankAnalyticsList,
      gridColor,
      isDark,
      selectedBankId,
      tickColor,
      tooltipBg,
      tooltipBorder,
      tooltipExtraCss,
      tooltipText,
    ],
  );

  // 6A. 近期有刷题记录的每日正误作答结构堆叠柱状图（取最近 21 个活跃日）
  const recentDailyPoints = useMemo(() => activeHeatmapItems.slice(-21), [activeHeatmapItems]);

  const dailyBreakdownOption = useMemo<EChartsCoreOption>(
    () => ({
      animation: false,
      grid: { top: 34, right: 14, bottom: 26, left: 36 },
      legend: {
        top: 0,
        right: 0,
        itemWidth: 10,
        itemHeight: 10,
        textStyle: { color: tickColor, fontSize: 11 },
      },
      tooltip: {
        trigger: 'axis',
        axisPointer: { type: 'shadow' },
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        extraCssText: tooltipExtraCss,
      },
      xAxis: {
        type: 'category',
        data: recentDailyPoints.map((d) => d.date.slice(5)),
        axisLine: { lineStyle: { color: axisLineColor } },
        axisTick: { show: false },
        axisLabel: { color: tickColor, fontSize: 10 },
      },
      yAxis: {
        type: 'value',
        splitNumber: 3,
        minInterval: 1,
        splitLine: { lineStyle: { color: gridColor, width: 1 } },
        axisLabel: { color: tickColor, fontSize: 11 },
      },
      series: [
        {
          name: '答对',
          type: 'bar',
          stack: 'attempts',
          barMaxWidth: 18,
          itemStyle: { color: isDark ? '#34d399' : '#10b981', borderRadius: [0, 0, 2, 2] },
          data: recentDailyPoints.map((d) => d.correctCount),
        },
        {
          name: '答错 / 需巩固',
          type: 'bar',
          stack: 'attempts',
          barMaxWidth: 18,
          itemStyle: { color: isDark ? '#fb7185' : '#f43f5e', borderRadius: [4, 4, 0, 0] },
          data: recentDailyPoints.map((d) => Math.max(0, d.attemptCount - d.correctCount)),
        },
      ],
    }),
    [
      axisLineColor,
      gridColor,
      isDark,
      recentDailyPoints,
      tickColor,
      tooltipBg,
      tooltipBorder,
      tooltipExtraCss,
      tooltipText,
    ],
  );

  // 6B. BKT 知识点掌握度雷达图
  const radarOption = useMemo<EChartsCoreOption>(() => {
    const items = knowledgeMastery.slice(0, 8);
    return {
      animation: false,
      tooltip: {
        backgroundColor: tooltipBg,
        borderColor: tooltipBorder,
        textStyle: { color: tooltipText, fontSize: 12 },
        extraCssText: tooltipExtraCss,
        formatter: () => {
          const rows = items
            .map((kp) => {
              const pct = Math.round((kp.pMastered ?? 0.2) * 100);
              const detail =
                kp.evidenceCount > 0
                  ? `<b>${pct}%</b>（${kp.evidenceCount}次 · ${kp.questionCount}题）`
                  : `<span style="opacity:.65">未练习（${kp.questionCount}题）</span>`;
              return `<div style="display:flex;justify-content:space-between;gap:12px"><span>${escapeHtml(kp.name)}</span><span>${detail}</span></div>`;
            })
            .join('');
          return `<div><div style="font-weight:600;margin-bottom:4px">知识点掌握度（BKT）</div>${rows}</div>`;
        },
      },
      radar: {
        radius: '68%',
        indicator: items.map((kp) => ({
          name:
            kp.evidenceCount > 0 ? truncateLabel(kp.name, 7) : `${truncateLabel(kp.name, 5)}·未练`,
          max: 100,
        })),
        axisName: { color: tickColor, fontSize: 11 },
        splitLine: { lineStyle: { color: gridColor } },
        axisLine: { lineStyle: { color: gridColor } },
        splitArea: { areaStyle: { color: ['transparent'] } },
      },
      series: [
        {
          type: 'radar',
          data: [
            {
              name: '知识点掌握度 (%)',
              value: items.map((kp) => Math.round((kp.pMastered ?? 0.2) * 100)),
              areaStyle: {
                color: isDark ? 'rgba(56, 189, 248, 0.24)' : 'rgba(37, 99, 235, 0.18)',
              },
              lineStyle: { color: isDark ? '#38bdf8' : '#2563eb', width: 2 },
              itemStyle: { color: isDark ? '#38bdf8' : '#2563eb' },
            },
          ],
        },
      ],
    };
  }, [
    gridColor,
    isDark,
    knowledgeMastery,
    tickColor,
    tooltipBg,
    tooltipBorder,
    tooltipExtraCss,
    tooltipText,
  ]);

  const summarySubtitle = `${todayText} · 多维学习数据分析看板`;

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
    <div className="space-y-4">
      <PageHeader
        title="数据看板"
        subtitle={summarySubtitle}
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <ActionButton size="sm" icon={Play} onClick={() => void navigate({ to: '/practice' })}>
              开始刷题
            </ActionButton>
            <ActionButton
              size="sm"
              variant="secondary"
              icon={BookOpenCheck}
              onClick={() => void navigate({ to: '/wrong-book' })}
            >
              错题复习{totalWrongCount > 0 ? ` (${formatNumber(totalWrongCount)})` : ''}
            </ActionButton>
          </div>
        }
      />

      {/* 低存在感紧凑摘要条：避免顶部卡片喧宾夺主，把视觉重心留给下方多维图表 */}
      <div className="grid grid-cols-2 divide-y divide-gray-200/70 overflow-hidden rounded-xl border border-gray-200/80 bg-white/80 dark:divide-[#262626] dark:border-[#292929] dark:bg-[#161616] md:grid-cols-4 md:divide-x md:divide-y-0">
        {compactMetrics.map((item) => {
          const Icon = item.icon;
          return (
            <button
              key={item.label}
              type="button"
              onClick={item.onClick}
              className="group flex items-center justify-between gap-3 px-4 py-2.5 text-left transition-colors hover:bg-gray-50/90 dark:hover:bg-[#1d1d1d]"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 text-[11px] font-medium text-gray-500 dark:text-gray-400">
                  <Icon size={13} className="shrink-0 opacity-75" />
                  <span>{item.label}</span>
                </div>
                <div className="mt-0.5 flex items-baseline gap-2">
                  <span className="text-lg font-semibold tracking-tight tabular-nums text-gray-900 dark:text-gray-100">
                    {item.value}
                  </span>
                  <span className="truncate text-[11px] text-gray-400 dark:text-gray-500">
                    {item.meta}
                  </span>
                </div>
              </div>
            </button>
          );
        })}
      </div>

      {/* 全宽 12 栏多维图表主画布：第一排促刷题行动 -> 第二排全局上位对比与正误 -> 第三排单题库下钻与题型盘点 */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* 第一排左：FSRS 未来 14 天复习负荷预测（最强刷题驱动） */}
        <ChartCard
          className="lg:col-span-6"
          title="FSRS 未来 14 天复习预测"
          icon={Calendar}
          action={
            <div className="flex items-center gap-2.5 text-xs">
              <span className="font-medium text-gray-500 dark:text-gray-400">
                14 天共{' '}
                <strong className="font-semibold tabular-nums text-gray-900 dark:text-gray-100">
                  {formatNumber(forecastTotalDue)}
                </strong>{' '}
                题
              </span>
              <button
                type="button"
                onClick={() => void navigate({ to: '/wrong-book' })}
                className="rounded-md bg-gray-900 px-2.5 py-1 text-[11px] font-medium text-white transition-opacity hover:opacity-90 dark:bg-gray-100 dark:text-gray-900"
              >
                去复习
              </button>
            </div>
          }
        >
          {reviewForecast.length === 0 ? (
            <div className="flex h-[200px] items-center justify-center text-xs text-gray-400">
              暂无 FSRS 排期数据，完成刷题或错题复习后自动生成
            </div>
          ) : (
            <EChartsCanvas
              option={forecastOption}
              height={200}
              ariaLabel="FSRS 未来14天复习负荷预测柱状图"
            />
          )}
        </ChartCard>

        {/* 第一排右：学习活跃度热力图（连续打卡激励 + 历史活跃窗口自动回溯） */}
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

        {/* 第二排左：各题库题量与正确率对比（上位总览：点击任意题库可联动下方单题库趋势） */}
        <ChartCard
          className="lg:col-span-7"
          title="各题库题量与正确率对比"
          icon={BarChart3}
          action={
            <span className="text-xs text-gray-400 dark:text-gray-500">
              {bankAnalyticsList.length > 0
                ? `共 ${bankAnalyticsList.length} 个题库 · 点击柱条查看趋势`
                : ''}
            </span>
          }
        >
          {bankAnalyticsList.length === 0 ? (
            <div className="flex h-[220px] items-center justify-center text-xs text-gray-400">
              创建题库后自动呈现跨题库题量、错题与正确率对比
            </div>
          ) : (
            <EChartsCanvas
              option={bankComparisonOption}
              height={220}
              ariaLabel="各题库题量、错题与平均正确率双轴对比图"
              onElementClick={(idx) => {
                const target = bankAnalyticsList[idx];
                if (target) {
                  setIsBankManuallySelected(true);
                  setSelectedBankId(target.id);
                }
              }}
            />
          )}
        </ChartCard>

        {/* 第二排右：近期每日作答正误结构 / 知识点 BKT 掌握度 */}
        <ChartCard
          className="lg:col-span-5"
          title={
            resolvedInsightMode === 'mastery' ? '知识点掌握度（BKT 模型）' : '近期每日作答正误结构'
          }
          icon={Radar}
          action={
            <div className="flex flex-wrap items-center justify-end gap-1.5">
              {resolvedInsightMode === 'mastery' && banks.length > 0 && (
                <>
                  <SelectInput
                    value={selectedKnowledgeBankId ?? ''}
                    onChange={(e) =>
                      setSelectedKnowledgeBankId(e.target.value ? Number(e.target.value) : null)
                    }
                    aria-label="筛选知识点掌握度题库"
                    className="h-7 min-h-7 w-28 px-2.5 text-[11px] sm:w-32"
                  >
                    <option value="">全部题库</option>
                    {banks.map((bank) => (
                      <option key={bank.id} value={bank.id}>
                        {bank.name}
                      </option>
                    ))}
                  </SelectInput>
                  <button
                    type="button"
                    onClick={() => setKnowledgeDialogOpen(true)}
                    className="inline-flex h-7 items-center gap-1 rounded-md border border-gray-200/80 bg-white px-2 text-[11px] font-medium text-gray-600 transition-colors hover:bg-gray-50 hover:text-gray-900 dark:border-[#2e2e2e] dark:bg-[#1a1a1a] dark:text-gray-300 dark:hover:bg-[#242424] dark:hover:text-gray-100"
                    data-testid="bkt-manage-btn"
                  >
                    <SlidersHorizontal size={12} />
                    调整
                  </button>
                </>
              )}
              <div className="inline-flex rounded-lg border border-gray-200/80 bg-gray-100/70 p-0.5 text-[11px] dark:border-[#2a2a2a] dark:bg-[#1f1f1f]">
                <button
                  type="button"
                  onClick={() => setInsightTab('daily')}
                  className={cn(
                    'rounded-md px-2 py-0.5 font-medium transition-colors',
                    resolvedInsightMode === 'daily'
                      ? 'bg-white text-gray-900 shadow-xs dark:bg-[#2c2c2c] dark:text-gray-100'
                      : 'text-gray-500 hover:text-gray-800 dark:text-gray-400 dark:hover:text-gray-200',
                  )}
                >
                  正误分布
                </button>
                <button
                  type="button"
                  onClick={() => setInsightTab('mastery')}
                  className={cn(
                    'rounded-md px-2 py-0.5 font-medium transition-colors',
                    resolvedInsightMode === 'mastery'
                      ? 'bg-white text-gray-900 shadow-xs dark:bg-[#2c2c2c] dark:text-gray-100'
                      : 'text-gray-500 hover:text-gray-800 dark:text-gray-400 dark:hover:text-gray-200',
                  )}
                >
                  BKT 掌握度
                </button>
              </div>
            </div>
          }
        >
          {resolvedInsightMode === 'mastery' ? (
            knowledgeMastery.length >= 3 ? (
              <EChartsCanvas option={radarOption} height={220} ariaLabel="知识点掌握度雷达图" />
            ) : knowledgeMastery.length > 0 ? (
              <div className="flex h-[220px] flex-col justify-center space-y-3">
                {knowledgeMastery.map((kp) => {
                  const pct = Math.round((kp.pMastered ?? 0.2) * 100);
                  const practiced = kp.evidenceCount > 0;
                  return (
                    <div key={kp.kpId} className="space-y-1">
                      <div className="flex items-center justify-between text-xs">
                        <span className="font-medium text-gray-800 dark:text-gray-200">
                          {kp.name}
                        </span>
                        <span className="tabular-nums text-gray-500 dark:text-gray-400">
                          {practiced
                            ? `掌握度 ${pct}% · ${kp.evidenceCount} 次作答`
                            : `未练习 · ${kp.questionCount} 题`}
                        </span>
                      </div>
                      <div className="h-2 w-full overflow-hidden rounded-full bg-gray-200 dark:bg-[#292929]">
                        <div
                          className={cn(
                            'h-full rounded-full transition-all',
                            practiced ? 'bg-blue-500' : 'bg-gray-300 dark:bg-gray-600',
                          )}
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="flex h-[220px] flex-col items-center justify-center gap-2 text-center text-xs text-gray-400">
                <span>暂无知识点数据，导入题目后将自动归纳</span>
                {banks.length > 0 && (
                  <button
                    type="button"
                    onClick={() => setKnowledgeDialogOpen(true)}
                    className="rounded-md border border-gray-200/80 px-2.5 py-1 text-[11px] font-medium text-gray-600 transition-colors hover:bg-gray-50 hover:text-gray-900 dark:border-[#2e2e2e] dark:text-gray-300 dark:hover:bg-[#242424]"
                  >
                    打开知识点调整
                  </button>
                )}
              </div>
            )
          ) : recentDailyPoints.length === 0 ? (
            <div className="flex h-[220px] items-center justify-center text-xs text-gray-400">
              完成练习或 FSRS 复习后，自动统计每日答对与答错构成
            </div>
          ) : (
            <EChartsCanvas
              option={dailyBreakdownOption}
              height={220}
              ariaLabel="近期每日作答正误结构堆叠柱状图"
            />
          )}
        </ChartCard>

        {/* 第三排左：单题库练习正确率趋势（下位下钻明细，与上方题库对比联动） */}
        <ChartCard
          className="lg:col-span-7"
          title="单库正确率趋势"
          icon={DuotoneTrendUp}
          action={
            <div className="flex flex-wrap items-center justify-end gap-2">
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
                className="h-8 min-h-8 w-40 text-xs sm:w-48"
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

        {/* 第三排右：题型分布（静态题库构成盘点） */}
        <ChartCard
          className="lg:col-span-5"
          title="题型分布"
          icon={DuotoneChartPieSlice}
          action={
            <SelectInput
              value={selectedTypeBankId || ''}
              onChange={(e) =>
                setSelectedTypeBankId(e.target.value ? Number(e.target.value) : null)
              }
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
                          style={{ backgroundColor: pieColors[index] }}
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
      </div>
      <Suspense fallback={null}>
        {knowledgeDialogOpen && (
          <KnowledgeManageDialog
            open={knowledgeDialogOpen}
            onClose={() => setKnowledgeDialogOpen(false)}
            banks={banks}
            initialBankId={selectedKnowledgeBankId ?? selectedBankId}
            onChanged={() => void refetchMastery()}
          />
        )}
      </Suspense>
    </div>
  );
};

export default Dashboard;
