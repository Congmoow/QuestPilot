import { commands, type PracticeFinishInput } from '@questpilot/bindings';
import type { PracticeRecord, PracticeRecordInput, PracticeStats, SuccessResult } from '../types';

export const savePracticeRecord = async (record: PracticeRecordInput): Promise<SuccessResult> => {
  return commands.practiceSaveRecord(record);
};

export const finishPracticeSession = async (input: PracticeFinishInput): Promise<SuccessResult> => {
  return commands.practiceFinishSession(input);
};

export const getPracticeRecords = async (bankId: number, limit = 20): Promise<PracticeRecord[]> => {
  return commands.practiceGetRecords(bankId, limit);
};

export const getAllPracticeStats = async (): Promise<PracticeStats[]> =>
  commands.practiceGetAllStats();
