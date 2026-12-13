import { useCallback, useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { useMachine } from '@xstate/react';
import { toast } from 'sonner';
import api from '../../../api';
import type { QuestionType, WrongBookPracticeResult } from '../../../api';
import { normalizeFillAnswer, shuffleQuestionOptions } from '../../../lib/practiceHelpers';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import type { PracticeQuestion, PracticeResultView } from '../../../types/viewModels';
import {
  canSubmitQuestion,
  countAnsweredQuestions,
  isQuestionCorrect,
  needsShortSelfEval,
  quizSessionMachine,
} from '../machines/quizSessionMachine';
import { useQuizAiGrading } from './useQuizAiGrading';

export type PracticeLimitOption = 10 | 20 | 50 | 1000;

export const usePractice = () => {
  const qc = useQueryClient();
  const { banks, fetchBanks: refreshBanks } = useQuestionBanks();
  const [snapshot, send] = useMachine(quizSessionMachine);

  const [selectedBankId, setSelectedBankId] = useState<number | null>(null);
  const [practiceLimit, setPracticeLimit] = useState<PracticeLimitOption>(20);
  const [practiceType, setPracticeType] = useState<QuestionType | 'all'>('all');
  const [loading, setLoading] = useState(false);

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

  const {
    questions,
    currentIndex,
    userAnswers,
    submittedMap,
    selfEvaluations,
    practiceResult,
    bankId: sessionBankId,
  } = snapshot.context;

  const practicing = !snapshot.matches('idle');
  const finishing = snapshot.matches('submitting');

  useEffect(() => {
    void refreshBanks();
  }, [refreshBanks]);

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
      setSelectedBankId(bankId);
      resetGradings();
      send({ type: 'START_SESSION', bankId, questions: shuffled });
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
    (question: PracticeQuestion): boolean =>
      isQuestionCorrect(question, userAnswers, selfEvaluations),
    [selfEvaluations, userAnswers],
  );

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
      toast.info('当前尚未提交任何题目，已退出练习');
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
    const activeBankId = sessionBankId ?? selectedBankId;
    const result: PracticeResultView = {
      total: targetQuestions.length,
      correct,
      wrong: targetQuestions.length - correct,
      accuracy,
      bankId: activeBankId,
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
    }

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

  const canSubmit = canSubmitQuestion(currentQuestion, userAnswers, submittedMap);
  const needsSelfEval = needsShortSelfEval(currentQuestion, submittedMap, selfEvaluations);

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
    hasApiKey,
    aiGradingEnabled,
    setAiGradingEnabled,
    aiGradings,
    hasPendingAiGrading,
    triggerAiGrade,
  };
};

export type PracticeState = ReturnType<typeof usePractice>;
