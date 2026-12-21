import type { EChartsCoreOption } from 'echarts/core';
import type { DailyActivityPoint, FsrsForecastDay, KnowledgeMastery } from '../../../api';
import type { QuestionTypeId } from '../../../lib/questionTypes';
import {
  buildAccuracyHorizontalStops,
  interpolateAccuracyColor,
} from '../../../lib/semanticColors';
import { TYPE_COLORS, TYPE_COLORS_DARK, TYPE_ORDER } from '../hooks/useDashboard';

export function formatIsoDate(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function prevIsoDate(iso: string): string {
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

export function subtractIsoDays(iso: string, days: number): string {
  let cursor = iso;
  for (let i = 0; i < days; i += 1) {
    cursor = prevIsoDate(cursor);
  }
  return cursor;
}

export function truncateLabel(text: string, maxLen = 7): string {
  return text.length > maxLen ? `${text.slice(0, maxLen)}…` : text;
}

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export interface ChartThemeTokens {
  isDark: boolean;
  gridColor: string;
  axisLineColor: string;
  tickColor: string;
  tooltipBg: string;
  tooltipBorder: string;
  tooltipText: string;
  tooltipExtraCss: string;
  pieStroke: string;
  emptyPieFill: string;
  pieColors: readonly string[];
}

export function getChartThemeTokens(isDark: boolean): ChartThemeTokens {
  return {
    isDark,
    gridColor: isDark ? 'rgba(255, 255, 255, 0.06)' : 'rgba(0, 0, 0, 0.06)',
    axisLineColor: isDark ? 'rgba(255, 255, 255, 0.1)' : 'rgba(0, 0, 0, 0.1)',
    tickColor: isDark ? '#8e8e93' : '#737373',
    tooltipBg: isDark ? '#1f1f1f' : '#ffffff',
    tooltipBorder: isDark ? '#333333' : '#e5e7eb',
    tooltipText: isDark ? '#f3f4f6' : '#111827',
    tooltipExtraCss: isDark
      ? 'box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45); border-radius: 10px;'
      : 'box-shadow: 0 8px 24px rgba(0, 0, 0, 0.08); border-radius: 10px;',
    pieStroke: isDark ? '#161616' : '#ffffff',
    emptyPieFill: isDark ? '#242424' : '#E5E5E5',
    pieColors: isDark ? TYPE_COLORS_DARK : TYPE_COLORS,
  };
}

export interface PracticeChartDatum {
  date: string;
  fullDate?: string;
  time?: string;
  accuracy: number;
  correctCount: number;
  totalQuestions: number;
}

export interface TypePieDatum {
  name: string;
  value: number;
  type: QuestionTypeId;
}

export interface BankAnalyticsDatum {
  id: number;
  name: string;
  questionCount: number;
  wrongCount: number;
  avgAccuracy: number | null;
}

export function buildAccuracyOption(
  practiceChartData: readonly PracticeChartDatum[],
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const { isDark } = tokens;
  const values = practiceChartData.map((item) => Number(item.accuracy || 0));
  const accuracyGradientStops = buildAccuracyHorizontalStops(values, isDark).map((stop) => ({
    offset: Math.max(0, Math.min(1, Number.parseFloat(stop.offset) / 100)),
    color: stop.color,
  }));

  return {
    animation: false,
    grid: { top: 16, right: 16, bottom: 26, left: 42 },
    tooltip: {
      trigger: 'axis',
      backgroundColor: tokens.tooltipBg,
      borderColor: tokens.tooltipBorder,
      textStyle: { color: tokens.tooltipText, fontSize: 12 },
      extraCssText: tokens.tooltipExtraCss,
      formatter: (params: unknown) => {
        const list = Array.isArray(params) ? params : [params];
        const first = list[0] as { dataIndex?: number } | undefined;
        const item =
          typeof first?.dataIndex === 'number' ? practiceChartData[first.dataIndex] : undefined;
        if (!item) return '';
        return `<div><strong>${item.fullDate || item.date}</strong> ${item.time ?? ''}<br/>正确率：<b>${item.accuracy}%</b>（${item.correctCount}/${item.totalQuestions}）</div>`;
      },
    },
    xAxis: {
      type: 'category',
      boundaryGap: false,
      data: practiceChartData.map((item) => item.date),
      axisLine: { lineStyle: { color: tokens.axisLineColor } },
      axisTick: { show: false },
      axisLabel: { color: tokens.tickColor, fontSize: 11 },
    },
    yAxis: {
      type: 'value',
      min: 0,
      max: 100,
      interval: 25,
      splitLine: { lineStyle: { color: tokens.gridColor, width: 1 } },
      axisLabel: { color: tokens.tickColor, fontSize: 11, formatter: '{value}%' },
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
  };
}

export function buildTypePieOption(
  chartData: readonly TypePieDatum[],
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const data =
    chartData.length > 0
      ? chartData.map((entry) => ({
          name: entry.name,
          value: entry.value,
          itemStyle: {
            color: tokens.pieColors[TYPE_ORDER.indexOf(entry.type) % tokens.pieColors.length],
            borderColor: tokens.pieStroke,
            borderWidth: 2,
          },
        }))
      : [{ name: '暂无数据', value: 1, itemStyle: { color: tokens.emptyPieFill, borderWidth: 0 } }];

  return {
    animation: false,
    tooltip:
      chartData.length > 0
        ? {
            trigger: 'item',
            backgroundColor: tokens.tooltipBg,
            borderColor: tokens.tooltipBorder,
            textStyle: { color: tokens.tooltipText, fontSize: 12 },
            extraCssText: tokens.tooltipExtraCss,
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
}

export function buildForecastOption(
  reviewForecast: readonly FsrsForecastDay[],
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const { isDark } = tokens;
  return {
    animation: false,
    grid: { top: 16, right: 14, bottom: 26, left: 36 },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'shadow' },
      backgroundColor: tokens.tooltipBg,
      borderColor: tokens.tooltipBorder,
      textStyle: { color: tokens.tooltipText, fontSize: 12 },
      extraCssText: tokens.tooltipExtraCss,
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
      axisLine: { lineStyle: { color: tokens.axisLineColor } },
      axisTick: { show: false },
      axisLabel: { color: tokens.tickColor, fontSize: 10 },
    },
    yAxis: {
      type: 'value',
      splitNumber: 3,
      minInterval: 1,
      splitLine: { lineStyle: { color: tokens.gridColor, width: 1 } },
      axisLabel: { color: tokens.tickColor, fontSize: 11 },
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
  };
}

export function buildHeatmapOption(
  visibleHeatmapItems: readonly DailyActivityPoint[],
  effectiveHeatmapRange: [string, string],
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const { isDark } = tokens;
  const maxVal = Math.max(4, ...visibleHeatmapItems.map((item) => Number(item.attemptCount || 0)));
  const emptyCellColor = isDark ? '#1f2329' : '#f1f5f9';
  return {
    animation: false,
    tooltip: {
      backgroundColor: tokens.tooltipBg,
      borderColor: tokens.tooltipBorder,
      textStyle: { color: tokens.tooltipText, fontSize: 12 },
      extraCssText: tokens.tooltipExtraCss,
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
      monthLabel: { color: tokens.tickColor, fontSize: 10 },
      dayLabel: { color: tokens.tickColor, fontSize: 10, nameMap: 'ZH' },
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
}

export function buildBankComparisonOption(
  bankAnalyticsList: readonly BankAnalyticsDatum[],
  selectedBankId: number | null,
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const { isDark } = tokens;
  return {
    animation: false,
    grid: { top: 34, right: 44, bottom: 28, left: 40 },
    legend: {
      top: 0,
      right: 0,
      itemWidth: 10,
      itemHeight: 10,
      textStyle: { color: tokens.tickColor, fontSize: 11 },
    },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'shadow' },
      backgroundColor: tokens.tooltipBg,
      borderColor: tokens.tooltipBorder,
      textStyle: { color: tokens.tooltipText, fontSize: 12 },
      extraCssText: tokens.tooltipExtraCss,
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
      axisLine: { lineStyle: { color: tokens.axisLineColor } },
      axisTick: { show: false },
      axisLabel: { color: tokens.tickColor, fontSize: 11 },
    },
    yAxis: [
      {
        type: 'value',
        splitNumber: 3,
        minInterval: 1,
        splitLine: { lineStyle: { color: tokens.gridColor, width: 1 } },
        axisLabel: { color: tokens.tickColor, fontSize: 11 },
      },
      {
        type: 'value',
        min: 0,
        max: 100,
        interval: 50,
        splitLine: { show: false },
        axisLabel: { color: tokens.tickColor, fontSize: 11, formatter: '{value}%' },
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
  };
}

export function buildDailyBreakdownOption(
  recentDailyPoints: readonly DailyActivityPoint[],
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const { isDark } = tokens;
  return {
    animation: false,
    grid: { top: 34, right: 14, bottom: 26, left: 36 },
    legend: {
      top: 0,
      right: 0,
      itemWidth: 10,
      itemHeight: 10,
      textStyle: { color: tokens.tickColor, fontSize: 11 },
    },
    tooltip: {
      trigger: 'axis',
      axisPointer: { type: 'shadow' },
      backgroundColor: tokens.tooltipBg,
      borderColor: tokens.tooltipBorder,
      textStyle: { color: tokens.tooltipText, fontSize: 12 },
      extraCssText: tokens.tooltipExtraCss,
    },
    xAxis: {
      type: 'category',
      data: recentDailyPoints.map((d) => d.date.slice(5)),
      axisLine: { lineStyle: { color: tokens.axisLineColor } },
      axisTick: { show: false },
      axisLabel: { color: tokens.tickColor, fontSize: 10 },
    },
    yAxis: {
      type: 'value',
      splitNumber: 3,
      minInterval: 1,
      splitLine: { lineStyle: { color: tokens.gridColor, width: 1 } },
      axisLabel: { color: tokens.tickColor, fontSize: 11 },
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
  };
}

export function buildKnowledgeRadarOption(
  knowledgeMastery: readonly KnowledgeMastery[],
  tokens: ChartThemeTokens,
): EChartsCoreOption {
  const { isDark } = tokens;
  const items = knowledgeMastery.slice(0, 8);
  return {
    animation: false,
    tooltip: {
      backgroundColor: tokens.tooltipBg,
      borderColor: tokens.tooltipBorder,
      textStyle: { color: tokens.tooltipText, fontSize: 12 },
      extraCssText: tokens.tooltipExtraCss,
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
      axisName: { color: tokens.tickColor, fontSize: 11 },
      splitLine: { lineStyle: { color: tokens.gridColor } },
      axisLine: { lineStyle: { color: tokens.gridColor } },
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
}
