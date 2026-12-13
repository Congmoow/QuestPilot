import { useCallback, useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useNavigate, useSearch } from '@tanstack/react-router';
import { useMachine } from '@xstate/react';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type { WrongBookPracticeResult } from '../../../api';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import type { PracticeQuestion, PracticeResultView } from '../../../types/viewModels';
import {
  canSubmitQuestion,
  countAnsweredQuestions,
  isQuestionCorrect,
  needsShortSelfEval,
  quizSessionMachine,
} from '../../practice/machines/quizSessionMachine';
import { useQuizAiGrading } from '../../practice/hooks/useQuizAiGrading';
import {
  normalizeFillAnswer,
  shuffleArray,
  shuffleQuestionOptions,
} from '../utils/practiceHelpers';

export const useWrongBook = () => {
  const qc = useQueryClient();
  const { banks } = useQuestionBanks();
  const search = useSearch({ from: '/wrong-book' });
  const navigate = useNavigate({ from: '/wrong-book' });
  const [snapshot, send] = useMachine(quizSessionMachine);

  const selectedBankId = search.bankId ?? null;
  const requestedPage = search.page ?? 1;
  const pageSize = 20;

  const [practiceCountInput, setPracticeCountInput] = useState('20');
  const [searchKeyword, setSearchKeyword] = useState('');
  const [clearDialogOpen, setClearDialogOpen] = useState(false);
  const [removingId, setRemovingId] = useState<number | null>(null);
  const [startingPractice, setStartingPractice] = useState(false);

  const applyAiVerdict = useCallback(
    (questionId: number, ok: boolean) => {
      send({ type: 'SELF_EVALUATE', questionId, ok });
    },
    [send],
  );

  const {
    hasApiKey,
    aiGradingEnabled,
    setAiGradingEnabled,
    aiGradings,
    hasPendingAiGrading,
    gradeQuestionWithAi,
    maybeAutoGradeOnSubmit,
    markManualOverride,
    resetGradings,
  } = useQuizAiGrading(applyAiVerdict);

  const { questions, currentIndex, userAnswers, submittedMap, selfEvaluations, practiceResult } =
    snapshot.context;

  const practicing = !snapshot.matches('idle');
  const finishing = snapshot.matches('submitting');

  const { data: threshold = 3 } = useQuery({
    queryKey: queryKeys.settings.wrongBookThreshold(),
    queryFn: () => api.settings.getWrongBookThreshold(),
  });

  const {
    data: itemsPage,
    isFetching: fetchingItems,
    error: itemsError,
  } = useQuery({
    queryKey: queryKeys.wrongBook.items(selectedBankId, requestedPage, pageSize),
    queryFn: () => api.wrongBook.getItems(selectedBankId, { page: requestedPage, pageSize }),
  });

  const rawItems = useMemo(() => itemsPage?.data ?? [], [itemsPage?.data]);
  const total = itemsPage?.total ?? 0;
  const totalPages = itemsPage?.totalPages ?? 0;
  const page = totalPages > 0 && requestedPage > totalPages ? totalPages : requestedPage;
  const loadError = itemsError instanceof Error ? itemsError.message : null;
  const loading = fetchingItems || startingPractice;

  // 练习中途防止误关窗口丢失进度
  useEffect(() => {
    if (!practicing || practiceResult) return;
    const handleBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = '';
    };
    window.addEventListener('beforeunload', handleBeforeUnload);
    return () => window.removeEventListener('beforeunload', handleBeforeUnload);
  }, [practicing, practiceResult]);

  const setPage = useCallback(
    (nextPage: number) => {
      void navigate({
        search: (prev) => ({ ...prev, page: nextPage > 1 ? nextPage : undefined }),
        replace: true,
      });
    },
    [navigate],
  );

  const setSelectedBankId = (bankId: number | null) => {
    void navigate({
      search: { bankId: bankId ?? undefined },
      replace: true,
    });
  };

  const items = useMemo(() => {
    const kw = searchKeyword.trim().toLowerCase();
    if (!kw) return rawItems;
    return rawItems.filter((item) => {
      const q = item.question;
      if (!q) return false;
      return (
        q.content.toLowerCase().includes(kw) ||
        (q.analysis || '').toLowerCase().includes(kw) ||
        q.answer.toLowerCase().includes(kw)
      );
    });
  }, [rawItems, searchKeyword]);

  const invalidateItems = () => {
    void qc.invalidateQueries({ queryKey: ['wrongBook', 'items'] });
    void qc.invalidateQueries({ queryKey: ['dashboard'] });
  };

  const { mutateAsync: removeMutation } = useMutation({
    mutationFn: (questionId: number) => api.wrongBook.removeItem(questionId),
    onSuccess: invalidateItems,
  });

  const { mutateAsync: clearMutation } = useMutation({
    mutationFn: (bankId: number | null) => api.wrongBook.clear(bankId),
    onSuccess: invalidateItems,
  });

  const { mutateAsync: updateFromPracticeMutation } = useMutation({
    mutationFn: (results: Parameters<typeof api.wrongBook.updateFromPractice>[0]) =>
      api.wrongBook.updateFromPractice(results),
    onSuccess: invalidateItems,
  });

  const loadItems = (_bankId: number | null, targetPage = 1) => {
    setPage(targetPage);
  };

  const currentBankName = useMemo(() => {
    if (!selectedBankId) return '全部题库';
    return banks.find((b) => b.id === selectedBankId)?.name || `题库 ${selectedBankId}`;
  }, [banks, selectedBankId]);

  const bankNameMap = useMemo(() => new Map(banks.map((b) => [b.id, b.name])), [banks]);

  const currentQuestion = questions[currentIndex] ?? null;
  const submitted = currentQuestion ? Boolean(submittedMap[currentQuestion.id]) : false;
  const showResult = submitted;

  const isCorrect = useCallback(
    (question: PracticeQuestion): boolean =>
      isQuestionCorrect(question, userAnswers, selfEvaluations),
    [selfEvaluations, userAnswers],
  );

  const resolvePracticeCount = () => {
    const parsed = parseInt(practiceCountInput, 10);
    if (!Number.isFinite(parsed) || parsed < 1) return 20;
    return Math.min(200, parsed);
  };

  const normalizePracticeCountInput = () => {
    setPracticeCountInput(String(resolvePracticeCount()));
  };

  const startPractice = async () => {
    if (startingPractice) return;
    setStartingPractice(true);
    try {
      const count = resolvePracticeCount();
      setPracticeCountInput(String(count));
      const result = await api.wrongBook.getRandomQuestions(selectedBankId, count);
      if (!result || result.length === 0) {
        toast.warning('当前筛选下错题本暂无题目');
        return;
      }

      const shuffled = shuffleArray(result).map((q) =>
        (q.type === 'single' || q.type === 'multiple') && q.options ? shuffleQuestionOptions(q) : q,
      );

      resetGradings();
      send({ type: 'START_SESSION', bankId: selectedBankId, questions: shuffled });
    } catch (error) {
      console.error('加载错题练习失败:', error);
      toast.error(error instanceof Error ? error.message : '加载错题练习失败');
    } finally {
      setStartingPractice(false);
    }
  };

  const handleAnswer = (questionId: number, answer: string) => {
    send({ type: 'SELECT_ANSWER', questionId, answer });
  };

  const handleFillAnswer = (
    questionId: number,
    blankCount: number,
    index: number,
    value: string,
  ) => {
    send({ type: 'SET_FILL_ANSWER', questionId, blankCount, index, value });
  };

  const toggleMultipleAnswer = (questionId: number, option: string) => {
    send({ type: 'TOGGLE_MULTI_ANSWER', questionId, option });
  };

  const submitAnswer = () => {
    if (!currentQuestion || !canSubmit) return;
    send({ type: 'SUBMIT' });
    maybeAutoGradeOnSubmit(currentQuestion, userAnswers[currentQuestion.id]);
  };

  const evaluateShortAnswer = (questionId: number, ok: boolean) => {
    markManualOverride(questionId);
    send({ type: 'SELF_EVALUATE', questionId, ok });
  };

  const triggerAiGrade = (question: PracticeQuestion) => {
    void gradeQuestionWithAi(question, userAnswers[question.id], { forceApply: true });
  };

  const answeredCount = countAnsweredQuestions(questions, submittedMap, selfEvaluations);

  const restart = () => {
    resetGradings();
    send({ type: 'RESTART' });
  };

  const finishPractice = async (onlyAnswered = false) => {
    if (finishing) return;
    const targetQuestions = onlyAnswered
      ? questions.filter((q) => {
          if (!submittedMap[q.id]) return false;
          if (q.type === 'short') return selfEvaluations[q.id] !== undefined;
          return true;
        })
      : questions;

    if (targetQuestions.length === 0) {
      toast.info('当前尚未提交任何题目，已返回错题本');
      restart();
      return;
    }

    send({ type: 'BEGIN_FINISH' });
    let correct = 0;
    const perQuestionResults: WrongBookPracticeResult[] = [];

    targetQuestions.forEach((q) => {
      const ok = isCorrect(q);
      if (ok) correct++;
      perQuestionResults.push({ questionId: q.id, bankId: q.bankId, isCorrect: ok });
    });

    const accuracy = Math.round((correct / targetQuestions.length) * 100);
    const result: PracticeResultView = {
      total: targetQuestions.length,
      correct,
      wrong: targetQuestions.length - correct,
      accuracy,
      bankId: selectedBankId,
      timestamp: new Date().toISOString(),
    };

    if (selectedBankId) {
      try {
        await api.practice.saveRecord({
          bankId: selectedBankId,
          total: result.total,
          correct: result.correct,
          wrong: result.wrong,
          accuracy: result.accuracy,
        });
      } catch (error) {
        console.error('保存练习记录失败:', error);
      }
    }

    try {
      await updateFromPracticeMutation(perQuestionResults);
      if (correct > 0) {
        toast.success(`已同步错题进度：答对 ${correct} 题（累计答对达 ${threshold} 次将自动移出）`);
      }
    } catch (error) {
      console.error('同步错题本失败:', error);
      toast.error('同步错题本失败');
    }

    setPage(1);
    send({ type: 'FINISH_SUCCESS', result });
  };

  const prevQuestion = () => {
    send({ type: 'PREV' });
  };

  const nextQuestion = () => {
    if (currentIndex < questions.length - 1) {
      send({ type: 'NEXT' });
    } else {
      void finishPractice(false);
    }
  };

  const handleRemoveItem = async (questionId: number) => {
    setRemovingId(questionId);
    try {
      await removeMutation(questionId);
      toast.success('已从错题本移除');
    } catch (error) {
      console.error('移除错题失败:', error);
      toast.error(error instanceof Error ? error.message : '移除错题失败');
    } finally {
      setRemovingId(null);
    }
  };

  const handleClear = async () => {
    try {
      await clearMutation(selectedBankId);
      setPage(1);
      toast.success('已清空错题本');
    } catch (error) {
      console.error('清空错题本失败:', error);
      toast.error(error instanceof Error ? error.message : '清空错题本失败');
      throw error;
    }
  };

  const canSubmit = canSubmitQuestion(currentQuestion, userAnswers, submittedMap);
  const needsSelfEval = needsShortSelfEval(currentQuestion, submittedMap, selfEvaluations);

  return {
    banks,
    bankNameMap,
    threshold,
    selectedBankId,
    setSelectedBankId,
    practiceCountInput,
    setPracticeCountInput,
    normalizePracticeCountInput,
    searchKeyword,
    setSearchKeyword,
    items,
    total,
    page,
    setPage,
    totalPages,
    loading,
    finishing,
    loadError,
    practicing,
    questions,
    currentIndex,
    currentQuestion,
    userAnswers,
    showResult,
    submitted,
    selfEvaluations,
    needsSelfEval,
    answeredCount,
    practiceResult,
    clearDialogOpen,
    setClearDialogOpen,
    removingId,
    currentBankName,
    canSubmit,
    loadItems,
    startPractice,
    handleAnswer,
    handleFillAnswer,
    toggleMultipleAnswer,
    submitAnswer,
    evaluateShortAnswer,
    prevQuestion,
    nextQuestion,
    finishPractice,
    restart,
    handleRemoveItem,
    handleClear,
    isCorrect,
    normalizeFillAnswer,
    hasApiKey,
    aiGradingEnabled,
    setAiGradingEnabled,
    aiGradings,
    hasPendingAiGrading,
    triggerAiGrade,
  };
};

export type WrongBookState = ReturnType<typeof useWrongBook>;
