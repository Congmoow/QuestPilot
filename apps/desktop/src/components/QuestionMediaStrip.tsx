import { useRef, useState, type ClipboardEvent, type RefObject } from 'react';
import { ImagePlus, Loader2, X } from 'lucide-react';
import { toast } from 'sonner';
import api from '../api';
import {
  extractQuestionMediaTokens,
  readImageFileAsDataUrl,
  resolveQuestionMediaUrl,
} from '../lib/questionMedia';

const MAX_UPLOAD_IMAGE_BYTES = 10 * 1024 * 1024;

export function insertMarkdownImageAtCursor(
  currentValue: string,
  markdownToken: string,
  textareaRef?: RefObject<HTMLTextAreaElement | null>,
): string {
  const el = textareaRef?.current;
  const start = el?.selectionStart ?? currentValue.length;
  const end = el?.selectionEnd ?? start;
  const before = currentValue.slice(0, start);
  const after = currentValue.slice(end);
  const prefix = before.length > 0 && !before.endsWith('\n') ? '\n' : '';
  const suffix = after.length > 0 && !after.startsWith('\n') ? '\n' : '';
  const next = `${before}${prefix}${markdownToken}${suffix}${after}`;
  if (el) {
    requestAnimationFrame(() => el.focus());
  }
  return next;
}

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

export async function handleTextareaImagePaste(
  event: ClipboardEvent<HTMLTextAreaElement>,
  currentValue: string,
  onChange: (nextValue: string) => void,
  textareaRef?: RefObject<HTMLTextAreaElement | null>,
): Promise<boolean> {
  const items = event.clipboardData?.items;
  if (!items || items.length === 0) return false;
  const imageFiles: File[] = [];
  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    if (item.kind === 'file' && item.type.startsWith('image/')) {
      const f = item.getAsFile();
      if (f) imageFiles.push(f);
    }
  }
  if (imageFiles.length === 0) return false;

  event.preventDefault();
  let updated = currentValue;
  let successCount = 0;
  for (const file of imageFiles) {
    try {
      const token = await saveAndFormatQuestionImage(file);
      updated = insertMarkdownImageAtCursor(updated, token, textareaRef);
      successCount += 1;
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '粘贴图片保存失败');
    }
  }
  if (successCount > 0) {
    onChange(updated);
    toast.success(`已插入 ${successCount} 张图片`);
  }
  return true;
}

export const QuestionMediaInsertButton = ({
  value,
  onChange,
  textareaRef,
  disabled = false,
}: {
  value: string;
  onChange: (next: string) => void;
  textareaRef?: RefObject<HTMLTextAreaElement | null>;
  disabled?: boolean;
}) => {
  const inputRef = useRef<HTMLInputElement>(null);
  const [uploading, setUploading] = useState(false);

  const handleFiles = async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    setUploading(true);
    let updated = value;
    let count = 0;
    try {
      for (const file of Array.from(files)) {
        const token = await saveAndFormatQuestionImage(file);
        updated = insertMarkdownImageAtCursor(updated, token, textareaRef);
        count += 1;
      }
      if (count > 0) {
        onChange(updated);
        toast.success(`已插入 ${count} 张题目图片`);
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '插入图片失败');
    } finally {
      setUploading(false);
      if (inputRef.current) inputRef.current.value = '';
    }
  };

  return (
    <>
      <input
        ref={inputRef}
        type="file"
        accept="image/png,image/jpeg,image/webp,image/gif,image/bmp"
        multiple
        className="hidden"
        onChange={(e) => void handleFiles(e.target.files)}
      />
      <button
        type="button"
        disabled={disabled || uploading}
        onClick={() => inputRef.current?.click()}
        className="inline-flex items-center gap-1 text-xs font-medium text-gray-600 transition-colors hover:text-gray-900 disabled:opacity-50 dark:text-gray-400 dark:hover:text-gray-100"
        title="上传图片或直接在输入框按 Ctrl+V 粘贴截图"
      >
        {uploading ? <Loader2 size={13} className="animate-spin" /> : <ImagePlus size={13} />}
        <span>{uploading ? '保存中...' : '插入图片'}</span>
      </button>
    </>
  );
};

export const QuestionMediaStrip = ({
  value,
  onChange,
}: {
  value: string;
  onChange: (next: string) => void;
}) => {
  const tokens = extractQuestionMediaTokens(value);
  if (tokens.length === 0) return null;

  const removeToken = (raw: string) => {
    const idx = value.indexOf(raw);
    if (idx < 0) return;
    const next = `${value.slice(0, idx)}${value.slice(idx + raw.length)}`
      .replace(/\n{3,}/g, '\n\n')
      .trim();
    onChange(next);
  };

  return (
    <div className="mt-2 flex flex-wrap gap-2">
      {tokens.map((tok, index) => {
        const src = resolveQuestionMediaUrl(tok.uri);
        return (
          <div
            key={`${tok.uri}-${index}`}
            className="group relative flex items-center gap-2 rounded-lg border border-gray-200/90 bg-gray-50/80 p-1.5 pr-7 dark:border-gray-700/80 dark:bg-[#191919]"
          >
            {src ? (
              <img src={src} alt={tok.alt} className="h-11 w-14 rounded object-cover" />
            ) : (
              <span className="flex h-11 w-14 items-center justify-center rounded bg-gray-200 text-[10px] text-gray-500 dark:bg-gray-800">
                图片
              </span>
            )}
            <span className="max-w-[110px] truncate text-xs text-gray-600 dark:text-gray-300">
              {tok.alt}
            </span>
            <button
              type="button"
              onClick={() => removeToken(tok.raw)}
              aria-label={`移除图片 ${tok.alt}`}
              title="从文本中移除该图片"
              className="absolute right-1 top-1 inline-flex size-5 items-center justify-center rounded-full text-gray-400 transition-colors hover:bg-red-100 hover:text-red-600 dark:hover:bg-red-950/60 dark:hover:text-red-400"
            >
              <X size={11} />
            </button>
          </div>
        );
      })}
    </div>
  );
};
