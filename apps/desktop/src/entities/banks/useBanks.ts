import { useCallback } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  createQuestionBank,
  deleteQuestionBank,
  getAllQuestionBanks,
  getQuestionBankById,
  updateQuestionBank,
  type CreateQuestionBankInput,
  type QuestionBank,
} from '../../api';
import { queryKeys } from '../../api/queryKeys';

/**
 * 题库实体查询与变更 Hook（替代旧 `QuestionBankContext`，直接共享 TanStack Query 缓存）。
 */
export function useQuestionBanks() {
  const qc = useQueryClient();

  const {
    data: banks = [],
    isFetching: loading,
    error: queryError,
  } = useQuery({
    queryKey: queryKeys.questionBanks.all(),
    queryFn: getAllQuestionBanks,
  });

  const error = queryError instanceof Error ? queryError.message : null;

  const fetchBanks = useCallback(async () => {
    await qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() });
  }, [qc]);

  const invalidateBanksAndDashboard = useCallback(async () => {
    await Promise.all([
      qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() }),
      qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() }),
    ]);
  }, [qc]);

  const { mutateAsync: createMutation } = useMutation({
    mutationFn: createQuestionBank,
    onSuccess: invalidateBanksAndDashboard,
  });

  const { mutateAsync: updateMutation } = useMutation({
    mutationFn: ({ id, data }: { id: number; data: CreateQuestionBankInput }) =>
      updateQuestionBank(id, data),
    onMutate: async ({ id, data }) => {
      await qc.cancelQueries({ queryKey: queryKeys.questionBanks.all() });
      const previous = qc.getQueryData<QuestionBank[]>(queryKeys.questionBanks.all());
      if (previous) {
        qc.setQueryData<QuestionBank[]>(
          queryKeys.questionBanks.all(),
          previous.map((bank) =>
            bank.id === id
              ? {
                  ...bank,
                  name: data.name,
                  description: data.description ?? null,
                }
              : bank,
          ),
        );
      }
      return { previous };
    },
    onError: (_err, _vars, context) => {
      if (context?.previous) {
        qc.setQueryData(queryKeys.questionBanks.all(), context.previous);
      }
    },
    onSettled: () => {
      void invalidateBanksAndDashboard();
    },
  });

  const { mutateAsync: deleteMutation } = useMutation({
    mutationFn: deleteQuestionBank,
    onMutate: async (id) => {
      await qc.cancelQueries({ queryKey: queryKeys.questionBanks.all() });
      const previous = qc.getQueryData<QuestionBank[]>(queryKeys.questionBanks.all());
      if (previous) {
        qc.setQueryData<QuestionBank[]>(
          queryKeys.questionBanks.all(),
          previous.filter((bank) => bank.id !== id),
        );
      }
      return { previous };
    },
    onError: (_err, _id, context) => {
      if (context?.previous) {
        qc.setQueryData(queryKeys.questionBanks.all(), context.previous);
      }
    },
    onSettled: () => {
      void invalidateBanksAndDashboard();
    },
  });

  const addBank = useCallback(
    (data: CreateQuestionBankInput) => createMutation(data),
    [createMutation],
  );

  const editBank = useCallback(
    (id: number, data: CreateQuestionBankInput) => updateMutation({ id, data }),
    [updateMutation],
  );

  const removeBank = useCallback((id: number) => deleteMutation(id), [deleteMutation]);

  const getBankById = useCallback(async (id: number) => {
    try {
      return await getQuestionBankById(id);
    } catch {
      return null;
    }
  }, []);

  return {
    banks,
    loading,
    error,
    fetchBanks,
    addBank,
    editBank,
    removeBank,
    getBankById,
  };
}
