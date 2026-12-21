import { useEffect, useMemo, useRef, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  getActivityHeatmap,
  getDashboardStats,
  getKnowledgeMastery,
  getReviewForecast,
  getTypeDistribution,
  getWrongBookCountsByBank,
} from '../../../api';
import api from '../../../api';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import { queryKeys } from '../../../api/queryKeys';
import { TYPE_CHART_COLORS, TYPE_CHART_COLORS_DARK } from '../../../lib/semanticColors';
import { syncAllBanksKnowledgeInBackground } from '../../knowledge/autoClassify';

const EMPTY_PRACTICE_RECORDS: Array<{
  id?: unknown;
  createdAt?: unknown;
}> = [];

export const TYPE_ORDER = ['single', 'multiple', 'boolean', 'fill', 'short'];
export const TYPE_COLORS = TYPE_CHART_COLORS;
export const TYPE_COLORS_DARK = TYPE_CHART_COLORS_DARK;

const normalizeDateString = (value: unknown): string => {
  if (!value) return '';
  const s = String(value).trim();
  return s.includes('T') ? s : s.replace(' ', 'T');
};

export const parseUtcDate = (value: unknown): Date | null => {
  const s = normalizeDateString(value);
  if (!s) return null;
  const iso = /Z$|[+-]\d\d:\d\d$/.test(s) ? s : `${s}Z`;
  const d = new Date(iso);
  return Number.isFinite(d.getTime()) ? d : null;
};

const safeTime = (value: unknown): number => {
  const d = parseUtcDate(value);
  return d ? d.getTime() : 0;
};

export const formatOperationTime = (value: unknown): string => {
  const d = parseUtcDate(value);
  if (!d) return '';
  return d.toLocaleString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
};

export const formatNumber = (num: unknown): string => Number(num || 0).toLocaleString('zh-CN');

