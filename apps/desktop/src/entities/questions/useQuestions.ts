import { useCallback } from 'react';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  createQuestion,
  deleteQuestions,
  getQuestionById,
  getQuestionsByBankId,
  restoreQuestions,
  searchQuestions,
  updateQuestion,
  type CreateQuestionInput,
  type PaginatedResult,
  type Question,
  type QuestionType,
} from '../../api';
import { queryKeys } from '../../api/queryKeys';

export const DEFAULT_QUESTION_PAGE_SIZE = 20;

const emptyPage = (pageSize: number): PaginatedResult<Question> => ({
  data: [],
  total: 0,
  page: 1,
  pageSize,
  totalPages: 0,
});

export type QuestionsQueryParams = {
  bankId: number | null;
  page: number;
  pageSize?: number;
  keyword?: string;
  filterType?: QuestionType | null;
};

/**
 * 基于 URL 查询参数驱动的题目分页/搜索查询（替代旧 `QuestionContext` 全局状态）。
 */
export function useQuestionsPageQuery({
  bankId,
  page,
  pageSize = DEFAULT_QUESTION_PAGE_SIZE,
  keyword = '',
  filterType = null,
}: QuestionsQueryParams) {
  const trimmedKeyword = keyword.trim();
  const queryKey =
    trimmedKeyword && bankId
      ? queryKeys.questions.search(bankId, trimmedKeyword, page, pageSize, filterType)
      : queryKeys.questions.list(bankId ?? 0, page, pageSize, filterType);

  const query = useQuery({
    queryKey,
    queryFn: () => {
      if (!bankId) return Promise.resolve(emptyPage(pageSize));
      return trimmedKeyword
        ? searchQuestions(bankId, trimmedKeyword, { page, pageSize, type: filterType })
        : getQuestionsByBankId(bankId, { page, pageSize, type: filterType });
    },
    enabled: bankId !== null,
    placeholderData: keepPreviousData,
  });

  const data = query.data ?? emptyPage(pageSize);

  return {
    questions: data.data,
    total: data.total,
    page: data.page || page,
    pageSize: data.pageSize || pageSize,
    totalPages: data.totalPages,
    loading: query.isLoading,
    fetching: query.isFetching,
    error: query.error instanceof Error ? query.error.message : null,
  };
}

/**
 * 题目增删改恢复 Mutations（脱离 Context，自动失效关联缓存）。
 */
export function useQuestionMutations(bankId?: number | null) {
  const qc = useQueryClient();

  const invalidateRelated = useCallback(
    (targetBankId?: number | null) => {
      const resolved = targetBankId ?? bankId;
      if (resolved !== null && resolved !== undefined) {
        void qc.invalidateQueries({ queryKey: queryKeys.questions.byBank(resolved) });
      } else {
        void qc.invalidateQueries({ queryKey: queryKeys.questions.all() });
      }
      void qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() });
      void qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() });
      void qc.invalidateQueries({ queryKey: queryKeys.wrongBook.all() });
    },
    [qc, bankId],
  );

  const { mutateAsync: addQuestion } = useMutation({
    mutationFn: createQuestion,
    onSuccess: (_res, vars) => invalidateRelated(vars.bankId),
  });

  const { mutateAsync: editQuestionMutation } = useMutation({
    mutationFn: ({ id, data }: { id: number; data: CreateQuestionInput }) =>
      updateQuestion(id, data),
    onSuccess: () => invalidateRelated(),
  });

  const { mutateAsync: removeQuestions } = useMutation({
    mutationFn: deleteQuestions,
    onSuccess: () => invalidateRelated(),
  });

  const { mutateAsync: restoreQuestionsMutation } = useMutation({
    mutationFn: restoreQuestions,
    onSuccess: () => invalidateRelated(),
  });

  const editQuestion = useCallback(
    (id: number, data: CreateQuestionInput) => editQuestionMutation({ id, data }),
    [editQuestionMutation],
  );

  const getById = useCallback(async (id: number) => {
    try {
      return await getQuestionById(id);
    } catch {
      return null;
    }
  }, []);

  return {
    addQuestion,
    editQuestion,
    removeQuestions,
    restoreQuestions: restoreQuestionsMutation,
    getById,
  };
}
