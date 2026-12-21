import type { QuestionTypeId } from '../lib/questionTypes';

export type TypeLabelMap = Record<QuestionTypeId, string>;

export type PracticeAnswerValue = string | string[];

export type PracticeAnswerMap = Record<number, PracticeAnswerValue>;

export type AnswerCardState = 'default' | 'selected' | 'correct' | 'wrong';

export type PracticeResultView = {
  total: number;
  correct: number;
  wrong: number;
  accuracy: number;
  bankId: number | null;
  timestamp: string;
};

export type PracticeQuestion = {
  id: number;
  bankId: number;
  type: QuestionTypeId;
  content: string;
  options: Array<{ id: string; text: string }> | null;
  answer: string;
  analysis: string | null;
  createdAt: string;
  updatedAt: string;
};
