import { useCallback, useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import type { QuestionType, WrongBookPracticeResult } from '../../../api';
import { getEffectiveBlankCount } from '../../../lib/fillBlank';
import {
  isFillAnswerCorrect,
  normalizeFillAnswer,
  shuffleQuestionOptions,
} from '../../../lib/practiceHelpers';
import { useQuestionBanks } from '../../../contexts/QuestionBankContext';
import type {
  PracticeAnswerMap,
  PracticeAnswerValue,
  PracticeQuestion,
  PracticeResultView,
} from '../../../types/viewModels';

export type PracticeLimitOption = 10 | 20 | 50 | 1000;

export const usePractice = () => {
  const qc = useQueryClient();
  const { banks, fetchBanks: refreshBanks } = useQuestionBanks();

  const [selectedBankId, setSelectedBankId] = useState<number | null>(null);
  const [practiceLimit, setPracticeLimit] = useState<PracticeLimitOption>(20);
  const [practiceType, setPracticeType] = useState<QuestionType | 'all'>('all');

  const [questions, setQuestions] = useState<PracticeQuestion[]>([]);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [userAnswers, setUserAnswers] = useState<PracticeAnswerMap>({});
  const [submittedMap, setSubmittedMap] = useState<Record<number, boolean>>({});
  const [selfEvaluations, setSelfEvaluations] = useState<Record<number, boolean>>({});
  const [loading, setLoading] = useState(false);
  const [practicing, setPracticing] = useState(false);
  const [finishing, setFinishing] = useState(false);
  const [practiceResult, setPracticeResult] = useState<PracticeResultView | null>(null);

  useEffect(() => {
    void refreshBanks();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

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

  const startPractice = async (bankId: number | null = selectedBankId) => {
    if (!bankId || loading) return;
    setLoading(true);
    try {
      const data = await api.question.getRandom(bankId, {
        limit: practiceLimit,
        type: practiceType === 'all' ? null : practiceType,
      });
      if (data.length === 0) {
        toast.warning(
          practiceType === 'all' ? '该题库暂无题目，请先录入题目' : '该题库下暂无所选题型的题目',
        );
        return;
      }

      const shuffled = data.map((q) =>
        (q.type === 'single' || q.type === 'multiple') && q.options ? shuffleQuestionOptions(q) : q,
      );
      setQuestions(shuffled);
      setCurrentIndex(0);
      setUserAnswers({});
      setSubmittedMap({});
      setSelfEvaluations({});
      setPracticing(true);
      setPracticeResult(null);
      setSelectedBankId(bankId);
    } catch (error) {
      console.error('加载题目失败:', error);
      toast.error(error instanceof Error ? error.message : '加载题目失败，请重试');
    } finally {
      setLoading(false);
    }
  };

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
      toast.info('当前尚未提交任何题目，已退出练习');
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

    try {
      if (result.bankId !== null) {
        await api.practice.saveRecord({
          bankId: result.bankId,
          total: result.total,
          correct: result.correct,
          wrong: result.wrong,
          accuracy: result.accuracy,
        });
      }
    } catch (error) {
      console.error('保存练习记录失败:', error);
      toast.error('保存练习记录失败，但仍可查看本次结果');
    }

    try {
      await api.wrongBook.updateFromPractice(perQuestionResults);
      void qc.invalidateQueries({ queryKey: ['wrongBook'] });
      void qc.invalidateQueries({ queryKey: ['dashboard'] });
    } catch (error) {
      console.error('同步错题本失败:', error);
      toast.error('同步错题本失败');
    } finally {
      setFinishing(false);
    }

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

  const canSubmit = (() => {
    if (!currentQuestion || submitted) return false;
    const v = userAnswers[currentQuestion.id];
    if (currentQuestion.type === 'multiple') return Array.isArray(v) && v.length > 0;
    if (currentQuestion.type === 'fill') {
      const bc = getEffectiveBlankCount(currentQuestion.content, currentQuestion.answer);
      return normalizeFillAnswer(v, bc).every((a) => a.trim() !== '');
    }
    if (currentQuestion.type === 'short') {
      return true; // 简答题允许直接查看参考答案进行自评
    }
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
    selectedBankId,
    setSelectedBankId,
    practiceLimit,
    setPracticeLimit,
    practiceType,
    setPracticeType,
    questions,
    currentIndex,
    currentQuestion,
    userAnswers,
    showResult,
    submitted,
    selfEvaluations,
    needsSelfEval,
    answeredCount,
    loading,
    finishing,
    practicing,
    practiceResult,
    canSubmit,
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
    isCorrect,
    normalizeFillAnswer,
  };
};

export type PracticeState = ReturnType<typeof usePractice>;
