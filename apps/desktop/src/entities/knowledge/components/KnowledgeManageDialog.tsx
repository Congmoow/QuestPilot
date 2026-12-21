import { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, GitMerge, Loader2, Pencil, Plus, Sparkles, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import api, { type KnowledgeMastery } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import Dialog from '../../../components/Dialog';
import { ActionButton, SelectInput, TextInput } from '../../../components/ui';
import { cn } from '../../../lib/utils';
import { syncBankKnowledgeInBackground } from '../autoClassify';

export interface KnowledgeManageDialogProps {
  open: boolean;
  onClose: () => void;
  banks: ReadonlyArray<{ id: number; name: string; questionCount?: number | null }>;
  initialBankId?: number | null;
  onChanged?: () => void;
}

const SOURCE_META: Record<string, { label: string; className: string }> = {
  manual: {
    label: '手动',
    className:
      'border-gray-300/80 bg-gray-100 text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-200',
  },
  auto_ai: {
    label: 'AI 自动',
    className:
      'border-blue-200/80 bg-blue-50 text-blue-700 dark:border-blue-900/60 dark:bg-blue-950/40 dark:text-blue-300',
  },
  auto_local: {
    label: '本地聚类',
    className:
      'border-amber-200/80 bg-amber-50 text-amber-700 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300',
  },
};

function getSourceBadge(source?: string) {
  return SOURCE_META[source ?? 'manual'] ?? SOURCE_META.manual;
}

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

const KnowledgeManageDialog = ({
  open,
  onClose,
  banks,
  initialBankId = null,
  onChanged,
}: KnowledgeManageDialogProps) => {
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

  return (
    <Dialog open={open} onClose={onClose} title="调整知识点分类" size="lg">
      <div className="space-y-4">
        {/* 顶部题库切换 + 自动归纳操作栏 */}
        <div className="flex flex-col gap-3 rounded-xl border border-gray-200/80 bg-gray-50/70 p-3.5 dark:border-[#2a2a2a] dark:bg-[#1b1b1b] sm:flex-row sm:items-center sm:justify-between">
          <div className="flex min-w-0 flex-1 items-center gap-2.5">
            {banks.length > 0 ? (
              <SelectInput
                value={selectedBankId ?? ''}
                onChange={(e) => handleBankChange(Number(e.target.value))}
                aria-label="选择管理知识点的题库"
                className="h-8 min-h-8 w-44 text-xs sm:w-52"
                disabled={busy || rebuilding}
              >
                {banks.map((bank) => (
                  <option key={bank.id} value={bank.id}>
                    {bank.name}
                  </option>
                ))}
              </SelectInput>
            ) : (
              <span className="text-xs text-gray-500">暂无可用题库</span>
            )}
            {overview && (
              <span className="truncate text-xs text-gray-500 dark:text-gray-400">
                已归类{' '}
                <strong className="font-semibold tabular-nums text-gray-900 dark:text-gray-100">
                  {overview.linkedQuestions}/{overview.totalQuestions}
                </strong>{' '}
                题
              </span>
            )}
          </div>
          <ActionButton
            size="sm"
            variant="secondary"
            icon={Sparkles}
            loading={rebuilding}
            disabled={
              selectedBankId === null || busy || rebuilding || (overview?.totalQuestions ?? 0) === 0
            }
            onClick={() => void handleRebuildAuto()}
            data-testid="kp-rebuild-btn"
          >
            {rebuilding ? '归纳中...' : '重新自动归纳'}
          </ActionButton>
        </div>

        {/* 新增手动知识点 */}
        <div className="flex items-center gap-2">
          <TextInput
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void handleCreate();
              }
            }}
            placeholder="新建知识点名称（手动创建与重命名不会被后台归纳覆盖）"
            className="h-9 text-xs"
            disabled={selectedBankId === null || busy || rebuilding}
            data-testid="kp-create-input"
          />
          <ActionButton
            size="sm"
            icon={Plus}
            disabled={selectedBankId === null || busy || rebuilding || !newName.trim()}
            onClick={() => void handleCreate()}
            className="h-9 shrink-0"
            data-testid="kp-create-btn"
          >
            添加
          </ActionButton>
        </div>

        {/* 知识点列表 */}
        <div className="max-h-[340px] space-y-2 overflow-y-auto pr-1">
          {loadingList ? (
            <div className="flex h-36 items-center justify-center text-xs text-gray-400">
              <Loader2 className="mr-2 size-4 animate-spin" />
              正在加载知识点...
            </div>
          ) : masteryList.length === 0 ? (
            <div className="flex h-36 flex-col items-center justify-center rounded-xl border border-dashed border-gray-200 px-4 text-center text-xs text-gray-400 dark:border-[#2a2a2a]">
              <p>当前题库暂无知识点</p>
              <p className="mt-1 text-[11px] opacity-80">
                导入题目后系统会自动归纳；也可以手动添加或点击右上角「重新自动归纳」
              </p>
            </div>
          ) : (
            masteryList.map((kp) => {
              const badge = getSourceBadge(kp.source);
              const pct = Math.round((kp.pMastered ?? 0.2) * 100);
              const isEditing = editingId === kp.kpId;
              const isMerging = mergingId === kp.kpId;

              return (
                <div
                  key={kp.kpId}
                  className="rounded-xl border border-gray-200/80 bg-white px-3.5 py-2.5 transition-colors dark:border-[#292929] dark:bg-[#1a1a1a]"
                  data-testid={`kp-row-${kp.kpId}`}
                >
                  <div className="flex items-center justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      {isEditing ? (
                        <div className="flex items-center gap-1.5">
                          <TextInput
                            value={editingName}
                            onChange={(e) => setEditingName(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') {
                                e.preventDefault();
                                void handleConfirmRename(kp.kpId);
                              } else if (e.key === 'Escape') {
                                setEditingId(null);
                              }
                            }}
                            autoFocus
                            className="h-8 px-2.5 text-xs"
                            data-testid="kp-rename-input"
                          />
                          <button
                            type="button"
                            onClick={() => void handleConfirmRename(kp.kpId)}
                            disabled={busy}
                            aria-label="确认重命名"
                            className="inline-flex size-8 items-center justify-center rounded-lg bg-gray-900 text-white hover:opacity-90 disabled:opacity-50 dark:bg-gray-100 dark:text-gray-900"
                            data-testid="kp-rename-confirm"
                          >
                            <Check size={14} />
                          </button>
                          <button
                            type="button"
                            onClick={() => setEditingId(null)}
                            aria-label="取消重命名"
                            className="inline-flex size-8 items-center justify-center rounded-lg border border-gray-200 text-gray-500 hover:bg-gray-100 dark:border-gray-700 dark:hover:bg-gray-800"
                          >
                            <X size={14} />
                          </button>
                        </div>
                      ) : (
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate text-sm font-medium text-gray-900 dark:text-gray-100">
                            {kp.name}
                          </span>
                          <span
                            className={cn(
                              'inline-flex items-center rounded-full border px-2 py-0.5 text-[10px] font-medium',
                              badge.className,
                            )}
                          >
                            {badge.label}
                          </span>
                        </div>
                      )}

                      {!isEditing && (
                        <div className="mt-1 flex flex-wrap items-center gap-2.5 text-[11px] text-gray-500 dark:text-gray-400">
                          <span className="tabular-nums">{kp.questionCount} 道关联题</span>
                          <span>·</span>
                          {kp.evidenceCount > 0 ? (
                            <span className="tabular-nums">
                              BKT 掌握度{' '}
                              <strong className="font-semibold text-gray-800 dark:text-gray-200">
                                {pct}%
                              </strong>
                              （{kp.evidenceCount} 次作答）
                            </span>
                          ) : (
                            <span className="text-gray-400 dark:text-gray-500">未练习</span>
                          )}
                        </div>
                      )}
                    </div>

                    {!isEditing && (
                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          onClick={() => handleStartRename(kp)}
                          disabled={busy || rebuilding}
                          aria-label={`重命名 ${kp.name}`}
                          title="重命名"
                          className="inline-flex size-7 items-center justify-center rounded-lg text-gray-400 transition-colors hover:bg-gray-100 hover:text-gray-800 disabled:opacity-40 dark:hover:bg-gray-800 dark:hover:text-gray-100"
                        >
                          <Pencil size={13} />
                        </button>
                        {masteryList.length >= 2 && (
                          <button
                            type="button"
                            onClick={() => handleStartMerge(kp)}
                            disabled={busy || rebuilding}
                            aria-label={`合并 ${kp.name}`}
                            title="合并到其他知识点"
                            className={cn(
                              'inline-flex size-7 items-center justify-center rounded-lg transition-colors disabled:opacity-40',
                              isMerging
                                ? 'bg-blue-50 text-blue-600 dark:bg-blue-950/50 dark:text-blue-300'
                                : 'text-gray-400 hover:bg-gray-100 hover:text-gray-800 dark:hover:bg-gray-800 dark:hover:text-gray-100',
                            )}
                          >
                            <GitMerge size={13} />
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => void handleDelete(kp)}
                          disabled={busy || rebuilding}
                          aria-label={`删除 ${kp.name}`}
                          title="删除知识点"
                          className="inline-flex size-7 items-center justify-center rounded-lg text-gray-400 transition-colors hover:bg-red-50 hover:text-red-600 disabled:opacity-40 dark:hover:bg-red-950/30 dark:hover:text-red-400"
                        >
                          <Trash2 size={13} />
                        </button>
                      </div>
                    )}
                  </div>

                  {isMerging && (
                    <div className="mt-2.5 flex flex-wrap items-center gap-2 border-t border-gray-100 pt-2.5 dark:border-[#262626]">
                      <span className="text-[11px] text-gray-500 dark:text-gray-400">
                        将题目归并到：
                      </span>
                      <SelectInput
                        value={mergeTargetId ?? ''}
                        onChange={(e) => setMergeTargetId(Number(e.target.value) || null)}
                        aria-label="选择合并目标知识点"
                        className="h-7 min-h-7 w-44 text-xs"
                      >
                        {masteryList
                          .filter((item) => item.kpId !== kp.kpId)
                          .map((item) => (
                            <option key={item.kpId} value={item.kpId}>
                              {item.name}
                            </option>
                          ))}
                      </SelectInput>
                      <ActionButton
                        size="sm"
                        className="h-7 px-2.5 text-[11px]"
                        disabled={busy || !mergeTargetId}
                        onClick={() => void handleConfirmMerge(kp)}
                      >
                        确认合并
                      </ActionButton>
                      <ActionButton
                        size="sm"
                        variant="ghost"
                        className="h-7 px-2 text-[11px]"
                        onClick={() => setMergingId(null)}
                      >
                        取消
                      </ActionButton>
                    </div>
                  )}
                </div>
              );
            })
          )}
        </div>

        {/* 底部后台 AI 归纳开关与关闭按钮 */}
        <div className="flex flex-col gap-3 border-t border-gray-200/80 pt-3.5 dark:border-[#262626] sm:flex-row sm:items-center sm:justify-between">
          <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-gray-600 dark:text-gray-300">
            <input
              type="checkbox"
              checked={autoAiEnabled}
              disabled={busy}
              onChange={(e) => void handleToggleAutoAi(e.target.checked)}
              className="size-3.5 rounded border-gray-300 accent-gray-900 dark:accent-gray-100"
              data-testid="kp-auto-ai-toggle"
            />
            <span>后台自动使用 AI 归纳知识点（无 Key 或关闭时使用本地离线聚类）</span>
          </label>
          <ActionButton variant="secondary" size="sm" onClick={onClose}>
            完成
          </ActionButton>
        </div>
      </div>
    </Dialog>
  );
};

export default KnowledgeManageDialog;
