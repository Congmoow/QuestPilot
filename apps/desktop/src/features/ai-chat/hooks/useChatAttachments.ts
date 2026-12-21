import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import api, { type DocumentExtractResult } from '../../../api';
import {
  CHAT_TEXT_EXT_RE,
  MAX_DOCUMENT_BYTES,
  MAX_IMAGE_BYTES,
  MAX_TEXT_FILE_BYTES,
  isChatTextFile,
  isImageFileName,
  isOfficeOrPdfFileName,
  readFileAsBase64,
} from '../../../lib/documentUpload';
import { subscribeWebviewDragDrop } from '../../../platform/webviewDragDrop';
import {
  MAX_CHAT_FILES,
  MAX_CHAT_IMAGES,
  estimateDataUrlBytes,
  fetchDesktopIconUrl,
  inferImageMime,
  readFileAsDataUrl,
  type ChatAttachedFile,
  type ChatAttachedImage,
} from '../utils/chatAttachments';

let attachmentUid = 0;

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export function useChatAttachments() {
  const [attachedImages, setAttachedImages] = useState<ChatAttachedImage[]>([]);
  const [attachedFiles, setAttachedFiles] = useState<ChatAttachedFile[]>([]);
  const [extractingFiles, setExtractingFiles] = useState(false);
  const [draggingFiles, setDraggingFiles] = useState(false);

  const appendExtractedDocument = useCallback(
    (
      name: string,
      extracted: DocumentExtractResult,
      size: number,
      iconUrl: string | null,
    ): { file?: ChatAttachedFile; images: ChatAttachedImage[] } => {
      const extractedImages: ChatAttachedImage[] = extracted.images.map((img) => ({
        id: `chat-doc-img-${Date.now()}-${++attachmentUid}`,
        name: img.name,
        mimeType: img.mimeType,
        dataUrl: img.dataUrl,
        size: estimateDataUrlBytes(img.dataUrl),
      }));

      if (extracted.warnings.length > 0) {
        toast.info(extracted.warnings[0]);
      }

      if (extracted.text.trim()) {
        return {
          file: {
            id: `chat-file-${Date.now()}-${++attachmentUid}`,
            name,
            content: extracted.text,
            size: size > 0 ? size : new Blob([extracted.text]).size,
            summary: extracted.summary || undefined,
            iconUrl,
          },
          images: extractedImages,
        };
      }

      return { images: extractedImages };
    },
    [],
  );

  const handleAddImages = useCallback(async (fileList: FileList | File[]) => {
    const files = Array.from(fileList);
    if (files.length === 0) return;

    const valid: File[] = [];
    for (const file of files) {
      const isImg = file.type.startsWith('image/') || isImageFileName(file.name);
      if (!isImg) {
        toast.error(`「${file.name}」不是支持的图片格式（PNG / JPG / WebP / GIF / BMP）`);
        continue;
      }
      if (file.size > MAX_IMAGE_BYTES) {
        toast.error(`图片「${file.name}」超过 15 MB 上限`);
        continue;
      }
      valid.push(file);
    }
    if (valid.length === 0) return;

    try {
      const prepared = await Promise.all(
        valid.map(async (file, idx): Promise<ChatAttachedImage> => {
          const dataUrl = await readFileAsDataUrl(file);
          const fallbackName = `截图-${new Date().toTimeString().slice(0, 8).replace(/:/g, '')}-${idx + 1}.png`;
          const name = file.name?.trim() ? file.name : fallbackName;
          return {
            id: `chat-img-${Date.now()}-${++attachmentUid}`,
            name,
            mimeType: inferImageMime(name, file.type),
            dataUrl,
            size: file.size,
          };
        }),
      );

      setAttachedImages((prev) => {
        const remaining = Math.max(0, MAX_CHAT_IMAGES - prev.length);
        if (remaining === 0) {
          toast.warning(`单条消息最多附带 ${MAX_CHAT_IMAGES} 张图片`);
          return prev;
        }
        if (prepared.length > remaining) {
          toast.warning(
            `单条消息最多附带 ${MAX_CHAT_IMAGES} 张图片，已保留前 ${MAX_CHAT_IMAGES} 张`,
          );
        }
        return [...prev, ...prepared.slice(0, remaining)];
      });
    } catch (err) {
      toast.error(errorMessage(err, '读取图片失败'));
    }
  }, []);

  const handleAddFiles = useCallback(
    async (fileList: FileList | File[]) => {
      const files = Array.from(fileList);
      if (files.length === 0) return;

      const imageBatch: File[] = [];
      const docBatch: File[] = [];
      const textBatch: File[] = [];

      for (const file of files) {
        if (file.type.startsWith('image/') || isImageFileName(file.name)) {
          imageBatch.push(file);
          continue;
        }
        if (isOfficeOrPdfFileName(file.name)) {
          if (file.size > MAX_DOCUMENT_BYTES) {
            toast.error(`文档「${file.name}」超过 30 MB 上限`);
            continue;
          }
          docBatch.push(file);
          continue;
        }
        if (isChatTextFile(file)) {
          if (file.size > MAX_TEXT_FILE_BYTES) {
            toast.error(`文件「${file.name}」超过 2 MB 上限`);
            continue;
          }
          textBatch.push(file);
          continue;
        }
        toast.error(`暂不支持「${file.name}」，请上传 Word / PDF / Excel、文本 / 代码或图片文件`);
      }

      if (imageBatch.length > 0) await handleAddImages(imageBatch);
      if (docBatch.length === 0 && textBatch.length === 0) return;

      setExtractingFiles(true);
      try {
        const preparedFiles: ChatAttachedFile[] = [];
        const preparedDocImages: ChatAttachedImage[] = [];

        for (const file of docBatch) {
          try {
            const [dataBase64, iconUrl] = await Promise.all([
              readFileAsBase64(file),
              fetchDesktopIconUrl(file.name),
            ]);
            const extracted = await api.document.extractBytes(file.name, dataBase64);
            const result = appendExtractedDocument(file.name, extracted, file.size, iconUrl);
            if (result.file) preparedFiles.push(result.file);
            if (result.images.length > 0) preparedDocImages.push(...result.images);
          } catch (err) {
            toast.error(`解析「${file.name}」失败：${errorMessage(err, '未知错误')}`);
          }
        }

        if (textBatch.length > 0) {
          const textPrepared = await Promise.all(
            textBatch.map(async (file): Promise<ChatAttachedFile> => {
              const [content, iconUrl] = await Promise.all([
                file.text(),
                fetchDesktopIconUrl(file.name),
              ]);
              return {
                id: `chat-file-${Date.now()}-${++attachmentUid}`,
                name: file.name,
                content,
                size: file.size,
                iconUrl,
              };
            }),
          );
          preparedFiles.push(...textPrepared);
        }

        if (preparedFiles.length > 0) {
          setAttachedFiles((prev) => {
            const remaining = Math.max(0, MAX_CHAT_FILES - prev.length);
            if (remaining === 0) {
              toast.warning(`单条消息最多附带 ${MAX_CHAT_FILES} 个文件`);
              return prev;
            }
            if (preparedFiles.length > remaining) {
              toast.warning(
                `单条消息最多附带 ${MAX_CHAT_FILES} 个文件，已保留前 ${MAX_CHAT_FILES} 个`,
              );
            }
            return [...prev, ...preparedFiles.slice(0, remaining)];
          });
        }

        if (preparedDocImages.length > 0) {
          setAttachedImages((prev) => {
            const remaining = Math.max(0, MAX_CHAT_IMAGES - prev.length);
            if (remaining === 0) {
              toast.warning(`单条消息最多附带 ${MAX_CHAT_IMAGES} 张图片`);
              return prev;
            }
            if (preparedDocImages.length > remaining) {
              toast.warning(`扫描文档图片较多，已保留前 ${MAX_CHAT_IMAGES} 张供多模态问答`);
            }
            return [...prev, ...preparedDocImages.slice(0, remaining)];
          });
        }
      } catch (err) {
        toast.error(errorMessage(err, '读取文件失败'));
      } finally {
        setExtractingFiles(false);
      }
    },
    [appendExtractedDocument, handleAddImages],
  );

  // 支持在桌面端直接拖拽 Word / PDF / Excel / 文本 / 图片文件到 AI 对话区
  useEffect(() => {
    return subscribeWebviewDragDrop((event) => {
      const payload = event.payload;
      if (payload.type === 'enter' || payload.type === 'over') {
        setDraggingFiles(true);
        return;
      }
      if (payload.type === 'leave') {
        setDraggingFiles(false);
        return;
      }
      setDraggingFiles(false);

      const paths = payload.paths ?? [];
      if (paths.length === 0) return;

      void (async () => {
        setExtractingFiles(true);
        try {
          const newFiles: ChatAttachedFile[] = [];
          const newImages: ChatAttachedImage[] = [];

          for (const filePath of paths) {
            const fileName = filePath.split(/[/\\]/).pop() || filePath;
            if (isImageFileName(fileName)) {
              try {
                const dataUrl = await api.file.readImageDataUrl(filePath);
                newImages.push({
                  id: `chat-drop-img-${Date.now()}-${++attachmentUid}`,
                  name: fileName,
                  mimeType: inferImageMime(fileName),
                  dataUrl,
                  size: estimateDataUrlBytes(dataUrl),
                });
              } catch (err) {
                toast.error(`读取图片「${fileName}」失败：${errorMessage(err, '未知错误')}`);
              }
            } else if (isOfficeOrPdfFileName(fileName)) {
              try {
                const [extracted, iconUrl] = await Promise.all([
                  api.document.extractFile(filePath),
                  fetchDesktopIconUrl(filePath),
                ]);
                const result = appendExtractedDocument(fileName, extracted, 0, iconUrl);
                if (result.file) newFiles.push(result.file);
                if (result.images.length > 0) newImages.push(...result.images);
              } catch (err) {
                toast.error(`解析文档「${fileName}」失败：${errorMessage(err, '未知错误')}`);
              }
            } else if (CHAT_TEXT_EXT_RE.test(fileName)) {
              try {
                const [content, iconUrl] = await Promise.all([
                  api.file.readText(filePath),
                  fetchDesktopIconUrl(filePath),
                ]);
                newFiles.push({
                  id: `chat-drop-file-${Date.now()}-${++attachmentUid}`,
                  name: fileName,
                  content,
                  size: new Blob([content]).size,
                  iconUrl,
                });
              } catch (err) {
                toast.error(`读取文件「${fileName}」失败：${errorMessage(err, '未知错误')}`);
              }
            } else {
              toast.error(`暂不支持「${fileName}」，请拖入 Word / PDF / Excel、文本或图片文件`);
            }
          }

          if (newFiles.length > 0) {
            setAttachedFiles((prev) => [...prev, ...newFiles].slice(0, MAX_CHAT_FILES));
          }
          if (newImages.length > 0) {
            setAttachedImages((prev) => [...prev, ...newImages].slice(0, MAX_CHAT_IMAGES));
          }
        } finally {
          setExtractingFiles(false);
        }
      })();
    });
  }, [appendExtractedDocument]);

  const handleRemoveImage = useCallback((id: string) => {
    setAttachedImages((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const handleRemoveFile = useCallback((id: string) => {
    setAttachedFiles((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const clearAttachments = useCallback(() => {
    setAttachedImages([]);
    setAttachedFiles([]);
  }, []);

  return {
    attachedImages,
    setAttachedImages,
    attachedFiles,
    setAttachedFiles,
    extractingFiles,
    draggingFiles,
    handleAddImages,
    handleAddFiles,
    handleRemoveImage,
    handleRemoveFile,
    clearAttachments,
  };
}
