import { commands } from '@questpilot/bindings';
import { QuestionBankSchema, safeValidate } from '../schemas';
import type { CreateQuestionBankInput, QuestionBank } from '../types';

const normalizeBank = (bank: QuestionBank): QuestionBank => ({
  ...bank,
  questionCount: bank.questionCount ?? bank.question_count ?? 0,
});

export const createQuestionBank = async (data: CreateQuestionBankInput): Promise<QuestionBank> => {
  return commands.questionBankCreate(data);
};

export const getAllQuestionBanks = async (): Promise<QuestionBank[]> => {
  const banks = await commands.questionBankGetAll();
  return banks
    .map(normalizeBank)
    .map((b) => safeValidate(QuestionBankSchema, b, 'getAllQuestionBanks'));
};

export const getQuestionBankById = async (id: number): Promise<QuestionBank | null> => {
  return commands.questionBankGetById(id);
};

export const updateQuestionBank = async (
  id: number,
  data: CreateQuestionBankInput,
): Promise<QuestionBank | null> => {
  return commands.questionBankUpdate(id, data);
};

export const deleteQuestionBank = async (id: number): Promise<void> => {
  await commands.questionBankDelete(id);
};
