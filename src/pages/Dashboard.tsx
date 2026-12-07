import { useContext } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  Area,
  AreaChart,
  CartesianGrid,
  Cell,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { BookOpenCheck, ChevronRight, Loader2, Play, Plus, RefreshCw, Wand2 } from 'lucide-react';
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
import { cn } from '../lib/utils';
import {
  buildAccuracyHorizontalStops,
  buildAccuracyStrokeStops,
  getAccuracyChartColor,
  getAccuracyTextClass,
} from '../lib/semanticColors';
import { AccuracyTooltip, PieTooltip } from '../features/dashboard/components/ChartTooltips';
import {
  TYPE_ORDER,
  TYPE_COLORS,
  TYPE_COLORS_DARK,
  formatOperationTime,
  formatNumber,
  useDashboard,
} from '../features/dashboard/hooks/useDashboard';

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
    refetchAll,
  } = useDashboard();

  const todayText = new Date()
    .toLocaleDateString('zh-CN', {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    })
    .replace(/\//g, '-');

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
      onClick: () => navigate('/question-preview'),
    },
    {
      title: '待复习错题',
      value: formatNumber(totalWrongCount),
      icon: DuotoneBookBookmark,
      trend: {
        label: totalWrongCount > 0 ? `分布于 ${wrongBankCount} 个题库` : '暂无错题，继续保持',
      },
      onClick: () => navigate('/wrong-book'),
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
      onClick: () => navigate('/practice'),
    },
    {
      title: '平均正确率',
      value: overallAvgAccuracy !== null ? `${overallAvgAccuracy}%` : '—',
      valueClassName:
        overallAvgAccuracy !== null ? getAccuracyTextClass(overallAvgAccuracy) : undefined,
      icon: DuotoneTrendUp,
      trend: {
        label: latestPracticedBankName ? `最近：${latestPracticedBankName}` : '完成首轮练习后统计',
      },
      onClick: () => navigate('/practice'),
    },
  ];

  const chartData = TYPE_ORDER.map((type) => {
    const found = typeDistribution.find((item) => item.type === type);
    return {
      name: TYPE_LABELS[type as keyof typeof TYPE_LABELS],
      value: found ? found.count : 0,
      type,
    };
  }).filter((item) => item.value > 0);

  const displayChartData =
    chartData.length > 0 ? chartData : [{ name: '暂无数据', value: 1, type: 'empty' }];
  const currentTotalQuestions = typeDistribution.reduce((sum, item) => sum + item.count, 0);
  const distributionTotal = selectedTypeBankId
    ? currentTotalQuestions
    : dashboardStats.totalQuestions;

  const gridColor = isDark ? '#292929' : '#E5E5E5';
  const tickColor = isDark ? '#A3A3A3' : '#737373';
  const cursorColor = isDark ? '#525252' : '#D4D4D4';
  const dotFill = isDark ? '#161616' : '#FFFFFF';
  const pieStroke = isDark ? '#1C1C1C' : '#FAFAFA';
  const emptyPieFill = isDark ? '#292929' : '#E5E5E5';
  const pieColors = isDark ? TYPE_COLORS_DARK : TYPE_COLORS;

  const accuracyValues = practiceChartData.map((item) => Number(item.accuracy || 0));
  const minAccuracy = accuracyValues.length > 0 ? Math.min(...accuracyValues) : 0;
  const maxAccuracy = accuracyValues.length > 0 ? Math.max(...accuracyValues) : 0;
  const isFlatAccuracyLine = maxAccuracy - minAccuracy < 0.5;
  const latestAccuracy = accuracyValues.length > 0 ? accuracyValues[accuracyValues.length - 1] : 0;
  const latestAccuracyColor = getAccuracyChartColor(latestAccuracy, isDark);
  const accuracyStrokeStops = buildAccuracyStrokeStops(accuracyValues, isDark);
  const accuracyAreaStops = buildAccuracyHorizontalStops(accuracyValues, isDark);

  const renderAccuracyDot = (props: {
    cx?: number;
    cy?: number;
    index?: number;
    payload?: { accuracy?: number };
  }) => {
    const { cx, cy, index, payload } = props;
    if (typeof cx !== 'number' || typeof cy !== 'number') {
      return <g key={`dot-empty-${index ?? 0}`} />;
    }
    const color = getAccuracyChartColor(Number(payload?.accuracy ?? 0), isDark);
    return (
      <circle
        key={`dot-${index ?? cx}`}
        cx={cx}
        cy={cy}
        r={3.5}
        fill={dotFill}
        stroke={color}
        strokeWidth={2}
      />
    );
  };

  const renderAccuracyActiveDot = (props: {
    cx?: number;
    cy?: number;
    index?: number;
    payload?: { accuracy?: number };
  }) => {
    const { cx, cy, index, payload } = props;
    if (typeof cx !== 'number' || typeof cy !== 'number') {
      return <g key={`active-dot-empty-${index ?? 0}`} />;
    }
    const color = getAccuracyChartColor(Number(payload?.accuracy ?? 0), isDark);
    return (
      <circle
        key={`active-dot-${index ?? cx}`}
        cx={cx}
        cy={cy}
        r={5}
        fill={color}
        stroke={dotFill}
        strokeWidth={2}
      />
    );
  };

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
            <ActionButton icon={Play} onClick={() => navigate('/practice')}>
              开始刷题
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={BookOpenCheck}
              onClick={() => navigate('/wrong-book')}
            >
              错题复习{totalWrongCount > 0 ? ` (${formatNumber(totalWrongCount)})` : ''}
            </ActionButton>
            <ActionButton variant="secondary" icon={Wand2} onClick={() => navigate('/ai-import')}>
              AI 录题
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
                      <strong
                        className={cn(
                          'font-semibold',
                          getAccuracyTextClass(selectedBankSummary.latest),
                        )}
                      >
                        {selectedBankSummary.latest}%
                      </strong>
                    </span>
                    <span className="text-gray-300 dark:text-gray-700">|</span>
                    <span>
                      均值{' '}
                      <strong
                        className={cn(
                          'font-semibold',
                          getAccuracyTextClass(selectedBankSummary.avg),
                        )}
                      >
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
                  <ActionButton size="sm" icon={Play} onClick={() => navigate('/practice')}>
                    立即开始练习
                  </ActionButton>
                }
                className="min-h-[210px] bg-white/70 dark:bg-[#161616]"
              />
            ) : (
              <div className="h-[210px] min-w-0">
                <ResponsiveContainer width="100%" height="100%">
                  <AreaChart
                    data={practiceChartData}
                    margin={{ top: 10, right: 14, left: -4, bottom: 0 }}
                  >
                    <defs>
                      <linearGradient id="accuracyLineStroke" x1="0" y1="0" x2="0" y2="1">
                        {accuracyStrokeStops.map((stop, idx) => (
                          <stop
                            key={`stroke-stop-${idx}-${stop.offset}`}
                            offset={stop.offset}
                            stopColor={stop.color}
                          />
                        ))}
                      </linearGradient>
                      <linearGradient id="accuracyAreaColor" x1="0" y1="0" x2="1" y2="0">
                        {accuracyAreaStops.map((stop, idx) => (
                          <stop
                            key={`area-color-stop-${idx}-${stop.offset}`}
                            offset={stop.offset}
                            stopColor={stop.color}
                          />
                        ))}
                      </linearGradient>
                      <linearGradient id="accuracyAreaFadeGrad" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#FFFFFF" stopOpacity={isDark ? 0.3 : 0.24} />
                        <stop offset="55%" stopColor="#FFFFFF" stopOpacity={isDark ? 0.16 : 0.12} />
                        <stop offset="100%" stopColor="#FFFFFF" stopOpacity={0} />
                      </linearGradient>
                      <mask
                        id="accuracyAreaFadeMask"
                        x="0"
                        y="0"
                        width="1"
                        height="1"
                        maskUnits="objectBoundingBox"
                        maskContentUnits="objectBoundingBox"
                      >
                        <rect x="0" y="0" width="1" height="1" fill="url(#accuracyAreaFadeGrad)" />
                      </mask>
                      <pattern
                        id="accuracyAreaFill"
                        x="0"
                        y="0"
                        width="1"
                        height="1"
                        patternUnits="objectBoundingBox"
                        patternContentUnits="objectBoundingBox"
                      >
                        <rect
                          x="0"
                          y="0"
                          width="1"
                          height="1"
                          fill="url(#accuracyAreaColor)"
                          mask="url(#accuracyAreaFadeMask)"
                        />
                      </pattern>
                    </defs>
                    <CartesianGrid stroke={gridColor} strokeDasharray="3 3" vertical={false} />
                    <XAxis
                      dataKey="date"
                      tick={{ fontSize: 11, fill: tickColor }}
                      axisLine={{ stroke: gridColor }}
                      tickLine={false}
                      dy={4}
                    />
                    <YAxis
                      domain={[0, 100]}
                      ticks={[0, 25, 50, 75, 100]}
                      tick={{ fontSize: 11, fill: tickColor }}
                      axisLine={false}
                      tickLine={false}
                      tickFormatter={(v) => `${v}%`}
                      width={42}
                    />
                    <Tooltip
                      cursor={{ stroke: cursorColor, strokeWidth: 1, strokeDasharray: '3 3' }}
                      content={<AccuracyTooltip />}
                    />
                    <Area
                      type="monotone"
                      dataKey="accuracy"
                      stroke={isFlatAccuracyLine ? latestAccuracyColor : 'url(#accuracyLineStroke)'}
                      strokeWidth={2.25}
                      fill="url(#accuracyAreaFill)"
                      fillOpacity={1}
                      isAnimationActive={false}
                      dot={renderAccuracyDot}
                      activeDot={renderAccuracyActiveDot}
                    />
                  </AreaChart>
                </ResponsiveContainer>
              </div>
            )}
          </ChartCard>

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
                <ResponsiveContainer width="100%" height="100%">
                  <PieChart>
                    <Pie
                      data={displayChartData}
                      cx="50%"
                      cy="50%"
                      innerRadius={54}
                      outerRadius={76}
                      paddingAngle={chartData.length > 1 ? 2.5 : 0}
                      dataKey="value"
                      stroke={pieStroke}
                      strokeWidth={2.5}
                      isAnimationActive={false}
                    >
                      {displayChartData.map((entry, index) => (
                        <Cell
                          key={`cell-${entry.type}-${index}`}
                          fill={
                            chartData.length > 0
                              ? pieColors[TYPE_ORDER.indexOf(entry.type) % pieColors.length]
                              : emptyPieFill
                          }
                        />
                      ))}
                    </Pie>
                    {chartData.length > 0 && <Tooltip content={<PieTooltip />} />}
                  </PieChart>
                </ResponsiveContainer>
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
                onClick={() => navigate('/question-preview')}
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
                  onClick={() => navigate('/question-preview')}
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
                    onClick={() => navigate(`/question-preview?bankId=${bank.id}`)}
                    className="group flex w-full items-center gap-3 rounded-xl border border-gray-200/85 bg-white px-3 py-2.5 text-left transition-colors hover:border-gray-300 hover:bg-gray-50/70 dark:border-[#292929] dark:bg-[#161616] dark:hover:border-[#3d3d3d] dark:hover:bg-[#202020]"
                  >
                    <span className="flex size-8 shrink-0 items-center justify-center rounded-lg border border-gray-200/80 bg-surface text-gray-700 dark:border-[#292929] dark:bg-[#1c1c1c] dark:text-gray-300">
                      <BankGlyphIcon bankId={bank.id} size={16} />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-xs font-semibold text-gray-900 dark:text-gray-100">
                        {bank.name}
                      </p>
                      <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-gray-500 dark:text-gray-400">
                        <span>{formatNumber(bank.questionCount)} 题</span>
                        <span>·</span>
                        <span>
                          {bank.avgAccuracy !== null ? (
                            <>
                              均分{' '}
                              <span
                                className={cn(
                                  'font-medium',
                                  getAccuracyTextClass(bank.avgAccuracy),
                                )}
                              >
                                {bank.avgAccuracy}%
                              </span>
                            </>
                          ) : (
                            '待练习'
                          )}
                        </span>
                        {bank.wrongCount > 0 && (
                          <>
                            <span>·</span>
                            <span className="font-medium text-danger dark:text-red-400">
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