export const useDashboard = () => {
  const { banks } = useQuestionBanks();
  const [manualSelectedBankId, setSelectedBankId] = useState<number | null>(null);
  const [isBankManuallySelected, setIsBankManuallySelected] = useState(false);
  const [selectedTypeBankId, setSelectedTypeBankId] = useState<number | null>(null);
  const [selectedKnowledgeBankId, setSelectedKnowledgeBankId] = useState<number | null>(null);
  const lastAutoSyncSignatureRef = useRef('');

  const {
    data: dashboardStats,
    isLoading: loadingStats,
    error: statsError,
    refetch: refetchStats,
  } = useQuery({
    queryKey: queryKeys.dashboard.stats(),
    queryFn: getDashboardStats,
  });

  const { data: practiceStatsRaw = [], refetch: refetchPracticeStats } = useQuery({
    queryKey: queryKeys.dashboard.practiceStats(),
    queryFn: () =>
      api.practice.getAllStats().catch((e: unknown) => {
        console.error('加载练习统计失败:', e);
        return [];
      }),
  });

  const practiceStats = practiceStatsRaw;

  const practiceLastTimeByBankId = useMemo(
    () =>
      new Map(
        (practiceStats as Array<{ bankId: unknown; lastPractice?: unknown }>).map((s) => [
          Number(s.bankId),
          s && s.lastPractice ? safeTime(s.lastPractice) : 0,
        ]),
      ),
    [practiceStats],
  );

  const trendBanks = useMemo(
    () =>
      [...(banks || [])].sort((a, b) => {
        const aPractice = practiceLastTimeByBankId.get(Number(a.id)) || 0;
        const bPractice = practiceLastTimeByBankId.get(Number(b.id)) || 0;
        if (aPractice !== bPractice) return bPractice - aPractice;
        const aUpdated = (a as { updatedAt?: unknown }).updatedAt
          ? safeTime((a as { updatedAt?: unknown }).updatedAt)
          : 0;
        const bUpdated = (b as { updatedAt?: unknown }).updatedAt
          ? safeTime((b as { updatedAt?: unknown }).updatedAt)
          : 0;
        return bUpdated - aUpdated;
      }),
    [banks, practiceLastTimeByBankId],
  );

  const latestPracticedBankId = useMemo(() => {
    let latest: { bankId: number; time: number } | null = null;
    for (const s of practiceStats as Array<{ bankId: unknown; lastPractice?: unknown }>) {
      const bankId = Number(s.bankId);
      const time = s && s.lastPractice ? safeTime(s.lastPractice) : 0;
      if (!Number.isFinite(bankId) || bankId <= 0) continue;
      if (!time) continue;
      if (!latest || time > latest.time) latest = { bankId, time };
    }
    if (!latest) return null;
    return trendBanks.some((b) => Number(b.id) === latest!.bankId) ? latest.bankId : null;
  }, [practiceStats, trendBanks]);

  const selectedBankId = isBankManuallySelected
    ? manualSelectedBankId
    : (latestPracticedBankId ?? manualSelectedBankId ?? trendBanks[0]?.id ?? null);

  const { data: practiceRecordsRaw = EMPTY_PRACTICE_RECORDS, isFetching: loadingRecords } =
    useQuery({
      queryKey: queryKeys.dashboard.practiceRecords(selectedBankId),
      queryFn: async () => {
        if (!selectedBankId) return [];
        const records = await api.practice.getRecords(selectedBankId, 10);
        return (records as Array<{ id?: unknown; createdAt?: unknown }>)
          .slice()
          .sort(
            (a, b) =>
              safeTime(a.createdAt) - safeTime(b.createdAt) ||
              Number(a.id || 0) - Number(b.id || 0),
          );
      },
      enabled: selectedBankId !== null,
    });

  const { data: typeDistributionRaw = [], refetch: refetchTypeDist } = useQuery({
    queryKey: queryKeys.dashboard.typeDistribution(selectedTypeBankId),
    queryFn: () => getTypeDistribution(selectedTypeBankId),
  });

  const { data: wrongCountsRaw = [], refetch: refetchWrongCounts } = useQuery({
    queryKey: queryKeys.wrongBook.counts(),
    queryFn: () =>
      getWrongBookCountsByBank().catch((e: unknown) => {
        console.error('加载错题统计失败:', e);
        return [];
      }),
  });

  const { data: reviewForecast = [], refetch: refetchForecast } = useQuery({
    queryKey: queryKeys.dashboard.reviewForecast(null, 14),
    queryFn: () => getReviewForecast(null, 14).catch(() => []),
  });

  const { data: activityHeatmap = [], refetch: refetchHeatmap } = useQuery({
    queryKey: queryKeys.dashboard.activityHeatmap(365),
    queryFn: () => getActivityHeatmap(365).catch(() => []),
  });

  const { data: knowledgeMastery = [], refetch: refetchMastery } = useQuery({
    queryKey: queryKeys.dashboard.knowledgeMastery(selectedKnowledgeBankId),
    queryFn: () => getKnowledgeMastery(selectedKnowledgeBankId).catch(() => []),
  });

  const banksSyncSignature = useMemo(
    () => banks.map((b) => `${b.id}:${b.questionCount ?? 0}`).join('|'),
    [banks],
  );

  useEffect(() => {
    if (!banksSyncSignature || banksSyncSignature === lastAutoSyncSignatureRef.current) return;
    lastAutoSyncSignatureRef.current = banksSyncSignature;
    let cancelled = false;
    void syncAllBanksKnowledgeInBackground(banks).then((changed) => {
      if (!cancelled && changed) {
        void refetchMastery();
      }
    });
    return () => {
      cancelled = true;
    };
  }, [banks, banksSyncSignature, refetchMastery]);

  const refetchAll = async () => {
    await Promise.all([
      refetchStats(),
      refetchPracticeStats(),
      refetchTypeDist(),
      refetchWrongCounts(),
      refetchForecast(),
      refetchHeatmap(),
      refetchMastery(),
    ]);
  };

  const loading = loadingStats;
  const error = statsError instanceof Error ? statsError.message : null;
  const practiceRecords = practiceRecordsRaw;
  const typeDistribution = typeDistributionRaw as Array<{ type: string; count: number }>;
  const stats = dashboardStats ?? {
    totalQuestions: 0,
    todayQuestions: 0,
    weekQuestions: 0,
    typeDistribution: [],
  };

  const totalPracticeCount = useMemo(
    () =>
      (practiceStats as Array<{ practiceCount?: unknown }>).reduce(
        (sum, item) => sum + Number(item.practiceCount || 0),
        0,
      ),
    [practiceStats],
  );

  const practiceStatByBankId = useMemo(
    () =>
      new Map(
        (
          practiceStats as Array<{
            bankId: unknown;
            practiceCount?: unknown;
            avgAccuracy?: unknown;
            lastPractice?: unknown;
          }>
        ).map((item) => [
          Number(item.bankId),
          {
            practiceCount: Number(item.practiceCount || 0),
            avgAccuracy: Number(item.avgAccuracy || 0),
            lastPractice: item.lastPractice ? String(item.lastPractice) : null,
          },
        ]),
      ),
    [practiceStats],
  );

  const practicedBankCount = useMemo(
    () =>
      (practiceStats as Array<{ practiceCount?: unknown }>).filter(
        (item) => Number(item.practiceCount || 0) > 0,
      ).length,
    [practiceStats],
  );

  const overallAvgAccuracy = useMemo(() => {
    let weightedSum = 0;
    let countSum = 0;
    for (const item of practiceStats as Array<{
      practiceCount?: unknown;
      avgAccuracy?: unknown;
    }>) {
      const count = Number(item.practiceCount || 0);
      const accuracy = Number(item.avgAccuracy || 0);
      if (count > 0 && Number.isFinite(accuracy)) {
        weightedSum += accuracy * count;
        countSum += count;
      }
    }
    return countSum > 0 ? Math.round(weightedSum / countSum) : null;
  }, [practiceStats]);

  const wrongCountByBankId = useMemo(
    () =>
      new Map(
        (Array.isArray(wrongCountsRaw) ? wrongCountsRaw : []).map((item) => [
          Number(item.bankId),
          Number(item.count || 0),
        ]),
      ),
    [wrongCountsRaw],
  );

  const totalWrongCount = useMemo(() => {
    let sum = 0;
    wrongCountByBankId.forEach((count) => {
      if (count > 0) sum += count;
    });
    return sum;
  }, [wrongCountByBankId]);

  const wrongBankCount = useMemo(() => {
    let count = 0;
    wrongCountByBankId.forEach((val) => {
      if (val > 0) count += 1;
    });
    return count;
  }, [wrongCountByBankId]);

  const latestPracticedBankName = useMemo(() => {
    if (!latestPracticedBankId) return null;
    return banks.find((b) => Number(b.id) === latestPracticedBankId)?.name ?? null;
  }, [banks, latestPracticedBankId]);

  const bankAnalyticsList = useMemo(
    () =>
      trendBanks.slice(0, 8).map((bank) => {
        const stat = practiceStatByBankId.get(Number(bank.id));
        const wrongCount = wrongCountByBankId.get(Number(bank.id)) || 0;
        return {
          id: bank.id,
          name: bank.name,
          questionCount: Number(bank.questionCount || 0),
          wrongCount,
          practiceCount: stat?.practiceCount || 0,
          avgAccuracy: stat && stat.practiceCount > 0 ? Math.round(stat.avgAccuracy) : null,
        };
      }),
    [trendBanks, practiceStatByBankId, wrongCountByBankId],
  );

  const practiceChartData = useMemo(
    () =>
      (
        practiceRecords as Array<{
          accuracy: number;
          total?: number;
          correct?: number;
          createdAt?: unknown;
        }>
      ).map((record, index) => {
        const createdAt = parseUtcDate(record.createdAt);
        return {
          name: `第${index + 1}次`,
          accuracy: record.accuracy,
          date: createdAt
            ? createdAt.toLocaleDateString('zh-CN', { month: 'numeric', day: 'numeric' })
            : `第${index + 1}次`,
          fullDate: createdAt
            ? createdAt.toLocaleDateString('zh-CN', {
                year: 'numeric',
                month: 'long',
                day: 'numeric',
              })
            : '',
          time: createdAt
            ? createdAt.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
            : '',
          totalQuestions: record.total || 0,
          correctCount: record.correct || 0,
          index: index + 1,
        };
      }),
    [practiceRecords],
  );

  const selectedBankSummary = useMemo(() => {
    if (practiceChartData.length === 0) return null;
    const latest = practiceChartData[practiceChartData.length - 1].accuracy;
    const avg = Math.round(
      practiceChartData.reduce((sum, item) => sum + Number(item.accuracy || 0), 0) /
        practiceChartData.length,
    );
    return { latest, avg };
  }, [practiceChartData]);

  return {
    banks,
    loading,
    error,
    dashboardStats: stats,
    selectedBankId,
    setSelectedBankId,
    isBankManuallySelected,
    setIsBankManuallySelected,
    loadingRecords,
    trendBanks,
    selectedTypeBankId,
    setSelectedTypeBankId,
    selectedKnowledgeBankId,
    setSelectedKnowledgeBankId,
    typeDistribution: typeDistribution as Array<{ type: string; count: number }>,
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
  };
};
