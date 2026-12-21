import { lazy, Suspense, useMemo, useState } from 'react';
import { useNavigate } from '@tanstack/react-router';
import {
  BarChart3,
  BookOpenCheck,
  Calendar,
  Loader2,
  Play,
  Radar,
  RefreshCw,
  SlidersHorizontal,
} from 'lucide-react';
import {
  DuotoneBookBookmark,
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
import EChartsCanvas from '../features/dashboard/components/EChartsCanvas';
import ActivityHeatmapCard from '../features/dashboard/components/ActivityHeatmapCard';
import TypeDistributionCard from '../features/dashboard/components/TypeDistributionCard';
import { formatNumber, useDashboard } from '../features/dashboard/hooks/useDashboard';
import {
  buildAccuracyOption,
  buildBankComparisonOption,
  buildDailyBreakdownOption,
  buildForecastOption,
  buildKnowledgeRadarOption,
  formatIsoDate,
  getChartThemeTokens,
  truncateLabel,
} from '../features/dashboard/utils/chartOptions';
import { cn } from '../lib/utils';

const KnowledgeManageDialog = lazy(
  () => import('../entities/knowledge/components/KnowledgeManageDialog'),
);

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

  const chartTokens = useMemo(() => getChartThemeTokens(isDark), [isDark]);

  // 1. 练习正确率趋势
  const accuracyOption = useMemo(
    () => buildAccuracyOption(practiceChartData, chartTokens),
    [chartTokens, practiceChartData],
  );

  // 2. FSRS 未来 14 天复习负荷预测
  const forecastTotalDue = useMemo(
    () => reviewForecast.reduce((sum, day) => sum + Number(day.dueCount || 0), 0),
    [reviewForecast],
  );

  const forecastOption = useMemo(
    () => buildForecastOption(reviewForecast, chartTokens),
    [chartTokens, reviewForecast],
  );

  // 4. 学习活跃度数据（交由 ActivityHeatmapCard 计算窗口、连续天数与热力图）
  const activeHeatmapItems = useMemo(
    () =>
      activityHeatmap
        .filter((item) => Number(item.attemptCount || 0) > 0)
        .slice()
        .sort((a, b) => a.date.localeCompare(b.date)),
    [activityHeatmap],
  );

  // 5. 各题库题量、错题与平均正确率双轴对比图
  const bankComparisonOption = useMemo(
    () => buildBankComparisonOption(bankAnalyticsList, selectedBankId, chartTokens),
    [bankAnalyticsList, chartTokens, selectedBankId],
  );

  // 6A. 近期有刷题记录的每日正误作答结构堆叠柱状图（取最近 21 个活跃日）
  const recentDailyPoints = useMemo(() => activeHeatmapItems.slice(-21), [activeHeatmapItems]);

  const dailyBreakdownOption = useMemo(
    () => buildDailyBreakdownOption(recentDailyPoints, chartTokens),
    [chartTokens, recentDailyPoints],
  );

  // 6B. BKT 知识点掌握度雷达图
  const radarOption = useMemo(
    () => buildKnowledgeRadarOption(knowledgeMastery, chartTokens),
    [chartTokens, knowledgeMastery],
  );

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
        <ActivityHeatmapCard
          activeHeatmapItems={activeHeatmapItems}
          recent90Range={recent90Range}
          chartTokens={chartTokens}
        />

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
        <TypeDistributionCard
          banks={banks}
          selectedTypeBankId={selectedTypeBankId}
          onSelectTypeBankId={setSelectedTypeBankId}
          typeDistribution={typeDistribution}
          totalQuestions={dashboardStats.totalQuestions}
          chartTokens={chartTokens}
        />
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
