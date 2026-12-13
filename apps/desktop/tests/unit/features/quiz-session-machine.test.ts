import { createActor } from 'xstate';
import { describe, expect, it } from 'vitest';
import {
  countAnsweredQuestions,
  isQuestionCorrect,
  needsShortSelfEval,
  quizSessionMachine,
} from '../../../src/features/practice/machines/quizSessionMachine';
import type { PracticeQuestion } from '../../../src/types/viewModels';

const SAMPLE_QUESTIONS: PracticeQuestion[] = [
  {
    id: 1,
    bankId: 10,
    type: 'single',
    content: '栈的特性是？',
    options: [
      { id: 'A', text: '先进先出' },
      { id: 'B', text: '后进先出' },
    ],
    answer: 'B',
    analysis: 'LIFO',
    createdAt: '2026-01-01',
    updatedAt: '2026-01-01',
  },
  {
    id: 2,
    bankId: 10,
    type: 'multiple',
    content: '哪些属于线性表？',
    options: [
      { id: 'A', text: '顺序表' },
      { id: 'B', text: '链表' },
      { id: 'C', text: '二叉树' },
    ],
    answer: 'A|B',
    analysis: null,
    createdAt: '2026-01-01',
    updatedAt: '2026-01-01',
  },
  {
    id: 3,
    bankId: 10,
    type: 'short',
    content: '简述 TCP 三次握手。',
    options: null,
    answer: 'SYN -> SYN-ACK -> ACK',
    analysis: null,
    createdAt: '2026-01-01',
    updatedAt: '2026-01-01',
  },
];

