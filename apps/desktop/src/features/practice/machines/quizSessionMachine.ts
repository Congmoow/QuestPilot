import { assign, setup } from 'xstate';
import { getEffectiveBlankCount } from '../../../lib/fillBlank';
import { isFillAnswerCorrect, normalizeFillAnswer } from '../../../lib/practiceHelpers';
import type {
  PracticeAnswerMap,
  PracticeAnswerValue,
  PracticeQuestion,
  PracticeResultView,
} from '../../../types/viewModels';

export type QuizSessionContext = {
  bankId: number | null;
  questions: PracticeQuestion[];
  currentIndex: number;
  userAnswers: PracticeAnswerMap;
  submittedMap: Record<number, boolean>;
  selfEvaluations: Record<number, boolean>;
  practiceResult: PracticeResultView | null;
};

export type QuizSessionEvent =
  | { type: 'START_SESSION'; bankId: number | null; questions: PracticeQuestion[] }
  | { type: 'SELECT_ANSWER'; questionId: number; answer: string }
  | {
      type: 'SET_FILL_ANSWER';
      questionId: number;
      blankCount: number;
      index: number;
      value: string;
    }
  | { type: 'TOGGLE_MULTI_ANSWER'; questionId: number; option: string }
  | { type: 'SUBMIT' }
  | { type: 'SELF_EVALUATE'; questionId: number; ok: boolean }
  | { type: 'PREV' }
  | { type: 'NEXT' }
  | { type: 'BEGIN_FINISH' }
  | { type: 'FINISH_SUCCESS'; result: PracticeResultView }
  | { type: 'FINISH_ABORT' }
  | { type: 'RESTART' };

export const initialQuizContext = (): QuizSessionContext => ({
  bankId: null,
  questions: [],
  currentIndex: 0,
  userAnswers: {},
  submittedMap: {},
  selfEvaluations: {},
  practiceResult: null,
});

export function isQuestionCorrect(
  question: PracticeQuestion,
  userAnswers: PracticeAnswerMap,
  selfEvaluations: Record<number, boolean>,
): boolean {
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
  if (question.type === 'fill') {
    if (selfEvaluations[question.id] !== undefined) {
      return selfEvaluations[question.id];
    }
    return isFillAnswerCorrect(question, userAnswer);
  }
  return userAnswer === question.answer;
}

export function canSubmitQuestion(
  question: PracticeQuestion | null,
  userAnswers: PracticeAnswerMap,
  submittedMap: Record<number, boolean>,
): boolean {
  if (!question || submittedMap[question.id]) return false;
  const value = userAnswers[question.id];
  if (question.type === 'multiple') return Array.isArray(value) && value.length > 0;
  if (question.type === 'fill') {
    const blankCount = getEffectiveBlankCount(question.content, question.answer);
    return normalizeFillAnswer(value, blankCount).every((item) => item.trim() !== '');
  }
  if (question.type === 'short') {
    return true;
  }
  return value != null && String(value).trim() !== '';
}

export function needsShortSelfEval(
  question: PracticeQuestion | null,
  submittedMap: Record<number, boolean>,
  selfEvaluations: Record<number, boolean>,
): boolean {
  return Boolean(
    question &&
    question.type === 'short' &&
    submittedMap[question.id] &&
    selfEvaluations[question.id] === undefined,
  );
}

export function countAnsweredQuestions(
  questions: PracticeQuestion[],
  submittedMap: Record<number, boolean>,
  selfEvaluations: Record<number, boolean>,
): number {
  return questions.filter((q) => {
    if (!submittedMap[q.id]) return false;
    if (q.type === 'short') return selfEvaluations[q.id] !== undefined;
    return true;
  }).length;
}

const currentQuestionOf = (ctx: QuizSessionContext): PracticeQuestion | null =>
  ctx.questions[ctx.currentIndex] ?? null;

/**
 * 刷题与错题复习统一 XState v5 状态机：
 * `idle` -> `active (answering <-> revealed)` -> `submitting` -> `completed`
 */
