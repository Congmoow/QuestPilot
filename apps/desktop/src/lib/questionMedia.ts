import { getBrowserDevMode } from './desktopRuntime';

export const QP_MEDIA_URI_PREFIX = 'qp-media://';
const VALID_MEDIA_FILENAME_RE = /^[a-f0-9]{64}\.(?:png|jpg|jpeg|webp|gif|bmp)$/;
const MARKDOWN_IMAGE_RE =
  /!\[([^\]]*)\]\((qp-media:\/\/[a-f0-9]{64}\.(?:png|jpg|jpeg|webp|gif|bmp)|data:image\/(?:png|jpeg|jpg|webp|gif|bmp);base64,[A-Za-z0-9+/=\s]+)\)/g;

const mockMediaRegistry = new Map<string, string>();

export function isValidMediaFilename(filename: string): boolean {
  return VALID_MEDIA_FILENAME_RE.test(filename);
}

export function registerMockQuestionMedia(filename: string, dataUrl: string): void {
  if (!isValidMediaFilename(filename)) return;
  mockMediaRegistry.set(filename, dataUrl);
}

export function clearMockQuestionMedia(): void {
  mockMediaRegistry.clear();
}

function isWindowsUserAgent(): boolean {
  if (typeof navigator === 'undefined') return true;
  const ua = `${navigator.userAgent || ''} ${navigator.platform || ''}`.toLowerCase();
  return ua.includes('win');
}

/**
 * 将数据库中的轻量 `qp-media://<sha256>.<ext>` 标记解析为当前运行态可加载的图片 URL：
 * - 命中测试/纯前端预览内存池 -> 直接返回已注册 DataURL；
 * - `dev:bridge` 浏览器直连 Rust 桥 -> `/__qp_dev_bridge/media/<filename>`；
 * - Tauri 桌面壳 -> Windows 为 `http://qp-media.localhost/<filename>`，macOS/Linux 为 `qp-media://localhost/<filename>`。
 */
export function resolveQuestionMediaUrl(uri: string): string {
  const trimmed = uri.trim();
  if (trimmed.startsWith('data:image/')) {
    return trimmed;
  }
  if (!trimmed.startsWith(QP_MEDIA_URI_PREFIX)) {
    return '';
  }
  const filename = trimmed.slice(QP_MEDIA_URI_PREFIX.length);
  if (!isValidMediaFilename(filename)) {
    return '';
  }

  const mocked = mockMediaRegistry.get(filename);
  if (mocked) {
    return mocked;
  }

  const devMode = getBrowserDevMode();
  if (devMode === 'http-bridge') {
    return `/__qp_dev_bridge/media/${filename}`;
  }
  if (devMode === 'mock') {
    return '';
  }

  return isWindowsUserAgent()
    ? `http://qp-media.localhost/${filename}`
    : `qp-media://localhost/${filename}`;
}

export interface QuestionMediaToken {
  raw: string;
  alt: string;
  uri: string;
}

export function extractQuestionMediaTokens(value: string): QuestionMediaToken[] {
  if (!value || (!value.includes(QP_MEDIA_URI_PREFIX) && !value.includes('data:image/'))) {
    return [];
  }
  const tokens: QuestionMediaToken[] = [];
  const regex = new RegExp(MARKDOWN_IMAGE_RE.source, 'g');
  let match: RegExpExecArray | null;
  while ((match = regex.exec(value)) !== null) {
    tokens.push({
      raw: match[0],
      alt: (match[1] || '').trim() || '配图',
      uri: match[2].trim(),
    });
  }
  return tokens;
}

export type RichTextSegment =
  | { kind: 'text'; content: string }
  | { kind: 'code'; content: string }
  | { kind: 'image'; alt: string; uri: string };

/**
 * 将普通文本片段拆分为「纯文本 + 题目内嵌图片」序列（不破坏已有代码块分割行为）。
 */
export function splitTextWithQuestionMedia(text: string): RichTextSegment[] {
  if (!text || (!text.includes(QP_MEDIA_URI_PREFIX) && !text.includes('data:image/'))) {
    return [{ kind: 'text', content: text }];
  }

  const segments: RichTextSegment[] = [];
  const regex = new RegExp(MARKDOWN_IMAGE_RE.source, 'g');
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(text)) !== null) {
    const before = text.slice(lastIndex, match.index);
    if (before) {
      segments.push({ kind: 'text', content: before });
    }
    segments.push({
      kind: 'image',
      alt: (match[1] || '').trim() || '配图',
      uri: match[2].trim(),
    });
    lastIndex = regex.lastIndex;
  }

  const after = text.slice(lastIndex);
  if (after) {
    segments.push({ kind: 'text', content: after });
  }

  return segments.length > 0 ? segments : [{ kind: 'text', content: text }];
}

export function readImageFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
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
}
