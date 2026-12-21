import api from '../../../api';

export type ChatAttachedImage = {
  id: string;
  name: string;
  mimeType: string;
  dataUrl: string;
  size?: number;
};

export type ChatAttachedFile = {
  id: string;
  name: string;
  content: string;
  size: number;
  summary?: string;
  iconUrl?: string | null;
};

export const MAX_CHAT_IMAGES = 6;
export const MAX_CHAT_FILES = 5;

export const inferImageMime = (name: string, fallbackType?: string): string => {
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
      if (typeof reader.result === 'string') resolve(reader.result);
      else reject(new Error('无法读取图片内容'));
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

export const fetchDesktopIconUrl = async (fileKey: string): Promise<string | null> => {
  try {
    const b64 = await api.icon.getFileIcon(fileKey);
    return b64 ? `data:image/png;base64,${b64}` : null;
  } catch {
    return null;
  }
};