export const quizSessionMachine = setup({
  types: {
    context: {} as QuizSessionContext,
    events: {} as QuizSessionEvent,
  },
  guards: {
    hasQuestions: ({ event }) => event.type === 'START_SESSION' && event.questions.length > 0,
    notSubmitted: ({ context, event }) => {
      if (
        event.type === 'SELECT_ANSWER' ||
        event.type === 'SET_FILL_ANSWER' ||
        event.type === 'TOGGLE_MULTI_ANSWER'
      ) {
        return !context.submittedMap[event.questionId];
      }
      return false;
    },
    canSubmitCurrent: ({ context }) =>
      canSubmitQuestion(currentQuestionOf(context), context.userAnswers, context.submittedMap),
    hasPrev: ({ context }) => context.currentIndex > 0,
    prevIsSubmitted: ({ context }) => {
      const prev = context.questions[context.currentIndex - 1];
      return Boolean(prev && context.submittedMap[prev.id]);
    },
    hasNext: ({ context }) => context.currentIndex < context.questions.length - 1,
    nextIsSubmitted: ({ context }) => {
      const next = context.questions[context.currentIndex + 1];
      return Boolean(next && context.submittedMap[next.id]);
    },
    canLeaveCurrentRevealed: ({ context }) =>
      !needsShortSelfEval(
        currentQuestionOf(context),
        context.submittedMap,
        context.selfEvaluations,
      ),
  },
  actions: {
    initSession: assign(({ event }) => {
      if (event.type !== 'START_SESSION') return {};
      return {
        bankId: event.bankId,
        questions: event.questions,
        currentIndex: 0,
        userAnswers: {},
        submittedMap: {},
        selfEvaluations: {},
        practiceResult: null,
      };
    }),
    recordSingleAnswer: assign(({ context, event }) => {
      if (event.type !== 'SELECT_ANSWER') return {};
      return {
        userAnswers: {
          ...context.userAnswers,
          [event.questionId]: event.answer,
        },
      };
    }),
    recordFillAnswer: assign(({ context, event }) => {
      if (event.type !== 'SET_FILL_ANSWER') return {};
      const next = normalizeFillAnswer(context.userAnswers[event.questionId], event.blankCount);
      next[event.index] = event.value;
      return {
        userAnswers: {
          ...context.userAnswers,
          [event.questionId]: next,
        },
      };
    }),
    toggleMultiOption: assign(({ context, event }) => {
      if (event.type !== 'TOGGLE_MULTI_ANSWER') return {};
      const current: PracticeAnswerValue = Array.isArray(context.userAnswers[event.questionId])
        ? context.userAnswers[event.questionId]
        : [];
      const arr = current as string[];
      const next = arr.includes(event.option)
        ? arr.filter((o) => o !== event.option)
        : [...arr, event.option].sort();
      return {
        userAnswers: {
          ...context.userAnswers,
          [event.questionId]: next,
        },
      };
    }),
    markCurrentSubmitted: assign(({ context }) => {
      const current = currentQuestionOf(context);
      if (!current) return {};
      return {
        submittedMap: {
          ...context.submittedMap,
          [current.id]: true,
        },
      };
    }),
    recordSelfEvaluation: assign(({ context, event }) => {
      if (event.type !== 'SELF_EVALUATE') return {};
      return {
        selfEvaluations: {
          ...context.selfEvaluations,
          [event.questionId]: event.ok,
        },
      };
    }),
    stepPrev: assign(({ context }) => ({
      currentIndex: Math.max(0, context.currentIndex - 1),
    })),
    stepNext: assign(({ context }) => ({
      currentIndex: Math.min(context.questions.length - 1, context.currentIndex + 1),
    })),
    storeResult: assign(({ event }) => {
      if (event.type !== 'FINISH_SUCCESS') return {};
      return { practiceResult: event.result };
    }),
    resetSession: assign(() => initialQuizContext()),
  },
}).createMachine({
  id: 'quizSession',
  initial: 'idle',
  context: initialQuizContext,
  states: {
    idle: {
      on: {
        START_SESSION: {
          guard: 'hasQuestions',
          target: 'active.answering',
          actions: 'initSession',
        },
      },
    },
    active: {
      initial: 'answering',
      on: {
        SELF_EVALUATE: {
          guard: ({ context, event }) => Boolean(context.submittedMap[event.questionId]),
          actions: 'recordSelfEvaluation',
        },
        BEGIN_FINISH: { target: 'submitting' },
        RESTART: { target: 'idle', actions: 'resetSession' },
      },
      states: {
        answering: {
          on: {
            SELECT_ANSWER: { guard: 'notSubmitted', actions: 'recordSingleAnswer' },
            SET_FILL_ANSWER: { guard: 'notSubmitted', actions: 'recordFillAnswer' },
            TOGGLE_MULTI_ANSWER: { guard: 'notSubmitted', actions: 'toggleMultiOption' },
            SUBMIT: {
              guard: 'canSubmitCurrent',
              target: 'revealed',
              actions: 'markCurrentSubmitted',
            },
            PREV: [
              {
                guard: ({ context }) =>
                  context.currentIndex > 0 &&
                  Boolean(context.submittedMap[context.questions[context.currentIndex - 1]?.id]),
                target: 'revealed',
                actions: 'stepPrev',
              },
              {
                guard: 'hasPrev',
                actions: 'stepPrev',
              },
            ],
            NEXT: [
              {
                guard: ({ context }) =>
                  context.currentIndex < context.questions.length - 1 &&
                  Boolean(context.submittedMap[context.questions[context.currentIndex + 1]?.id]),
                target: 'revealed',
                actions: 'stepNext',
              },
              {
                guard: 'hasNext',
                actions: 'stepNext',
              },
            ],
          },
        },
        revealed: {
          on: {
            PREV: [
              {
                guard: ({ context }) =>
                  context.currentIndex > 0 &&
                  Boolean(context.submittedMap[context.questions[context.currentIndex - 1]?.id]),
                actions: 'stepPrev',
              },
              {
                guard: 'hasPrev',
                target: 'answering',
                actions: 'stepPrev',
              },
            ],
            NEXT: [
              {
                guard: ({ context }) =>
                  !needsShortSelfEval(
                    currentQuestionOf(context),
                    context.submittedMap,
                    context.selfEvaluations,
                  ) &&
                  context.currentIndex < context.questions.length - 1 &&
                  Boolean(context.submittedMap[context.questions[context.currentIndex + 1]?.id]),
                actions: 'stepNext',
              },
              {
                guard: ({ context }) =>
                  !needsShortSelfEval(
                    currentQuestionOf(context),
                    context.submittedMap,
                    context.selfEvaluations,
                  ) && context.currentIndex < context.questions.length - 1,
                target: 'answering',
                actions: 'stepNext',
              },
            ],
          },
        },
      },
    },
    submitting: {
      on: {
        FINISH_SUCCESS: {
          target: 'completed',
          actions: 'storeResult',
        },
        FINISH_ABORT: {
          target: 'active.revealed',
        },
        RESTART: {
          target: 'idle',
          actions: 'resetSession',
        },
      },
    },
    completed: {
      on: {
        START_SESSION: {
          guard: 'hasQuestions',
          target: 'active.answering',
          actions: 'initSession',
        },
        RESTART: {
          target: 'idle',
          actions: 'resetSession',
        },
      },
    },
  },
});
