import { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api, { type KnowledgeMastery } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import { syncBankKnowledgeInBackground } from '../autoClassify';

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

export interface UseKnowledgeManagerOptions {
  open: boolean;
  banks: ReadonlyArray<{ id: number; name: string; questionCount?: number | null }>;
  initialBankId?: number | null;
  onChanged?: () => void;
}

export function useKnowledgeManager({
  open,
  banks,
  initialBankId = null,
  onChanged,
}: UseKnowledgeManagerOptions) {
  const qc = useQueryClient();
  const [manualBankId, setManualBankId] = useState<number | null>(null);
  const [newName, setNewName] = useState('');
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editingName, setEditingName] = useState('');
  const [mergingId, setMergingId] = useState<number | null>(null);
  const [mergeTargetId, setMergeTargetId] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [rebuilding, setRebuilding] = useState(false);

  const selectedBankId = useMemo(() => {
    const candidate = manualBankId ?? initialBankId ?? banks[0]?.id ?? null;
    if (candidate !== null && banks.some((b) => b.id === candidate)) {
      return candidate;
    }
    return banks[0]?.id ?? null;
  }, [banks, initialBankId, manualBankId]);

  const {
    data: masteryList = [],
    isLoading: loadingList,
    refetch: refetchList,
  } = useQuery({
    queryKey: queryKeys.dashboard.knowledgeMastery(selectedBankId),
    queryFn: () =>
      selectedBankId !== null ? api.knowledge.getMastery(selectedBankId) : Promise.resolve([]),
    enabled: open && selectedBankId !== null,
  });

  const { data: overview, refetch: refetchOverview } = useQuery({
    queryKey: queryKeys.knowledge.overview(selectedBankId ?? 0),
    queryFn: () => api.knowledge.getBankOverview(selectedBankId as number),
    enabled: open && selectedBankId !== null,
  });

  const { data: autoAiEnabled = true, refetch: refetchAutoAi } = useQuery({
    queryKey: queryKeys.settings.autoKnowledgeAiEnabled(),
    queryFn: () => api.settings.getAutoKnowledgeAiEnabled(),
    enabled: open,
  });

  const refreshAll = async () => {
    await Promise.all([
      qc.invalidateQueries({ queryKey: queryKeys.knowledge.all() }),
      qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() }),
      refetchList(),
      refetchOverview(),
    ]);
    onChanged?.();
  };

  const handleBankChange = (nextId: number) => {
    setManualBankId(nextId);
    setEditingId(null);
    setMergingId(null);
    setMergeTargetId(null);
  };

  const handleCreate = async () => {
    if (selectedBankId === null) return;
    const trimmed = newName.trim();
    if (!trimmed) {
      toast.warning('请输入知识点名称');
      return;
    }
    setBusy(true);
    try {
      await api.knowledge.create(selectedBankId, trimmed);
      setNewName('');
      await refreshAll();
      toast.success(`已添加知识点「${trimmed}」`);
    } catch (err) {
      toast.error(errorMessage(err, '创建知识点失败'));
    } finally {
      setBusy(false);
    }
  };

  const handleStartRename = (kp: KnowledgeMastery) => {
    setMergingId(null);
    setEditingId(kp.kpId);
    setEditingName(kp.name);
  };

  const handleConfirmRename = async (kpId: number) => {
    const trimmed = editingName.trim();
    if (!trimmed) {
      toast.warning('知识点名称不能为空');
      return;
    }
    setBusy(true);
    try {
      await api.knowledge.rename(kpId, trimmed);
      setEditingId(null);
      await refreshAll();
      toast.success('知识点名称已更新（已标记为手动保护）');
    } catch (err) {
      toast.error(errorMessage(err, '重命名失败'));
    } finally {
      setBusy(false);
    }
  };

  const handleStartMerge = (kp: KnowledgeMastery) => {
    setEditingId(null);
    if (mergingId === kp.kpId) {
      setMergingId(null);
      setMergeTargetId(null);
      return;
    }
    const fallbackTarget = masteryList.find((item) => item.kpId !== kp.kpId)?.kpId ?? null;
    setMergingId(kp.kpId);
    setMergeTargetId(fallbackTarget);
  };

  const handleConfirmMerge = async (sourceKp: KnowledgeMastery) => {
    if (!mergeTargetId || mergeTargetId === sourceKp.kpId) return;
    const targetName =
      masteryList.find((item) => item.kpId === mergeTargetId)?.name ?? '目标知识点';
    setBusy(true);
    try {
      await api.knowledge.merge(sourceKp.kpId, mergeTargetId);
      setMergingId(null);
      setMergeTargetId(null);
      await refreshAll();
      toast.success(`已将「${sourceKp.name}」合并至「${targetName}」`);
    } catch (err) {
      toast.error(errorMessage(err, '合并知识点失败'));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (kp: KnowledgeMastery) => {
    setBusy(true);
    try {
      await api.knowledge.delete(kp.kpId);
      if (editingId === kp.kpId) setEditingId(null);
      if (mergingId === kp.kpId) setMergingId(null);
      await refreshAll();
      toast.success(`已删除知识点「${kp.name}」`);
    } catch (err) {
      toast.error(errorMessage(err, '删除知识点失败'));
    } finally {
      setBusy(false);
    }
  };

  const handleRebuildAuto = async () => {
    if (selectedBankId === null) return;
    setRebuilding(true);
    try {
      const res = await syncBankKnowledgeInBackground(selectedBankId, { forceRebuild: true });
      await refreshAll();
      if (!res) {
        toast.info('当前题库暂无可归纳的题目');
        return;
      }
      const modeLabel = res.mode === 'auto_ai' ? 'AI 智能归纳' : '本地离线聚类';
      const protectedHint =
        res.skippedManualQuestions > 0 ? `，已保留 ${res.skippedManualQuestions} 条手动归属` : '';
      toast.success(
        `${modeLabel}完成：覆盖 ${res.linkedQuestions} 题（新增 ${res.createdPoints} 个知识点${protectedHint}）`,
      );
    } catch (err) {
      toast.error(errorMessage(err, '重新自动归纳失败'));
    } finally {
      setRebuilding(false);
    }
  };

  const handleToggleAutoAi = async (checked: boolean) => {
    setBusy(true);
    try {
      await api.settings.setAutoKnowledgeAiEnabled(checked);
      await Promise.all([
        qc.invalidateQueries({ queryKey: queryKeys.settings.autoKnowledgeAiEnabled() }),
        refetchAutoAi(),
      ]);
      toast.success(
        checked ? '已开启后台 AI 自动归纳知识点' : '已关闭后台 AI 自动归纳，将默认使用本地离线聚类',
      );
    } catch (err) {
      toast.error(errorMessage(err, '保存设置失败'));
    } finally {
      setBusy(false);
    }
  };

  return {
    selectedBankId,
    newName,
    setNewName,
    editingId,
    setEditingId,
    editingName,
    setEditingName,
    mergingId,
    setMergingId,
    mergeTargetId,
    setMergeTargetId,
    busy,
    rebuilding,
    masteryList,
    loadingList,
    overview,
    autoAiEnabled,
    refreshAll,
    handleBankChange,
    handleCreate,
    handleStartRename,
    handleConfirmRename,
    handleStartMerge,
    handleConfirmMerge,
    handleDelete,
    handleRebuildAuto,
    handleToggleAutoAi,
  };
}
