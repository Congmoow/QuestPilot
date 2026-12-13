import { useCallback, useEffect, useRef, useState } from 'react';
import api, { type AiGradeAnswerResult } from '../../../api';
import { getEffectiveBlankCount } from '../../../lib/fillBlank';
import { isFillAnswerCorrect, normalizeFillAnswer } from '../../../lib/practiceHelpers';
import type { PracticeAnswerValue, PracticeQuestion } from '../../../types/viewModels';

const AI_GRADING_PREF_KEY = 'questpilot.practice.aiGradingEnabled';

export type QuestionAiGradeState =
  | { status: 'loading' }
  | { status: 'done'; result: AiGradeAnswerResult }
  | { status: 'error'; message: string };

function readInitialAiGradingPref(): boolean {
  try {
    const raw = window.localStorage.getItem(AI_GRADING_PREF_KEY);
    if (raw === 'false') return false;
    return true;
  } catch {
    return true;
  }
}

export function useQuizAiGrading(onApplyVerdict: (questionId: number, ok: boolean) => void) {
  const [hasApiKey, setHasApiKey] = useState(false);
  const [aiGradingEnabled, setAiGradingEnabledState] = useState<boolean>(readInitialAiGradingPref);
  const [aiGradings, setAiGradings] = useState<Record<number, QuestionAiGradeState>>({});

  const onApplyVerdictRef = useRef(onApplyVerdict);
  const sessionVersionRef = useRef(0);
  const requestSeqRef = useRef(0);
  const activeRequestByQuestionRef = useRef<Record<number, number>>({});
  const manualOverrideIdsRef = useRef<Set<number>>(new Set());

  useEffect(() => {
    onApplyVerdictRef.current = onApplyVerdict;
  }, [onApplyVerdict]);

  useEffect(() => {
    let cancelled = false;
    void api.settings
      .getApiConfig()
      .then((config) => {
        if (!cancelled) {
          setHasApiKey(Boolean(config.hasApiKey || config.apiKey));
        }
      })
      .catch(() => {
        if (!cancelled) setHasApiKey(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const setAiGradingEnabled = useCallback((next: boolean) => {
    setAiGradingEnabledState(next);
    try {
      window.localStorage.setItem(AI_GRADING_PREF_KEY, String(next));
    } catch {
      // 忽略受限存储异常
    }
  }, []);

  const resetGradings = useCallback(() => {
    sessionVersionRef.current += 1;
    activeRequestByQuestionRef.current = {};
    manualOverrideIdsRef.current.clear();
    setAiGradings({});
  }, []);

  const markManualOverride = useCallback((questionId: number) => {
    manualOverrideIdsRef.current.add(questionId);
  }, []);

  const gradeQuestionWithAi = useCallback(
    async (
      question: PracticeQuestion,
      userAnswer: PracticeAnswerValue | undefined,
      options?: { forceApply?: boolean },
    ) => {
      if (question.type !== 'fill' && question.type !== 'short') return;
      if (!hasApiKey) return;

      const isFill = question.type === 'fill';
      const blankCount = isFill ? getEffectiveBlankCount(question.content, question.answer) : 0;
      const userBlanks = isFill ? normalizeFillAnswer(userAnswer, blankCount) : null;
      const referenceBlanks = isFill ? normalizeFillAnswer(question.answer, blankCount) : null;
      const serializedUserAnswer = isFill
        ? (userBlanks ?? []).join('|')
        : String(userAnswer ?? '').trim();

      if (!isFill && !serializedUserAnswer) {
        return;
      }

      if (options?.forceApply) {
        manualOverrideIdsRef.current.delete(question.id);
      }

      const sessionVersion = sessionVersionRef.current;
      const reqSeq = ++requestSeqRef.current;
      activeRequestByQuestionRef.current[question.id] = reqSeq;

      setAiGradings((prev) => ({
        ...prev,
        [question.id]: { status: 'loading' },
      }));

      try {
        const result = await api.ai.gradeAnswer({
          questionType: question.type,
          questionContent: question.content,
          referenceAnswer: question.answer,
          userAnswer: serializedUserAnswer,
          userBlanks,
          referenceBlanks,
          analysis: question.analysis ?? null,
        });

        if (
          sessionVersionRef.current !== sessionVersion ||
          activeRequestByQuestionRef.current[question.id] !== reqSeq
        ) {
          return;
        }

        setAiGradings((prev) => ({
          ...prev,
          [question.id]: { status: 'done', result },
        }));

        if (!manualOverrideIdsRef.current.has(question.id)) {
          onApplyVerdictRef.current(question.id, result.isCorrect);
        }
      } catch (err) {
        if (
          sessionVersionRef.current !== sessionVersion ||
          activeRequestByQuestionRef.current[question.id] !== reqSeq
        ) {
          return;
        }
        const message = err instanceof Error ? err.message : 'AI 判卷失败，请稍后重试或手动自评';
        setAiGradings((prev) => ({
          ...prev,
          [question.id]: { status: 'error', message },
        }));
      }
    },
    [hasApiKey],
  );

  const maybeAutoGradeOnSubmit = useCallback(
    (question: PracticeQuestion, userAnswer: PracticeAnswerValue | undefined) => {
      if (!hasApiKey || !aiGradingEnabled) return;
      if (question.type === 'short') {
        if (!String(userAnswer ?? '').trim()) return;
        void gradeQuestionWithAi(question, userAnswer);
        return;
      }
      if (question.type === 'fill') {
        // 本地规则（含空格/标点容错与数学等价）已判对时，无需消耗 AI 调用
        if (isFillAnswerCorrect(question, userAnswer)) return;
        void gradeQuestionWithAi(question, userAnswer);
      }
    },
    [aiGradingEnabled, gradeQuestionWithAi, hasApiKey],
  );

  const hasPendingAiGrading = Object.values(aiGradings).some((item) => item.status === 'loading');

  return {
    hasApiKey,
    aiGradingEnabled,
    setAiGradingEnabled,
    aiGradings,
    hasPendingAiGrading,
    gradeQuestionWithAi,
    maybeAutoGradeOnSubmit,
    markManualOverride,
    resetGradings,
  };
}
