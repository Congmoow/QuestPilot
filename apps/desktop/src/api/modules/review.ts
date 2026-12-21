import { z } from 'zod';
import { commands } from '@questpilot/bindings';
import { DueReviewItemSchema, safeValidate } from '../schemas';
import type {
  DueReviewItem,
  FsrsForecastDay,
  FsrsOptimizationResult,
  FsrsRating,
  FsrsReviewOutcome,
} from '../types';

const DueReviewListSchema = z.array(DueReviewItemSchema);

export const getDueReviewQueue = async (
  bankId?: number | null,
  limit = 30,
): Promise<DueReviewItem[]> => {
  const raw = await commands.reviewGetDueQueue(bankId ?? null, limit);
  return safeValidate(DueReviewListSchema, raw, 'getDueReviewQueue');
};

export const submitReviewRating = async (
  questionId: number,
  rating: FsrsRating,
): Promise<FsrsReviewOutcome> => {
  return commands.reviewSubmitRating(questionId, rating);
};

export const getReviewForecast = async (
  bankId?: number | null,
  days = 14,
): Promise<FsrsForecastDay[]> => {
  return commands.reviewGetForecast(bankId ?? null, days);
};

export const optimizeFsrsParameters = async (): Promise<FsrsOptimizationResult> => {
  return commands.reviewOptimizeParameters();
};