describe('XState v5 刷题/错题会话状态机', () => {
  it('覆盖单选、多选、简答自评守卫与结算完成全状态迁移', () => {
    const actor = createActor(quizSessionMachine).start();
    expect(actor.getSnapshot().value).toBe('idle');

    // 空题列表不会进入练习
    actor.send({ type: 'START_SESSION', bankId: 10, questions: [] });
    expect(actor.getSnapshot().value).toBe('idle');

    // 正常开始进入 active.answering
    actor.send({ type: 'START_SESSION', bankId: 10, questions: SAMPLE_QUESTIONS });
    expect(actor.getSnapshot().matches({ active: 'answering' })).toBe(true);

    // 未选答时 SUBMIT 守卫拦截
    actor.send({ type: 'SUBMIT' });
    expect(actor.getSnapshot().matches({ active: 'answering' })).toBe(true);

    // 选答后提交 -> active.revealed，且提交后不允许篡改答案
    actor.send({ type: 'SELECT_ANSWER', questionId: 1, answer: 'B' });
    actor.send({ type: 'SUBMIT' });
    expect(actor.getSnapshot().matches({ active: 'revealed' })).toBe(true);
    actor.send({ type: 'SELECT_ANSWER', questionId: 1, answer: 'A' });
    expect(actor.getSnapshot().context.userAnswers[1]).toBe('B');

    // 下一题 -> 第 2 题多选（active.answering）
    actor.send({ type: 'NEXT' });
    expect(actor.getSnapshot().context.currentIndex).toBe(1);
    expect(actor.getSnapshot().matches({ active: 'answering' })).toBe(true);

    actor.send({ type: 'TOGGLE_MULTI_ANSWER', questionId: 2, option: 'B' });
    actor.send({ type: 'TOGGLE_MULTI_ANSWER', questionId: 2, option: 'A' });
    expect(actor.getSnapshot().context.userAnswers[2]).toEqual(['A', 'B']);
    actor.send({ type: 'SUBMIT' });
    expect(actor.getSnapshot().matches({ active: 'revealed' })).toBe(true);

    // 返回上一题保持 revealed 状态，再前进也保持 revealed
    actor.send({ type: 'PREV' });
    expect(actor.getSnapshot().context.currentIndex).toBe(0);
    expect(actor.getSnapshot().matches({ active: 'revealed' })).toBe(true);
    actor.send({ type: 'NEXT' });
    expect(actor.getSnapshot().context.currentIndex).toBe(1);
    expect(actor.getSnapshot().matches({ active: 'revealed' })).toBe(true);

    // 进入第 3 题简答题 -> 允许直接查看参考答案，但未自评前标记 needsShortSelfEval
    actor.send({ type: 'NEXT' });
    expect(actor.getSnapshot().context.currentIndex).toBe(2);
    expect(actor.getSnapshot().matches({ active: 'answering' })).toBe(true);
    actor.send({ type: 'SUBMIT' });
    expect(actor.getSnapshot().matches({ active: 'revealed' })).toBe(true);
    expect(
      needsShortSelfEval(
        SAMPLE_QUESTIONS[2],
        actor.getSnapshot().context.submittedMap,
        actor.getSnapshot().context.selfEvaluations,
      ),
    ).toBe(true);

    // 自评后答对数与已答数正确
    actor.send({ type: 'SELF_EVALUATE', questionId: 3, ok: false });
    const ctx = actor.getSnapshot().context;
    expect(countAnsweredQuestions(ctx.questions, ctx.submittedMap, ctx.selfEvaluations)).toBe(3);
    expect(isQuestionCorrect(SAMPLE_QUESTIONS[0], ctx.userAnswers, ctx.selfEvaluations)).toBe(true);
    expect(isQuestionCorrect(SAMPLE_QUESTIONS[1], ctx.userAnswers, ctx.selfEvaluations)).toBe(true);
    expect(isQuestionCorrect(SAMPLE_QUESTIONS[2], ctx.userAnswers, ctx.selfEvaluations)).toBe(
      false,
    );

    // 结算 -> submitting -> completed -> RESTART 回 idle
    actor.send({ type: 'BEGIN_FINISH' });
    expect(actor.getSnapshot().matches('submitting')).toBe(true);
    actor.send({
      type: 'FINISH_SUCCESS',
      result: {
        total: 3,
        correct: 2,
        wrong: 1,
        accuracy: 67,
        bankId: 10,
        timestamp: '2026-01-01T00:00:00.000Z',
      },
    });
    expect(actor.getSnapshot().matches('completed')).toBe(true);
    expect(actor.getSnapshot().context.practiceResult?.accuracy).toBe(67);

    actor.send({ type: 'RESTART' });
    expect(actor.getSnapshot().matches('idle')).toBe(true);
    expect(actor.getSnapshot().context.questions).toEqual([]);
  });

  it('支持填空题 AI 语义判卷与人工改判覆盖，且切题后异步判卷仍能生效', () => {
    const fillQuestions: PracticeQuestion[] = [
      {
        id: 11,
        bankId: 10,
        type: 'fill',
        content: 'TCP 中文全称是 ___',
        options: null,
        answer: '传输控制协议',
        analysis: null,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      {
        id: 12,
        bankId: 10,
        type: 'single',
        content: 'HTTP 默认端口是？',
        options: [
          { id: 'A', text: '80' },
          { id: 'B', text: '443' },
        ],
        answer: 'A',
        analysis: null,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
    ];

    const actor = createActor(quizSessionMachine).start();
    actor.send({ type: 'START_SESSION', bankId: 10, questions: fillQuestions });
    actor.send({
      type: 'SET_FILL_ANSWER',
      questionId: 11,
      blankCount: 1,
      index: 0,
      value: 'TCP协议',
    });
    actor.send({ type: 'SUBMIT' });

    // 本地字面不相等时默认判定为 false
    expect(
      isQuestionCorrect(
        fillQuestions[0],
        actor.getSnapshot().context.userAnswers,
        actor.getSnapshot().context.selfEvaluations,
      ),
    ).toBe(false);

    // 切到下一题（answering 状态）后，异步 AI 判卷回写第 1 题的判定结果仍可生效
    actor.send({ type: 'NEXT' });
    expect(actor.getSnapshot().matches({ active: 'answering' })).toBe(true);
    actor.send({ type: 'SELF_EVALUATE', questionId: 11, ok: true });

    expect(
      isQuestionCorrect(
        fillQuestions[0],
        actor.getSnapshot().context.userAnswers,
        actor.getSnapshot().context.selfEvaluations,
      ),
    ).toBe(true);
  });
});
