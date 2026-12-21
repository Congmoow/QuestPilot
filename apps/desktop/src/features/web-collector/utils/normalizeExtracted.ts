import type { CreateQuestionInput, WebCollectorRawQuestion } from '../../../api';
import {
  buildQuestionFingerprint,
  mergeQuestionsWithDedup,
  normalizeParsedQuestion,
  type MergeDedupResult,
} from '../../../lib/questionNormalize';

export { buildQuestionFingerprint, mergeQuestionsWithDedup, type MergeDedupResult };

export function normalizeCollectedQuestion(
  raw: WebCollectorRawQuestion,
): CreateQuestionInput | null {
  return normalizeParsedQuestion(raw);
}

export interface NormalizedWebBatch {
  questions: CreateQuestionInput[];
  uncertainCount: number;
  imageQuestionCount: number;
}

export function normalizeCollectedQuestions(
  rawItems: WebCollectorRawQuestion[],
): NormalizedWebBatch {
  const questions: CreateQuestionInput[] = [];
  let uncertainCount = 0;
  let imageQuestionCount = 0;

  for (const item of rawItems) {
    const normalized = normalizeCollectedQuestion(item);
    if (!normalized) continue;
    if (!normalized.answer.trim() || item.answerUncertain) {
      uncertainCount += 1;
    }
    if (item.imageCount > 0 || normalized.content.includes('qp-media://')) {
      imageQuestionCount += 1;
    }
    questions.push(normalized);
  }

  return { questions, uncertainCount, imageQuestionCount };
}
