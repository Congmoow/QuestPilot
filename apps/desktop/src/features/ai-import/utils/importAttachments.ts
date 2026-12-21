import { MAX_IMAGE_BYTES } from '../../../lib/documentUpload';
import type { StructuredImportFormat } from './tomlImport';

export type ImportMode = 'ai' | 'web';

export type LoadedImportFile = {
  mode: ImportMode;
  name: string;
  path?: string;
  size?: number;
  summary?: string;
  warnings?: string[];
  structuredFormat?: StructuredImportFormat;
};

export type AttachedImportImage = {
  id: string;
  name: string;
  mimeType: string;
  dataUrl: string;
  size?: number;
  fromDocument?: boolean;
};

export const MAX_ATTACHED_IMAGES = 12;
export const MAX_IMAGE_FILE_BYTES = MAX_IMAGE_BYTES;

export const inferImageMimeFromName = (name: string, fallbackType?: string): string => {
  if (fallbackType && fallbackType.startsWith('image/')) return fallbackType;
  const lower = name.toLowerCase();
  if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
  if (lower.endsWith('.webp')) return 'image/webp';
  if (lower.endsWith('.gif')) return 'image/gif';
  if (lower.endsWith('.bmp')) return 'image/bmp';
  return 'image/png';
};

export const readFileAsDataUrl = (file: File): Promise<string> =>
  new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        resolve(reader.result);
      } else {
        reject(new Error('无法读取图片内容'));
      }
    };
    reader.onerror = () => reject(new Error('读取图片失败'));
    reader.readAsDataURL(file);
  });

export const estimateDataUrlBytes = (dataUrl: string): number | undefined => {
  const commaIdx = dataUrl.indexOf(',');
  if (commaIdx < 0) return undefined;
  const b64Len = dataUrl.length - commaIdx - 1;
  return Math.max(0, Math.floor((b64Len * 3) / 4));
};
