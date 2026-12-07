import { useContext } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  CartesianGrid,
  Cell,
  Line,
  LineChart,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { CalendarDays, Clock, Loader2, RefreshCw } from 'lucide-react';
import {
  DuotoneChartPieSlice,
  DuotoneClockCounterClockwise,
  DuotoneTrendUp,
} from '../components/MinimalIcons';
import { motion } from 'framer-motion';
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
    practiceChartData,
    refetchAll,
  } = useDashboard();

  const stats = [
    {
      title: '总题目数',
      value: formatNumber(dashboardStats.totalQuestions),
      iconIndex: 0,
      tone: 'blue',
      trend:
        dashboardStats.todayQuestions > 0
          ? { label: '今日新增', value: `+${formatNumber(dashboardStats.todayQuestions)}` }
          : { label: `共 ${banks.length} 个题库` },
      onClick: () => navigate('/question-preview'),
    },
    {
      title: '今日新增',
      value: formatNumber(dashboardStats.todayQuestions),
      iconIndex: 1,
      tone: 'green',
      trend: { label: '进入录入' },
      onClick: () => navigate('/ai-import'),
    },
    {
      title: '本周新增',
      value: formatNumber(dashboardStats.weekQuestions),
      iconIndex: 2,
      tone: 'orange',
      trend: { label: '近 7 日入库' },
      onClick: () => navigate('/question-preview'),
    },
    {
      title: '练习次数',
      value: formatNumber(totalPracticeCount),
      iconIndex: 3,
      tone: 'purple',
      trend: { label: '开始刷题' },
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

  const gridColor = isDark ? '#27272A' : '#E4E4E7';
  const tickColor = isDark ? '#A1A1AA' : '#71717A';
  const cursorColor = isDark ? '#52525B' : '#D4D4D8';
  const lineStroke = isDark ? '#F4F4F5' : '#18181B';
  const dotFill = isDark ? '#161619' : '#FFFFFF';
  const pieStroke = isDark ? '#161619' : '#FFFFFF';
  const emptyPieFill = isDark ? '#27272A' : '#E4E4E7';
  const pieColors = isDark ? TYPE_COLORS_DARK : TYPE_COLORS;

  const todayText = new Date()
    .toLocaleDateString('zh-CN', {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    })
    .replace(/\//g, '-');

  if (loading) {
    return (
      <SurfaceCard className="flex min-h-[360px] items-center justify-center" padding="p-8">
        <Loader2 className="size-8 animate-spin text-primary" />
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
    <div className="space-y-6">
      <PageHeader
        title="数据看板"
        subtitle="欢迎回来，查看今日题库概览"
        actions={
          <div className="inline-flex h-9 items-center gap-2 rounded-control border border-gray-200 bg-white px-3.5 text-xs font-medium text-gray-600 dark:border-gray-800 dark:bg-[#161619] dark:text-gray-300">
            <CalendarDays
              size={15}
              strokeWidth={1.7}
              className="text-gray-500 dark:text-gray-400"
            />
            <span>{todayText}</span>
          </div>
        }
      />

      <div className="grid grid-cols-1 gap-5 sm:grid-cols-2 2xl:grid-cols-4">
        {stats.map((stat, index) => (
          <motion.div
            key={stat.title}
            initial={{ opacity: 0, y: 14 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: index * 0.04 }}
          >
            <StatCard {...stat} />
          </motion.div>
        ))}
      </div>

      <div className="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_360px]">
        <div className="space-y-6">
          <ChartCard
            title="练习正确率趋势"
            icon={DuotoneTrendUp}
            action={
              <SelectInput
                value={selectedBankId || ''}
                onChange={(e) => {
                  setIsBankManuallySelected(true);
                  setSelectedBankId(Number(e.target.value) || null);
                }}
                className="h-10 min-h-10 w-48"
              >
                {trendBanks.length === 0 && <option value="">暂无题库</option>}
                {trendBanks.map((bank) => (
                  <option key={bank.id} value={bank.id}>
                    {bank.name}
                  </option>
                ))}
              </SelectInput>
            }
          >
            {loadingRecords ? (
              <div className="flex h-[300px] items-center justify-center">
                <Loader2 className="size-7 animate-spin text-primary" />
              </div>
            ) : !selectedBankId ? (
              <EmptyState
                icon={DuotoneTrendUp}
                title="暂无可展示的题库"
                description="请先创建题库并完成练习，这里会展示正确率变化趋势。"
                className="min-h-[300px] bg-gray-50/70 dark:bg-gray-800/30"
              />
            ) : practiceChartData.length === 0 ? (
              <EmptyState
                icon={DuotoneTrendUp}
                title="暂无练习记录"
                description="完成一次练习后，这里会展示正确率变化趋势。"
                className="min-h-[300px] bg-gray-50/70 dark:bg-gray-800/30"
              />
            ) : (
              <div className="h-[300px] min-w-0">
                <ResponsiveContainer width="100%" height="100%">
                  <LineChart
                    data={practiceChartData}
                    margin={{ top: 10, right: 18, left: 2, bottom: 0 }}
                  >
                    <CartesianGrid stroke={gridColor} strokeDasharray="4 4" vertical={false} />
                    <XAxis
                      dataKey="date"
                      tick={{ fontSize: 12, fill: tickColor }}
                      axisLine={{ stroke: gridColor }}
                      tickLine={false}
                    />
                    <YAxis
                      domain={[0, 100]}
                      ticks={[0, 25, 50, 75, 100]}
                      tick={{ fontSize: 12, fill: tickColor }}
                      axisLine={false}
                      tickLine={false}
                      tickFormatter={(v) => `${v}%`}
                      width={44}
                    />
                    <Tooltip
                      cursor={{ stroke: cursorColor, strokeWidth: 1 }}
                      content={<AccuracyTooltip />}
                    />
                    <Line
                      type="monotone"
                      dataKey="accuracy"
                      stroke={lineStroke}
                      strokeWidth={2.2}
                      dot={{ r: 3.5, fill: dotFill, stroke: lineStroke, strokeWidth: 2 }}
                      activeDot={{ r: 5.5, fill: lineStroke, stroke: dotFill, strokeWidth: 2.5 }}
                    />
                  </LineChart>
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
                className="h-10 min-h-10 w-48"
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
            <div className="grid items-center gap-8 lg:grid-cols-[280px_minmax(0,1fr)]">
              <div className="relative h-[260px] min-w-0">
                <ResponsiveContainer width="100%" height="100%">
                  <PieChart>
                    <Pie
                      data={displayChartData}
                      cx="50%"
                      cy="50%"
                      innerRadius={72}
                      outerRadius={104}
                      paddingAngle={chartData.length > 1 ? 3 : 0}
                      dataKey="value"
                      stroke={pieStroke}
                      strokeWidth={3}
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
                  <p className="text-sm font-semibold text-gray-400">
                    {selectedTypeBankId ? '题库题数' : '总题数'}
                  </p>
                  <p className="mt-1 text-3xl font-extrabold text-gray-900 dark:text-white">
                    {formatNumber(
                      selectedTypeBankId ? currentTotalQuestions : dashboardStats.totalQuestions,
                    )}
                  </p>
                </div>
              </div>

              <div className="grid gap-3 sm:grid-cols-2">
                {TYPE_ORDER.map((type, index) => {
                  const found = typeDistribution.find((item) => item.type === type);
                  const count = found ? found.count : 0;
                  const total = selectedTypeBankId
                    ? currentTotalQuestions
                    : dashboardStats.totalQuestions;
                  const percentage = total > 0 ? ((count / total) * 100).toFixed(1) : '0.0';

                  return (
                    <div
                      key={type}
                      className="flex items-center gap-3 rounded-2xl border border-gray-100 bg-gray-50/70 p-3 dark:border-gray-700/80 dark:bg-gray-800/80"
                    >
                      <span
                        className="size-2.5 shrink-0 rounded-full"
                        style={{ backgroundColor: pieColors[index] }}
                      />
                      <div className="min-w-0 flex-1">
                        <p className="text-sm font-semibold text-gray-600 dark:text-gray-300">
                          {TYPE_LABELS[type as keyof typeof TYPE_LABELS]}
                        </p>
                        <div className="mt-1 flex items-baseline gap-2">
                          <span className="text-lg font-extrabold text-gray-900 dark:text-white">
                            {count}
                          </span>
                          <span className="text-xs text-gray-400">({percentage}%)</span>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </ChartCard>
        </div>

        <SurfaceCard className="flex max-h-[680px] min-h-[420px] flex-col" padding="p-5">
          <div className="mb-4 flex items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <DuotoneClockCounterClockwise
                size={18}
                className="shrink-0 text-gray-700 dark:text-gray-300"
              />
              <h2 className="text-sm font-semibold text-gray-900 dark:text-gray-100">最近操作</h2>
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
          <div className="min-h-0 flex-1 overflow-y-auto pr-1">
            <TimelineLog
              logs={operationLogs as Parameters<typeof TimelineLog>[0]['logs']}
              formatTime={formatOperationTime}
            />
          </div>
          <div className="mt-4 rounded-control border border-gray-200/80 bg-gray-50 px-3.5 py-2.5 text-xs text-gray-600 dark:border-gray-800 dark:bg-gray-800/60 dark:text-gray-300">
            <div className="flex items-center gap-2 font-medium text-gray-700 dark:text-gray-200">
              <Clock size={14} strokeWidth={1.7} />
              已显示最新 {operationLogs.length} 条记录
            </div>
          </div>
        </SurfaceCard>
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
