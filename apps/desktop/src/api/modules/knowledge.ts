import { commands } from '@questpilot/bindings';
import type {
  AutoKnowledgeAssignment,
  AutoKnowledgeResult,
  BankKnowledgeOverview,
  KnowledgeMastery,
  KnowledgePoint,
  QuestionKnowledgeLink,
  SuccessResult,
} from '../types';

export const listKnowledgePoints = async (bankId: number): Promise<KnowledgePoint[]> => {
  return commands.knowledgePointList(bankId);
};

export const createKnowledgePoint = async (
  bankId: number,
  name: string,
  parentId?: number | null,
): Promise<KnowledgePoint> => {
  return commands.knowledgePointCreate(bankId, name, parentId ?? null);
};

export const deleteKnowledgePoint = async (id: number): Promise<SuccessResult> => {
  return commands.knowledgePointDelete(id);
};

export const linkQuestionKnowledgePoints = async (
  questionId: number,
  kpIds: number[],
): Promise<SuccessResult> => {
  return commands.knowledgePointLinkQuestion(questionId, kpIds);
};

export const getKnowledgeMastery = async (bankId?: number | null): Promise<KnowledgeMastery[]> => {
  return commands.knowledgePointGetMastery(bankId ?? null);
};

export const renameKnowledgePoint = async (id: number, name: string): Promise<KnowledgePoint> => {
  return commands.knowledgePointRename(id, name);
};

export const mergeKnowledgePoints = async (
  sourceId: number,
  targetId: number,
): Promise<KnowledgePoint> => {
  return commands.knowledgePointMerge(sourceId, targetId);
};

export const listBankQuestionKnowledgeLinks = async (
  bankId: number,
): Promise<QuestionKnowledgeLink[]> => {
  return commands.knowledgePointListQuestionLinks(bankId);
};

export const getBankKnowledgeOverview = async (bankId: number): Promise<BankKnowledgeOverview> => {
  return commands.knowledgePointGetBankOverview(bankId);
};

export const autoClassifyBankLocal = async (
  bankId: number,
  forceRebuild = false,
): Promise<AutoKnowledgeResult> => {
  return commands.knowledgePointAutoClassifyLocal(bankId, forceRebuild);
};

export const applyAiKnowledgeTaxonomy = async (
  bankId: number,
  assignments: AutoKnowledgeAssignment[],
  replaceAuto = true,
): Promise<AutoKnowledgeResult> => {
  return commands.knowledgePointApplyAiTaxonomy(bankId, assignments, replaceAuto);
};
