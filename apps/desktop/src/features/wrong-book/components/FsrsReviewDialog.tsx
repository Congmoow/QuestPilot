import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Brain, CheckCircle2, Eye, Loader2 } from 'lucide-react';
import { toast } from 'sonner';
import { getDueReviewQueue, submitReviewRating, type FsrsRating } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import CodeAwareText from '../../../components/CodeAwareText';
import Dialog from '../../../components/Dialog';
import { ActionButton, TypeBadge } from '../../../components/ui';
import { TYPE_LABELS } from '../utils/labels';

type FsrsReviewDialogProps = {
  open: boolean;
  onClose: () => void;
  bankId: number | null;
};

const RATING_BUTTONS: Array<{
  rating: FsrsRating;
  label: string;
  hint: string;
  className: string;
}> = [
  {
    rating: 'again',
    label: '重来',
    hint: '完全忘记',
    className:
      'border-red-200 bg-red-50 text-red-700 hover:bg-red-100 dark:border-red-900/60 dark:bg-red-950/40 dark:text-red-300',
  },
  {
    rating: 'hard',
    label: '困难',
    hint: '勉强想起',
    className:
      'border-amber-200 bg-amber-50 text-amber-700 hover:bg-amber-100 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-300',
  },
  {
    rating: 'good',
    label: '良好',
    hint: '正常回忆',
    className:
      'border-blue-200 bg-blue-50 text-blue-700 hover:bg-blue-100 dark:border-blue-900/60 dark:bg-blue-950/40 dark:text-blue-300',
  },
  {
    rating: 'easy',
    label: '简单',
    hint: '脱口而出',
    className:
      'border-emerald-200 bg-emerald-50 text-emerald-700 hover:bg-emerald-100 dark:border-emerald-900/60 dark:bg-emerald-950/40 dark:text-emerald-300',
  },
];

export function FsrsReviewDialog({ open, onClose, bankId }: FsrsReviewDialogProps) {
  const qc = useQueryClient();
  const [index, setIndex] = useState(0);
  const [revealed, setRevealed] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [completedCount, setCompletedCount] = useState(0);

  const { data: queue = [], isLoading } = useQuery({
    queryKey: queryKeys.review.dueQueue(bankId),
    queryFn: () => getDueReviewQueue(bankId, 30),
    enabled: open,
    refetchOnWindowFocus: false,
  });

  const handleClose = () => {
    setIndex(0);
    setRevealed(false);
    setCompletedCount(0);
    onClose();
  };

  const current = queue[index] ?? null;

  const handleRate = async (rating: FsrsRating) => {
    if (!current || submitting) return;
    setSubmitting(true);
    try {
      const outcome = await submitReviewRating(current.question.id, rating);
      const days = Math.round(outcome.intervalDays ?? 0);
      toast.success(days > 0 ? `已排期：${days} 天后再次复习` : '已重新加入今日巩固队列');
      setCompletedCount((c) => c + 1);
      setRevealed(false);
      setIndex((i) => i + 1);
      void qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() });
      void qc.invalidateQueries({ queryKey: queryKeys.wrongBook.all() });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '提交评分失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog open={open} onClose={handleClose} title="FSRS-5 间隔记忆复习" size="lg">
      {isLoading ? (
        <div className="flex min-h-[220px] items-center justify-center gap-2 text-sm text-gray-500">
          <Loader2 className="size-5 animate-spin" />
          正在计算待复习队列...
        </div>
      ) : !current ? (
        <div className="flex flex-col items-center gap-3 py-10 text-center">
          <CheckCircle2 className="size-10 text-emerald-500" />
          <h3 className="text-base font-semibold text-gray-900 dark:text-gray-100">
            {completedCount > 0
              ? `本轮已完成 ${completedCount} 题间隔复习！`
              : '当前暂无到期待复习题目'}
          </h3>
          <p className="max-w-md text-xs text-gray-500 dark:text-gray-400">
            FSRS-5 引擎已根据你的记忆稳定度动态安排下次复习时间，可在数据看板查看未来 14
            天负荷预测。
          </p>
          <ActionButton variant="secondary" onClick={handleClose}>
            关闭
          </ActionButton>
        </div>
      ) : (
        <div className="space-y-5">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-gray-500 dark:text-gray-400">
            <div className="flex items-center gap-2">
              <TypeBadge
                type={current.question.type}
                label={TYPE_LABELS[current.question.type as keyof typeof TYPE_LABELS] ?? '题目'}
              />
              <span>
                第 {index + 1} / {queue.length} 题
              </span>
            </div>
            <div className="flex items-center gap-3">
              <span className="inline-flex items-center gap-1">
                <Brain className="size-3.5" />
                稳定度 {(current.reviewState.stability ?? 0).toFixed(1)} 天
              </span>
              <span>记忆提取率 {Math.round((current.retrievability ?? 1) * 100)}%</span>
            </div>
          </div>

          <div className="rounded-xl border border-gray-200 bg-gray-50/70 p-4 text-sm leading-relaxed text-gray-900 dark:border-[#2a2a2a] dark:bg-[#121212] dark:text-gray-100">
            <CodeAwareText text={current.question.content} />
            {Array.isArray(current.question.options) && current.question.options.length > 0 && (
              <div className="mt-3 space-y-1.5 border-t border-gray-200/80 pt-3 dark:border-[#262626]">
                {current.question.options.map((opt) => (
                  <div key={opt.id} className="text-xs text-gray-700 dark:text-gray-300">
                    <strong className="mr-1.5">{opt.id}.</strong>
                    <CodeAwareText text={opt.text} />
                  </div>
                ))}
              </div>
            )}
          </div>

          {!revealed ? (
            <div className="flex justify-center py-2">
              <ActionButton icon={Eye} onClick={() => setRevealed(true)}>
                显示答案与解析
              </ActionButton>
            </div>
          ) : (
            <div className="space-y-4">
              <div className="rounded-xl border border-emerald-200/80 bg-emerald-50/60 p-4 text-xs leading-relaxed text-emerald-950 dark:border-emerald-900/50 dark:bg-emerald-950/25 dark:text-emerald-100">
                <p className="font-semibold">参考答案：{current.question.answer}</p>
                {current.question.analysis && (
                  <div className="mt-2 border-t border-emerald-200/70 pt-2 dark:border-emerald-900/40">
                    <CodeAwareText text={current.question.analysis} />
                  </div>
                )}
              </div>

              <div>
                <p className="mb-2 text-center text-xs text-gray-500 dark:text-gray-400">
                  根据回忆难易度评分，FSRS-5 将自动计算下一次复习间隔
                </p>
                <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                  {RATING_BUTTONS.map((btn) => (
                    <button
                      key={btn.rating}
                      type="button"
                      disabled={submitting}
                      onClick={() => void handleRate(btn.rating)}
                      className={`flex flex-col items-center rounded-xl border px-3 py-2.5 text-center transition-colors disabled:opacity-50 ${btn.className}`}
                    >
                      <span className="text-sm font-semibold">{btn.label}</span>
                      <span className="mt-0.5 text-[11px] opacity-80">{btn.hint}</span>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>
      )}
    </Dialog>
  );
}

export default FsrsReviewDialog;
