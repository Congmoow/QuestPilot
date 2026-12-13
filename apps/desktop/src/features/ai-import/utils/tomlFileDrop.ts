import { isAiImportDocumentOrTextFileName, isImageFileName } from '../../../lib/documentUpload';

export { isImageFileName };

export const selectTomlDropPath = (paths: string[]): string | null => {
  return paths.find((path) => path.toLowerCase().endsWith('.toml')) ?? null;
};

export const selectJsonDropPath = (paths: string[]): string | null => {
  return paths.find((path) => path.toLowerCase().endsWith('.json')) ?? null;
};

export const selectAiDropPath = (paths: string[]): string | null => {
  return paths.find((path) => isAiImportDocumentOrTextFileName(path)) ?? null;
};

export const selectAiImageDropPaths = (paths: string[]): string[] => {
  return paths.filter((path) => isImageFileName(path));
};
