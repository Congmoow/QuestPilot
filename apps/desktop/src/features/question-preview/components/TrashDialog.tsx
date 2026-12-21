import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Loader2, RotateCcw, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import {
  listTrashQuestions,
  restoreQuestions,
  type Question,
  type QuestionType,
} from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import Dialog from '../../../components/Dialog';
import { ActionButton, AlertBanner, EmptyState, TypeBadge } from '../../../components/ui';

const typeMap: Record<QuestionType, { label: string }> = {
  single: { label: '单选题' },
  multiple: { label: '多选题' },
  boolean: { label: '判断题' },
  fill: { label: '填空题' },
  short: { label: '简答题' },
};

type TrashDialogProps = {
  open: boolean;
  onClose: () => void;
  bankId: number;
};

export function TrashDialog({ open, onClose, bankId }: TrashDialogProps) {
  const qc = useQueryClient();
  const [restoringIds, setRestoringIds] = useState<number[]>([]);

  const {
    data: trashQuestions = [],
    isLoading,
    error,
    refetch,
  } = useQuery({
    queryKey: queryKeys.questions.trash(bankId),
    queryFn: () => listTrashQuestions(bankId),
    enabled: open && bankId > 0,
  });

  const handleRestore = async (ids: number[]) => {
    if (ids.length === 0) return;
    setRestoringIds(ids);
    try {
      const restored = await restoreQuestions(ids);
      toast.success(`已从回收站恢复 ${restored} 道题目`);
      await Promise.all([
        qc.invalidateQueries({ queryKey: queryKeys.questions.trash(bankId) }),
        qc.invalidateQueries({ queryKey: queryKeys.questions.all() }),
        qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() }),
        qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() }),
      ]);
      await refetch();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '恢复题目失败');
    } finally {
      setRestoringIds([]);
    }
  };

  const isRestoringAll = restoringIds.length > 1;

  return (
    <Dialog open={open} onClose={onClose} title="题库回收站" size="lg">
      <div className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-gray-500 dark:text-gray-400">
          <span>软删除的题目会保留其编辑修订历史，可在此一键恢复。</span>
          {trashQuestions.length > 0 && (
            <ActionButton
              size="sm"
              variant="secondary"
              icon={RotateCcw}
              loading={isRestoringAll}
              disabled={restoringIds.length > 0}
              onClick={() => void handleRestore(trashQuestions.map((q) => q.id))}
            >
              全部恢复 ({trashQuestions.length})
            </ActionButton>
          )}
        </div>

        {error && (
          <AlertBanner type="danger">
            {error instanceof Error ? error.message : '加载回收站失败'}
          </AlertBanner>
        )}

        {isLoading ? (
          <div className="flex items-center justify-center gap-2 py-12 text-sm text-gray-500 dark:text-gray-400">
            <Loader2 size={16} className="animate-spin" />
            <span>正在加载回收站...</span>
          </div>
        ) : trashQuestions.length === 0 ? (
          <EmptyState icon={Trash2} title="回收站为空" description="当前题库没有已删除的题目" />
        ) : (
          <div className="max-h-[420px] space-y-2.5 overflow-y-auto pr-1">
            {trashQuestions.map((question: Question) => {
              const info = typeMap[question.type] || { label: question.type };
              const busy = restoringIds.includes(question.id);
              return (
                <div
                  key={question.id}
                  className="flex items-start justify-between gap-3 rounded-xl border border-gray-200/85 bg-gray-50/60 p-3.5 dark:border-[#292929] dark:bg-[#1a1a1a]"
                >
                  <div className="min-w-0 flex-1 space-y-1.5">
                    <div className="flex items-center gap-2">
                      <TypeBadge type={question.type} label={info.label} />
                      <span className="text-[11px] text-gray-400">#{question.id}</span>
                    </div>
                    <p className="line-clamp-2 text-sm text-gray-800 dark:text-gray-200">
                      {question.content}
                    </p>
                  </div>
                  <ActionButton
                    size="sm"
                    variant="secondary"
                    icon={RotateCcw}
                    loading={busy}
                    disabled={restoringIds.length > 0}
                    onClick={() => void handleRestore([question.id])}
                  >
                    恢复
                  </ActionButton>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </Dialog>
  );
}

export default TrashDialog;
