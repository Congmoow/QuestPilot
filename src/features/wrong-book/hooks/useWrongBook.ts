import { useCallback, useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type { WrongBookPracticeResult } from '../../../api';
import { getEffectiveBlankCount } from '../../../lib/fillBlank';
import { useQuestionBanks } from '../../../contexts/QuestionBankContext';
import type {
  PracticeAnswerMap,
  PracticeAnswerValue,
  PracticeQuestion,
  PracticeResultView,
} from '../../../types/viewModels';
import {
  isFillAnswerCorrect,
  normalizeFillAnswer,
  shuffleArray,
  shuffleQuestionOptions,
} from '../utils/practiceHelpers';

export const useWrongBook = () => {
  const qc = useQueryClient();
  const { banks } = useQuestionBanks();

  const [selectedBankId, setSelectedBankIdState] = useState<number | null>(null);
  const [practiceCountInput, setPracticeCountInput] = useState('20');
  const [searchKeyword, setSearchKeyword] = useState('');

  const [page, setPage] = useState(1);
  const [pageSize] = useState(20);

  const [practicing, setPracticing] = useState(false);
  const [questions, setQuestions] = useState<PracticeQuestion[]>([]);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [userAnswers, setUserAnswers] = useState<PracticeAnswerMap>({});
  const [submittedMap, setSubmittedMap] = useState<Record<number, boolean>>({});
  const [selfEvaluations, setSelfEvaluations] = useState<Record<number, boolean>>({});
  const [practiceResult, setPracticeResult] = useState<PracticeResultView | null>(null);

  const [clearDialogOpen, setClearDialogOpen] = useState(false);
  const [removingId, setRemovingId] = useState<number | null>(null);
  const [startingPractice, setStartingPractice] = useState(false);
  const [finishing, setFinishing] = useState(false);

  const { data: threshold = 3 } = useQuery({
    queryKey: queryKeys.settings.wrongBookThreshold(),
    queryFn: () => api.settings.getWrongBookThreshold(),
  });

  const {
    data: itemsPage,
    isFetching: fetchingItems,
    error: itemsError,
  } = useQuery({
    queryKey: queryKeys.wrongBook.items(selectedBankId, page, pageSize),
    queryFn: () => api.wrongBook.getItems(selectedBankId, { page, pageSize }),
  });

  const rawItems = useMemo(() => itemsPage?.data ?? [], [itemsPage?.data]);
  const total = itemsPage?.total ?? 0;
  const totalPages = itemsPage?.totalPages ?? 0;
  const loadError = itemsError instanceof Error ? itemsError.message : null;
  const loading = fetchingItems || startingPractice;

  // 若当前页码超出总页数（如删除末页最后一条或切换题库），自动回退到有效末页
  useEffect(() => {
    if (totalPages > 0 && page > totalPages) {
      setPage(totalPages);
    }
  }, [page, totalPages]);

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

  const setSelectedBankId = (bankId: number | null) => {
    setSelectedBankIdState(bankId);
    setPage(1);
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
    (question: PracticeQuestion): boolean => {
      if (question.type === 'short') {
        if (selfEvaluations[question.id] !== undefined) {
          return selfEvaluations[question.id];
        }
        const userText = String(userAnswers[question.id] ?? '').trim();
        const ansText = String(question.answer ?? '').trim();
        return Boolean(ansText) && userText === ansText;
      }
      const userAnswer = userAnswers[question.id];
      if (question.type === 'multiple') {
        const correctArr = question.answer.split('|').filter(Boolean).sort();
        const userArr = Array.isArray(userAnswer) ? [...userAnswer].sort() : [];
        return JSON.stringify(correctArr) === JSON.stringify(userArr);
      }
      if (question.type === 'fill') return isFillAnswerCorrect(question, userAnswer);
      return userAnswer === question.answer;
    },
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

      setQuestions(shuffled);
      setCurrentIndex(0);
      setUserAnswers({});
      setSubmittedMap({});
      setSelfEvaluations({});
      setPracticing(true);
      setPracticeResult(null);
    } catch (error) {
      console.error('加载错题练习失败:', error);
      toast.error(error instanceof Error ? error.message : '加载错题练习失败');
    } finally {
      setStartingPractice(false);
    }
  };

  const handleAnswer = (questionId: number, answer: string) => {
    if (submittedMap[questionId]) return;
    setUserAnswers((prev) => ({ ...prev, [questionId]: answer }));
  };

  const handleFillAnswer = (
    questionId: number,
    blankCount: number,
    index: number,
    value: string,
  ) => {
    if (submittedMap[questionId]) return;
    setUserAnswers((prev) => {
      const current = normalizeFillAnswer(prev[questionId], blankCount);
      current[index] = value;
      return { ...prev, [questionId]: current };
    });
  };

  const toggleMultipleAnswer = (questionId: number, option: string) => {
    if (submittedMap[questionId]) return;
    const current: PracticeAnswerValue = Array.isArray(userAnswers[questionId])
      ? userAnswers[questionId]
      : [];
    const newAnswer = (current as string[]).includes(option)
      ? (current as string[]).filter((o) => o !== option)
      : [...(current as string[]), option].sort();
    setUserAnswers((prev) => ({ ...prev, [questionId]: newAnswer }));
  };

  const submitAnswer = () => {
    if (!currentQuestion) return;
    setSubmittedMap((prev) => ({ ...prev, [currentQuestion.id]: true }));
  };

  const evaluateShortAnswer = (questionId: number, ok: boolean) => {
    setSelfEvaluations((prev) => ({ ...prev, [questionId]: ok }));
  };

  const answeredCount = questions.filter((q) => {
    if (!submittedMap[q.id]) return false;
    if (q.type === 'short') return selfEvaluations[q.id] !== undefined;
    return true;
  }).length;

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

    setFinishing(true);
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
    } finally {
      setFinishing(false);
    }

    setPage(1);
    setPracticeResult(result);
  };

  const prevQuestion = () => {
    if (currentIndex > 0) {
      setCurrentIndex((prev) => prev - 1);
    }
  };

  const nextQuestion = () => {
    if (currentIndex < questions.length - 1) {
      setCurrentIndex((prev) => prev + 1);
    } else {
      void finishPractice(false);
    }
  };

  const restart = () => {
    setPracticing(false);
    setPracticeResult(null);
    setQuestions([]);
    setCurrentIndex(0);
    setUserAnswers({});
    setSubmittedMap({});
    setSelfEvaluations({});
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

  const canSubmit = (() => {
    if (!currentQuestion || submitted) return false;
    const v = userAnswers[currentQuestion.id];
    if (currentQuestion.type === 'multiple') return (Array.isArray(v) ? v : []).length > 0;
    if (currentQuestion.type === 'fill') {
      const blankCount = getEffectiveBlankCount(currentQuestion.content, currentQuestion.answer);
      return normalizeFillAnswer(v, blankCount).every((a) => a.trim() !== '');
    }
    if (currentQuestion.type === 'short') return true;
    return v != null && String(v).trim() !== '';
  })();

  const needsSelfEval = Boolean(
    currentQuestion &&
    currentQuestion.type === 'short' &&
    submitted &&
    selfEvaluations[currentQuestion.id] === undefined,
  );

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
  };
};

export type WrongBookState = ReturnType<typeof useWrongBook>;
