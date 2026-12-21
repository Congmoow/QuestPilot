import { commands } from '@questpilot/bindings';
import { normalizeFileSelectionResult, normalizeSaveDialogResult } from '../runtimeAdapters';
import { ParseResultSchema, safeValidate } from '../schemas';
import type {
  CreateQuestionInput,
  DocumentExtractResult,
  FileSelectionResult,
  ImportResult,
  IngestParseResult,
  ParseResult,
  SaveDialogResult,
  SavedMediaAsset,
  TypesetExportOptions,
  TypesetPreview,
} from '../types';
import { toBindingQuestionInput } from './questions';

export const downloadCsvTemplate = async (): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.csvDownloadTemplate());
};

export const selectCsvFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.csvSelectFile());
};

export const parseCsvFile = async (filePath: string): Promise<ParseResult> => {
  const raw = await commands.csvParseFile(filePath);
  return safeValidate(ParseResultSchema, raw, 'parseCsvFile');
};

export const selectTomlFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.tomlSelectFile());
};

export const parseTomlFile = async (filePath: string): Promise<ParseResult> => {
  const raw = await commands.tomlParseFile(filePath);
  return safeValidate(ParseResultSchema, raw, 'parseTomlFile');
};

export const getFileIcon = async (filePath: string): Promise<string> => {
  return commands.getFileIcon(filePath);
};

export const readTextFile = async (filePath: string): Promise<string> => {
  return commands.readTextFile(filePath);
};

export const readImageDataUrl = async (filePath: string): Promise<string> => {
  return commands.readImageDataUrl(filePath);
};

export const importQuestions = async (
  bankId: number,
  questions: CreateQuestionInput[],
): Promise<ImportResult> => {
  return commands.csvImport(bankId, questions.map(toBindingQuestionInput));
};

export const exportQuestionBank = async (bankId: number): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.csvExport(bankId));
};

export const previewTypesetBank = async (
  options: TypesetExportOptions,
): Promise<TypesetPreview> => {
  return commands.typesetPreviewBank(options);
};

export const exportTypesetBank = async (
  options: TypesetExportOptions,
): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.typesetExportBank(options));
};

export const selectIngestFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.ingestSelectFile());
};

export const parseIngestFile = async (filePath: string): Promise<IngestParseResult> => {
  return commands.ingestParseFile(filePath);
};

export const extractDocumentFile = async (filePath: string): Promise<DocumentExtractResult> => {
  return commands.documentExtractFile(filePath);
};

export const extractDocumentBytes = async (
  fileName: string,
  dataBase64: string,
): Promise<DocumentExtractResult> => {
  return commands.documentExtractBytes(fileName, dataBase64);
};

export const exportAnkiApkg = async (bankId: number): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.ankiExportApkg(bankId));
};

export const saveMediaImageBase64 = async (base64Data: string): Promise<SavedMediaAsset> => {
  return commands.mediaSaveImageBase64(base64Data);
};
