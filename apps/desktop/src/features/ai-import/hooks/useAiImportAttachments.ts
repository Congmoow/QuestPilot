import { useCallback, type Dispatch, type SetStateAction } from 'react';
import { toast } from 'sonner';
import api, { type DocumentExtractResult, type ImportResult } from '../../../api';
import {
  MAX_ATTACHED_IMAGES,
  MAX_IMAGE_FILE_BYTES,
  estimateDataUrlBytes,
  inferImageMimeFromName,
  readFileAsDataUrl,
  type AttachedImportImage,
} from '../utils/importAttachments';
import { isImageFileName } from '../utils/tomlFileDrop';
import type { LoadedImportFile } from './useAiImport';

let attachmentUidCounter = 0;

export interface UseAiImportAttachmentsOptions {
  setAttachedImages: Dispatch<SetStateAction<AttachedImportImage[]>>;
  setInputText: (val: string) => void;
  setLoadedFile: Dispatch<SetStateAction<LoadedImportFile | null>>;
  setShowFileRawEditor: (val: boolean) => void;
  setError: (err: { title: string; message: string } | null) => void;
  setImportResult: (res: ImportResult | null) => void;
  showError: (title: string, message: string) => void;
}

export function useAiImportAttachments({
  setAttachedImages,
  setInputText,
  setLoadedFile,
  setShowFileRawEditor,
  setError,
  setImportResult,
  showError,
}: UseAiImportAttachmentsOptions) {
  const handleAddImageFiles = useCallback(
    async (fileList: FileList | File[]) => {
      const files = Array.from(fileList);
      if (files.length === 0) return;

      const validFiles: File[] = [];
      for (const file of files) {
        const isImg = file.type.startsWith('image/') || isImageFileName(file.name);
        if (!isImg) {
          showError('图片格式不支持', '请上传 PNG / JPG / WebP / GIF / BMP 格式的图片');
          return;
        }
        if (file.size > MAX_IMAGE_FILE_BYTES) {
          showError('图片过大', `图片「${file.name}」超过 15 MB 上限，请压缩后再上传`);
          return;
        }
        validFiles.push(file);
      }

      setError(null);
      setImportResult(null);
      try {
        const prepared = await Promise.all(
          validFiles.map(async (file, idx) => {
            const dataUrl = await readFileAsDataUrl(file);
            const fallbackName = `截图-${new Date().toTimeString().slice(0, 8).replace(/:/g, '')}-${idx + 1}.png`;
            const name = file.name?.trim() ? file.name : fallbackName;
            return {
              id: `img-${Date.now()}-${++attachmentUidCounter}`,
              name,
              mimeType: inferImageMimeFromName(name, file.type),
              dataUrl,
              size: file.size,
            } satisfies AttachedImportImage;
          }),
        );
        setShowFileRawEditor(false);
        setAttachedImages((prev) => {
          const remaining = Math.max(0, MAX_ATTACHED_IMAGES - prev.length);
          if (remaining === 0) {
            showError('图片数量已达上限', `单次最多支持上传 ${MAX_ATTACHED_IMAGES} 张图片`);
            return prev;
          }
          if (prepared.length > remaining) {
            showError(
              '部分图片未添加',
              `单次最多支持 ${MAX_ATTACHED_IMAGES} 张图片，已保留前 ${MAX_ATTACHED_IMAGES} 张`,
            );
          }
          return [...prev, ...prepared.slice(0, remaining)];
        });
      } catch (err) {
        showError('读取图片失败', err instanceof Error ? err.message : '读取图片失败');
      }
    },
    [setAttachedImages, setError, setImportResult, setShowFileRawEditor, showError],
  );

  const handleLoadImagePaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      setError(null);
      setImportResult(null);
      try {
        const prepared: AttachedImportImage[] = [];
        for (const filePath of paths.slice(0, MAX_ATTACHED_IMAGES)) {
          const dataUrl = await api.file.readImageDataUrl(filePath);
          const name = filePath.split(/[/\\]/).pop() || filePath;
          prepared.push({
            id: `img-${Date.now()}-${++attachmentUidCounter}`,
            name,
            mimeType: inferImageMimeFromName(name),
            dataUrl,
            size: estimateDataUrlBytes(dataUrl),
          });
        }
        setShowFileRawEditor(false);
        setAttachedImages((prev) => [...prev, ...prepared].slice(0, MAX_ATTACHED_IMAGES));
      } catch (err) {
        showError('读取图片失败', err instanceof Error ? err.message : '读取图片失败');
      }
    },
    [setAttachedImages, setError, setImportResult, setShowFileRawEditor, showError],
  );

  const handleRemoveImage = useCallback(
    (id: string) => {
      setAttachedImages((prev) => prev.filter((item) => item.id !== id));
    },
    [setAttachedImages],
  );

  const applyExtractedAiDocument = useCallback(
    (
      fileName: string,
      extracted: DocumentExtractResult,
      meta: { path?: string; size?: number },
    ) => {
      setInputText(extracted.text);
      setLoadedFile({
        mode: 'ai',
        name: fileName,
        path: meta.path,
        size: meta.size ?? new Blob([extracted.text]).size,
        summary: extracted.summary || undefined,
        warnings: extracted.warnings.length > 0 ? extracted.warnings : undefined,
      });
      setShowFileRawEditor(false);

      if (extracted.images.length > 0) {
        const docImages: AttachedImportImage[] = extracted.images
          .slice(0, MAX_ATTACHED_IMAGES)
          .map((img) => ({
            id: `doc-img-${Date.now()}-${++attachmentUidCounter}`,
            name: img.name,
            mimeType: img.mimeType,
            dataUrl: img.dataUrl,
            size: estimateDataUrlBytes(img.dataUrl),
            fromDocument: true,
          }));
        setAttachedImages((prev) => {
          const manualImages = prev.filter((item) => !item.fromDocument);
          return [...manualImages, ...docImages].slice(0, MAX_ATTACHED_IMAGES);
        });
      } else {
        setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
      }

      if (extracted.warnings.length > 0) {
        toast.info(extracted.warnings[0]);
      }
    },
    [setAttachedImages, setInputText, setLoadedFile, setShowFileRawEditor],
  );

  return {
    handleAddImageFiles,
    handleLoadImagePaths,
    handleRemoveImage,
    applyExtractedAiDocument,
  };
}
