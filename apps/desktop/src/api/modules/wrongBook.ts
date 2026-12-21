import { commands } from '@questpilot/bindings';
import { PaginatedResultSchema, WrongBookItemSchema, safeValidate } from '../schemas';
import type {
  PaginatedResult,
  QueryOptions,
  Question,
  SuccessResult,
  WrongBookCount,
  WrongBookItem,
  WrongBookPracticeResult,
} from '../types';
import { QuestionListSchema } from './questions';

const PaginatedWrongBookSchema = PaginatedResultSchema(WrongBookItemSchema);

export const getWrongBookCountsByBank = async (): Promise<WrongBookCount[]> => {
  return commands.wrongBookGetCountsByBank();
};

export const getWrongBookItems = async (
  bankId?: number | null,
  options: Pick<QueryOptions, 'page' | 'pageSize'> = {},
): Promise<PaginatedResult<WrongBookItem>> => {
  const raw = await commands.wrongBookGetItems(
    bankId ?? null,
    options.page ?? null,
    options.pageSize ?? null,
  );
  return safeValidate(PaginatedWrongBookSchema, raw, 'getWrongBookItems');
};

export const getRandomWrongBookQuestions = async (
  bankId?: number | null,
  limit = 20,
): Promise<Question[]> => {
  const raw = await commands.wrongBookGetRandomQuestions(bankId ?? null, limit);
  return safeValidate(QuestionListSchema, raw, 'getRandomWrongBookQuestions');
};

export const updateWrongBookFromPractice = async (
  results: WrongBookPracticeResult[],
  threshold?: number,
): Promise<SuccessResult> => {
  return commands.wrongBookUpdateFromPractice(results, threshold ?? null);
};

export const removeWrongBookItem = async (questionId: number): Promise<SuccessResult> => {
  return commands.wrongBookRemoveItem(questionId);
};

export const clearWrongBook = async (bankId?: number | null): Promise<SuccessResult> => {
  return commands.wrongBookClear(bankId ?? null);
};
