import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { listTrashQuestions, restoreQuestions } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';

export function useTrashQuestions(open: boolean, bankId: number) {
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

  return {
    trashQuestions,
    isLoading,
    error,
    restoringIds,
    handleRestore,
  };
}
