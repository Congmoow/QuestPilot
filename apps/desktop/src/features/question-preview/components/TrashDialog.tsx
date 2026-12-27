import { Loader2, RotateCcw, Trash2 } from 'lucide-react';
import type { Question } from '../../../api';
import Dialog from '../../../components/Dialog';
import { ActionButton, AlertBanner, EmptyState, TypeBadge } from '../../../components/ui';
import { QUESTION_TYPE_LABEL_MAP } from '../../../lib/questionTypes';
import { translateAppError } from '../../../shared/i18n/locale';
import { useTrashQuestions } from '../hooks/useTrashQuestions';

type TrashDialogProps = {
  open: boolean;
  onClose: () => void;
  bankId: number;
};

export function TrashDialog({ open, onClose, bankId }: TrashDialogProps) {
  const { trashQuestions, isLoading, error, restoringIds, handleRestore } = useTrashQuestions(
    open,
    bankId,
  );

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
          <AlertBanner type="danger">{translateAppError(error, '加载回收站失败')}</AlertBanner>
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
              const label = QUESTION_TYPE_LABEL_MAP[question.type] || question.type;
              const busy = restoringIds.includes(question.id);
              return (
                <div
                  key={question.id}
                  className="flex items-start justify-between gap-3 rounded-xl border border-gray-200/85 bg-gray-50/60 p-3.5 dark:border-[#292929] dark:bg-[#1a1a1a]"
                >
                  <div className="min-w-0 flex-1 space-y-1.5">
                    <div className="flex items-center gap-2">
                      <TypeBadge type={question.type} label={label} />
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
