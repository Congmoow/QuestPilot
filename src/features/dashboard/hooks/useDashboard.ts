import { useEffect, useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { getDashboardStats, getOperationLogs, getTypeDistribution } from '../../../api';
import api from '../../../api';
import { useQuestionBanks } from '../../../contexts/QuestionBankContext';
import { queryKeys } from '../../../api/queryKeys';

export const TYPE_ORDER = ['single', 'multiple', 'boolean', 'fill', 'short'];
export const TYPE_COLORS = ['#18181B', '#52525B', '#71717A', '#A1A1AA', '#D4D4D8'];
export const TYPE_COLORS_DARK = ['#F4F4F5', '#D4D4D8', '#A1A1AA', '#71717A', '#52525B'];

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
  const [selectedBankId, setSelectedBankId] = useState<number | null>(null);
  const [isBankManuallySelected, setIsBankManuallySelected] = useState(false);
  const [selectedTypeBankId, setSelectedTypeBankId] = useState<number | null>(null);

  const {
    data: dashboardStats,
    isLoading: loadingStats,
    error: statsError,
    refetch: refetchStats,
  } = useQuery({
    queryKey: queryKeys.dashboard.stats(),
    queryFn: getDashboardStats,
  });

  const { data: operationLogs = [], refetch: refetchLogs } = useQuery({
    queryKey: queryKeys.dashboard.operationLogs(10),
    queryFn: () => getOperationLogs(10),
  });

  const [allLogsOpen, setAllLogsOpen] = useState(false);
  const { data: allOperationLogs = [], isFetching: loadingAllLogs } = useQuery({
    queryKey: queryKeys.dashboard.operationLogs(50),
    queryFn: () => getOperationLogs(50),
    enabled: allLogsOpen,
  });

  const { data: practiceStatsRaw = [], refetch: refetchPracticeStats } = useQuery({
    queryKey: queryKeys.dashboard.practiceStats(),
    queryFn: () =>
      api.practice.getAllStats().catch((e: unknown) => {
        console.error('加载练习统计失败:', e);
        return [];
      }),
  });

  const { data: practiceRecordsRaw = [], isFetching: loadingRecords } = useQuery({
    queryKey: queryKeys.dashboard.practiceRecords(selectedBankId),
    queryFn: async () => {
      if (!selectedBankId) return [];
      const records = await api.practice.getRecords(selectedBankId, 10);
      return (records as unknown[]).slice().reverse();
    },
    enabled: selectedBankId !== null,
  });

  const { data: typeDistributionRaw = [], refetch: refetchTypeDist } = useQuery({
    queryKey: queryKeys.dashboard.typeDistribution(selectedTypeBankId),
    queryFn: () => getTypeDistribution(selectedTypeBankId),
  });

  const refetchAll = async () => {
    await Promise.all([refetchStats(), refetchLogs(), refetchPracticeStats(), refetchTypeDist()]);
  };

  const loading = loadingStats;
  const error = statsError instanceof Error ? statsError.message : null;
  const practiceStats = practiceStatsRaw;
  const practiceRecords = practiceRecordsRaw;
  const typeDistribution = typeDistributionRaw as Array<{ type: string; count: number }>;
  const stats = dashboardStats ?? {
    totalQuestions: 0,
    todayQuestions: 0,
    weekQuestions: 0,
    typeDistribution: [],
  };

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

  useEffect(() => {
    if (isBankManuallySelected) return;
    if (latestPracticedBankId) {
      if (selectedBankId !== latestPracticedBankId) setSelectedBankId(latestPracticedBankId);
      return;
    }
    if (!selectedBankId && trendBanks.length > 0) setSelectedBankId(trendBanks[0].id);
  }, [isBankManuallySelected, latestPracticedBankId, selectedBankId, trendBanks]);

  const totalPracticeCount = useMemo(
    () =>
      (practiceStats as Array<{ practiceCount?: unknown }>).reduce(
        (sum, item) => sum + Number(item.practiceCount || 0),
        0,
      ),
    [practiceStats],
  );

  const practiceChartData = (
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
        ? createdAt.toLocaleDateString('zh-CN', { year: 'numeric', month: 'long', day: 'numeric' })
        : '',
      time: createdAt
        ? createdAt.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
        : '',
      totalQuestions: record.total || 0,
      correctCount: record.correct || 0,
      index: index + 1,
    };
  });

  return {
    banks,
    loading,
    error,
    dashboardStats: stats,
    operationLogs,
    allLogsOpen,
    setAllLogsOpen,
    allOperationLogs,
    loadingAllLogs,
    selectedBankId,
    setSelectedBankId,
    isBankManuallySelected,
    setIsBankManuallySelected,
    loadingRecords,
    trendBanks,
    selectedTypeBankId,
    setSelectedTypeBankId,
    typeDistribution: typeDistribution as Array<{ type: string; count: number }>,
    totalPracticeCount,
    practiceChartData,
    refetchAll,
  };
};
