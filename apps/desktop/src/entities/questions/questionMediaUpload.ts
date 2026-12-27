import api from '../../api';
import { readImageFileAsDataUrl } from '../../lib/questionMedia';

const MAX_UPLOAD_IMAGE_BYTES = 10 * 1024 * 1024;

export async function saveAndFormatQuestionImage(file: File): Promise<string> {
  if (!file.type.startsWith('image/')) {
    throw new Error('请选择图片文件（PNG / JPEG / WebP / GIF / BMP）');
  }
  if (file.size > MAX_UPLOAD_IMAGE_BYTES) {
    throw new Error('单张题目图片不能超过 10 MB');
  }
  const dataUrl = await readImageFileAsDataUrl(file);
  const saved = await api.media.saveImageBase64(dataUrl);
  const baseName = file.name
    .replace(/\.[^.]+$/, '')
    .replace(/[[\]()\r\n]/g, '')
    .trim();
  const alt = baseName && baseName.length <= 24 ? baseName : '配图';
  return `![${alt}](${saved.uri})`;
}
