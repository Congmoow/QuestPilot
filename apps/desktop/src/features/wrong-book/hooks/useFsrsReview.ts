import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { getDueReviewQueue, submitReviewRating, type FsrsRating } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';

export function useFsrsReview(open: boolean, bankId: number | null) {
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

  const current = queue[index] ?? null;

  const reset = () => {
    setIndex(0);
    setRevealed(false);
    setCompletedCount(0);
  };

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

  return {
    queue,
    current,
    index,
    isLoading,
    revealed,
    setRevealed,
    submitting,
    completedCount,
    reset,
    handleRate,
  };
}
