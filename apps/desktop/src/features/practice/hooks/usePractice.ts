import { useCallback, useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { useMachine } from '@xstate/react';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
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
} from '../../../entities/practice/quizSessionMachine';
import { useQuizAiGrading } from '../../../entities/practice/useQuizAiGrading';
import { translateAppError } from '../../../shared/i18n/locale';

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
      toast.error(translateAppError(error, '加载题目失败，请重试'));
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

  const finishPractice = async (_onlyAnswered = false) => {
    if (finishing) return;
    // 防御性策略：无论是否提前交卷，仅结算已提交（且简答题已完成自评/AI评判）的题目，不把未作答题记为错题
    const targetQuestions = questions.filter((q) => {
      if (!submittedMap[q.id]) return false;
      if (q.type === 'short') return selfEvaluations[q.id] !== undefined;
      return true;
    });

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
      await api.practice.finishSession({
        bankId: activeBankId,
        mode: 'practice',
        results: perQuestionResults,
      });
      void qc.invalidateQueries({ queryKey: queryKeys.wrongBook.all() });
      void qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() });
      send({ type: 'FINISH_SUCCESS', result });
    } catch (error) {
      console.error('结算练习记录与错题本失败:', error);
      toast.error('保存练习结果失败，请稍后重试');
      send({ type: 'FINISH_ABORT' });
    }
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
