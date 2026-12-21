import { z } from 'zod';
import {
  commands,
  type CreateQuestionInput as BindingCreateQuestionInput,
} from '@questpilot/bindings';
import {
  PaginatedResultSchema,
  QuestionSchema,
  SimilarQuestionSchema,
  safeValidate,
} from '../schemas';
import type {
  CreateQuestionInput,
  DedupResult,
  ImportResult,
  PaginatedResult,
  QueryOptions,
  Question,
  QuestionRevision,
  SemanticDedupResult,
  SimilarQuestion,
} from '../types';

export const QuestionListSchema = z.array(QuestionSchema);
const NullableQuestionSchema = QuestionSchema.nullable();
const PaginatedQuestionsSchema = PaginatedResultSchema(QuestionSchema);
const SimilarQuestionListSchema = z.array(SimilarQuestionSchema);

export const toBindingQuestionInput = (data: CreateQuestionInput): BindingCreateQuestionInput => {
  const { bankId: _bankId, ...payload } = data;
  return payload as BindingCreateQuestionInput;
};

export const createQuestion = async (data: CreateQuestionInput): Promise<Question> => {
  const { bankId } = data;
  const raw = await commands.questionCreate(toBindingQuestionInput(data), bankId as number);
  return safeValidate(QuestionSchema, raw, 'createQuestion');
};

export const createQuestionsBatch = async (
  bankId: number,
  questions: CreateQuestionInput[],
): Promise<ImportResult> => {
  return commands.questionCreateBatch(bankId, questions.map(toBindingQuestionInput));
};

export const getQuestionsByBankId = async (
  bankId: number,
  options: QueryOptions = {},
): Promise<PaginatedResult<Question>> => {
  const raw = await commands.questionGetByBankId(
    bankId,
    options.page ?? null,
    options.pageSize ?? null,
    options.type ?? null,
  );
  return safeValidate(PaginatedQuestionsSchema, raw, 'getQuestionsByBankId');
};

export const getRandomQuestions = async (
  bankId: number,
  options: Pick<QueryOptions, 'type'> & { limit?: number } = {},
): Promise<Question[]> => {
  const raw = await commands.questionGetRandom(bankId, options.limit ?? null, options.type ?? null);
  return safeValidate(QuestionListSchema, raw, 'getRandomQuestions');
};

export const getQuestionById = async (id: number): Promise<Question | null> => {
  const raw = await commands.questionGetById(id);
  return safeValidate(NullableQuestionSchema, raw, 'getQuestionById');
};

export const updateQuestion = async (
  id: number,
  data: CreateQuestionInput,
): Promise<Question | null> => {
  const raw = await commands.questionUpdate(id, toBindingQuestionInput(data));
  return safeValidate(NullableQuestionSchema, raw, 'updateQuestion');
};

export const deleteQuestions = async (ids: number[]): Promise<void> => {
  await commands.questionDelete(ids);
};

export const restoreQuestions = async (ids: number[]): Promise<number> => {
  return commands.questionRestore(ids);
};

export const listTrashQuestions = async (bankId?: number | null): Promise<Question[]> => {
  const raw = await commands.questionListTrash(bankId ?? null);
  return safeValidate(QuestionListSchema, raw, 'listTrashQuestions');
};

export const listQuestionRevisions = async (questionId: number): Promise<QuestionRevision[]> => {
  return commands.questionListRevisions(questionId);
};

export const searchQuestions = async (
  bankId: number,
  keyword: string,
  options: QueryOptions = {},
): Promise<PaginatedResult<Question>> => {
  const raw = await commands.questionSearch(
    bankId,
    keyword,
    options.page ?? null,
    options.pageSize ?? null,
    options.type ?? null,
  );
  return safeValidate(PaginatedQuestionsSchema, raw, 'searchQuestions');
};

export const findDuplicates = async (bankId: number): Promise<DedupResult> => {
  return commands.questionFindDuplicates(bankId);
};

export const findSemanticDuplicates = async (
  bankId: number,
  threshold = 0.72,
): Promise<SemanticDedupResult> => {
  return commands.questionFindSemanticDuplicates(bankId, threshold);
};

export const findSimilarQuestions = async (
  questionId: number,
  limit = 5,
): Promise<SimilarQuestion[]> => {
  const raw = await commands.questionFindSimilar(questionId, limit);
  return safeValidate(SimilarQuestionListSchema, raw, 'findSimilarQuestions');
};

export const searchQuestionsSemantic = async (
  query: string,
  bankId?: number | null,
  limit = 10,
): Promise<SimilarQuestion[]> => {
  const raw = await commands.questionSearchSemantic(bankId ?? null, query, limit);
  return safeValidate(SimilarQuestionListSchema, raw, 'searchQuestionsSemantic');
};
