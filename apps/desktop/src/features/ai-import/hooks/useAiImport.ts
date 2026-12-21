import { useCallback, useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type {
  AiImageInput,
  CreateQuestionInput,
  DocumentExtractResult,
  ImportResult,
  ParseError,
  QuestionType,
} from '../../../api';
import {
  MAX_DOCUMENT_BYTES,
  MAX_IMAGE_BYTES,
  isAiImportDocumentOrTextFileName,
  isOfficeOrPdfFileName,
  readFileAsBase64,
} from '../../../lib/documentUpload';
import { countFillBlanks } from '../../../lib/fillBlank';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import {
  streamParseQuestions,
  streamParseQuestionsFromImages,
  type StreamParseProgress,
} from '../../ai-sdk/importStream';
import type { ParseChunkError } from '../utils/normalize';
import { normalizeBooleanAnswer, normalizeChoiceAnswer } from '../utils/normalize';
import {
  isImageFileName,
  selectAiDropPath,
  selectAiImageDropPaths,
  selectJsonDropPath,
  selectTomlDropPath,
} from '../utils/tomlFileDrop';
import { parseTomlQuestions } from '../utils/tomlImport';
import { mergeQuestionsWithDedup } from '../../web-collector/utils/normalizeExtracted';

export type ImportMode = 'ai' | 'web' | 'json' | 'toml';

export type LoadedImportFile = {
  mode: ImportMode;
  name: string;
  path?: string;
  size?: number;
  summary?: string;
  warnings?: string[];
};

export type AttachedImportImage = {
  id: string;
  name: string;
  mimeType: string;
  dataUrl: string;
  size?: number;
  fromDocument?: boolean;
};

const MAX_ATTACHED_IMAGES = 12;
const MAX_IMAGE_FILE_BYTES = MAX_IMAGE_BYTES;

const inferImageMimeFromName = (name: string, fallbackType?: string): string => {
  if (fallbackType && fallbackType.startsWith('image/')) return fallbackType;
  const lower = name.toLowerCase();
  if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
  if (lower.endsWith('.webp')) return 'image/webp';
  if (lower.endsWith('.gif')) return 'image/gif';
  if (lower.endsWith('.bmp')) return 'image/bmp';
  return 'image/png';
};

const readFileAsDataUrl = (file: File): Promise<string> =>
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

const estimateDataUrlBytes = (dataUrl: string): number | undefined => {
  const commaIdx = dataUrl.indexOf(',');
  if (commaIdx < 0) return undefined;
  const b64Len = dataUrl.length - commaIdx - 1;
  return Math.max(0, Math.floor((b64Len * 3) / 4));
};

export type ParsedQuestionDraft = CreateQuestionInput & {
  _uid: string;
  _importError?: string;
};

type ParseWarnings = {
  source: 'ai' | 'toml';
  questionCount: number;
  chunkErrors: ParseChunkError[];
  chunks?: unknown;
};

type RawJsonQuestion = {
  type?: unknown;
  content?: unknown;
  question?: unknown;
  answer?: unknown;
  analysis?: unknown;
  options?: unknown;
  题型?: unknown;
  题目?: unknown;
  答案?: unknown;
  解析?: unknown;
  选项?: unknown;
};

const JSON_TYPE_MAP: Record<string, QuestionType> = {
  单选题: 'single',
  单选: 'single',
  single: 'single',
  多选题: 'multiple',
  多选: 'multiple',
  multiple: 'multiple',
  判断题: 'boolean',
  判断: 'boolean',
  boolean: 'boolean',
  填空题: 'fill',
  填空: 'fill',
  fill: 'fill',
  简答题: 'short',
  简答: 'short',
  short: 'short',
};

let uidCounter = 0;
const attachDraftUid = (item: CreateQuestionInput): ParsedQuestionDraft => ({
  ...item,
  _uid: `draft-${Date.now()}-${++uidCounter}`,
});
const attachDraftUids = (items: CreateQuestionInput[]): ParsedQuestionDraft[] =>
  items.map(attachDraftUid);

export const useAiImport = (dropZoneRef?: RefObject<HTMLElement | null>) => {
  const qc = useQueryClient();
  const { banks, fetchBanks } = useQuestionBanks();
  const [manualSelectedBankId, setSelectedBankId] = useState<number | null>(null);
  const selectedBankId = manualSelectedBankId ?? (banks.length === 1 ? banks[0].id : null);
  const [mode, setMode] = useState<ImportMode>('ai');
  const [inputText, setInputText] = useState('');
  const [jsonInput, setJsonInput] = useState('');
  const [tomlInput, setTomlInput] = useState('');
  const [loadedFile, setLoadedFile] = useState<LoadedImportFile | null>(null);
  const [loadedFileIconState, setLoadedFileIconState] = useState<{
    key: string;
    url: string;
  } | null>(null);
  const [showFileRawEditor, setShowFileRawEditor] = useState(false);
  const [attachedImages, setAttachedImages] = useState<AttachedImportImage[]>([]);
  const [aiInstruction, setAiInstruction] = useState('');
  const [draggingTomlFile, setDraggingTomlFile] = useState(false);
  const [draggingOverEditor, setDraggingOverEditor] = useState(false);
  const [draggingFilePaths, setDraggingFilePaths] = useState<string[]>([]);
  const [dragPosition, setDragPosition] = useState<{ x: number; y: number } | null>(null);
  const [fileIconState, setFileIconState] = useState<{ path: string; url: string } | null>(null);
  const [extractingFile, setExtractingFile] = useState(false);
  const [parsing, setParsing] = useState(false);
  const [streamProgress, setStreamProgress] = useState<StreamParseProgress | null>(null);
  const parseAbortRef = useRef<AbortController | null>(null);
  const parseRequestIdRef = useRef(0);
  const [parsedQuestions, setParsedQuestions] = useState<ParsedQuestionDraft[]>([]);
  const parsedQuestionsRef = useRef<ParsedQuestionDraft[]>(parsedQuestions);
  useEffect(() => {
    parsedQuestionsRef.current = parsedQuestions;
  }, [parsedQuestions]);
  const [error, setError] = useState<{ title: string; message: string } | null>(null);
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<ImportResult | null>(null);
  const [hasApiKey, setHasApiKey] = useState(true);
  const [apiChecked, setApiChecked] = useState(false);
  const [parseWarnings, setParseWarnings] = useState<ParseWarnings | null>(null);
  const [showParseWarnings, setShowParseWarnings] = useState(false);

  const showError = useCallback((title: string, message: string) => {
    setError({ title, message });
  }, []);

  const abortActiveParse = useCallback(() => {
    parseRequestIdRef.current += 1;
    if (parseAbortRef.current) {
      parseAbortRef.current.abort();
      parseAbortRef.current = null;
    }
  }, []);

  const handleStopParsing = useCallback(() => {
    const hadActive = parseAbortRef.current !== null;
    abortActiveParse();
    setParsing(false);
    setStreamProgress(null);
    if (hadActive) {
      toast.info('已停止解析');
    }
  }, [abortActiveParse]);

  useEffect(() => {
    return () => {
      abortActiveParse();
    };
  }, [abortActiveParse]);

  useEffect(() => {
    const checkApiConfig = async () => {
      try {
        const config = await api.settings.getApiConfig();
        const configured = Boolean(config.hasApiKey || config.apiKey);
        setHasApiKey(configured);
        if (!configured) {
          setMode((prev) => (prev === 'ai' ? 'json' : prev));
        }
      } catch (err) {
        console.error('检查 API 配置失败:', err);
        setHasApiKey(false);
      } finally {
        setApiChecked(true);
      }
    };
    void checkApiConfig();
  }, []);

  useEffect(() => {
    void fetchBanks();
  }, [fetchBanks]);

  const parseAiText = useCallback(
    async (text: string) => {
      if (!hasApiKey) {
        showError('无法解析', '请先在系统设置中配置 API Key');
        return;
      }
      if (!text.trim()) {
        showError('缺少内容', '请输入要解析的题目内容');
        return;
      }
      abortActiveParse();
      const requestId = parseRequestIdRef.current;
      const isStale = () => parseRequestIdRef.current !== requestId;
      const controller = new AbortController();
      parseAbortRef.current = controller;

      setParsing(true);
      setStreamProgress(null);
      setError(null);
      setParsedQuestions([]);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);
      try {
        const result = await streamParseQuestions({
          content: text,
          abortSignal: controller.signal,
          onQuestion: (question) => {
            if (isStale()) return;
            setParsedQuestions((prev) => [...prev, attachDraftUid(question)]);
          },
          onProgress: (progress) => {
            if (isStale()) return;
            setStreamProgress(progress);
          },
        });
        if (isStale()) return;
        const chunkErrors = result.chunkErrors;
        if (result.aborted) {
          if (result.questions.length > 0) {
            toast.info(`已停止解析，保留已识别的 ${result.questions.length} 道题目`);
          } else {
            toast.info('已停止解析');
          }
          return;
        }
        if (result.questions.length > 0) {
          if (chunkErrors.length > 0) {
            setParseWarnings({
              source: 'ai',
              questionCount: result.questions.length,
              chunkErrors,
              chunks: result.chunks,
            });
          }
        } else if (chunkErrors.length > 0) {
          const messages = chunkErrors
            .map(
              (item) => `第 ${Number(item.chunkIndex) + 1} 个片段：${item.message || '解析失败'}`,
            )
            .join('\n');
          showError('AI 解析失败', `未能识别出有效的题目。\n${messages}`);
        } else {
          showError('AI 解析失败', '未能识别出有效的题目，请检查输入内容格式');
        }
      } catch (err) {
        if (isStale()) return;
        showError('AI 解析失败', err instanceof Error ? err.message : 'AI 解析失败，请稍后重试');
      } finally {
        if (!isStale()) {
          if (parseAbortRef.current === controller) {
            parseAbortRef.current = null;
          }
          setParsing(false);
          setStreamProgress(null);
        }
      }
    },
    [abortActiveParse, hasApiKey, showError],
  );

  const parseAiImages = useCallback(
    async (images: AttachedImportImage[], extraText?: string) => {
      if (!hasApiKey) {
        showError('无法解析', '请先在系统设置中配置 API Key');
        return;
      }
      if (images.length === 0) {
        showError('缺少图片', '请先上传至少一张题目图片');
        return;
      }
      abortActiveParse();
      const requestId = parseRequestIdRef.current;
      const isStale = () => parseRequestIdRef.current !== requestId;
      const controller = new AbortController();
      parseAbortRef.current = controller;

      setParsing(true);
      setStreamProgress(null);
      setError(null);
      setParsedQuestions([]);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);
      try {
        const payload: AiImageInput[] = images.map((img) => ({
          mimeType: img.mimeType,
          data: img.dataUrl,
          name: img.name,
        }));
        const result = await streamParseQuestionsFromImages({
          images: payload,
          extraText: extraText?.trim() ? extraText.trim() : null,
          abortSignal: controller.signal,
          onQuestion: (question) => {
            if (isStale()) return;
            setParsedQuestions((prev) => [...prev, attachDraftUid(question)]);
          },
          onProgress: (progress) => {
            if (isStale()) return;
            setStreamProgress(progress);
          },
        });
        if (isStale()) return;
        const chunkErrors = result.chunkErrors;
        if (result.aborted) {
          if (result.questions.length > 0) {
            toast.info(`已停止 OCR 解析，保留已识别的 ${result.questions.length} 道题目`);
          } else {
            toast.info('已停止 OCR 解析');
          }
          return;
        }
        if (result.questions.length > 0) {
          if (chunkErrors.length > 0) {
            setParseWarnings({
              source: 'ai',
              questionCount: result.questions.length,
              chunkErrors,
              chunks: result.chunks,
            });
          }
        } else if (chunkErrors.length > 0) {
          const messages = chunkErrors
            .map(
              (item) => `第 ${Number(item.chunkIndex) + 1} 批图片：${item.message || '识别失败'}`,
            )
            .join('\n');
          showError('图片 OCR 解析失败', `未能从图片中识别出有效的题目。\n${messages}`);
        } else {
          showError('图片 OCR 解析失败', '未能从图片中识别出有效的题目，请确认图片清晰度后重试');
        }
      } catch (err) {
        if (isStale()) return;
        showError(
          '图片 OCR 解析失败',
          err instanceof Error ? err.message : '图片 OCR 解析失败，请稍后重试',
        );
      } finally {
        if (!isStale()) {
          if (parseAbortRef.current === controller) {
            parseAbortRef.current = null;
          }
          setParsing(false);
          setStreamProgress(null);
        }
      }
    },
    [abortActiveParse, hasApiKey, showError],
  );

  const handleParse = () => {
    const trimmedInstruction = aiInstruction.trim();
    if (attachedImages.length > 0) {
      const extraParts: string[] = [];
      if (trimmedInstruction) extraParts.push(trimmedInstruction);
      if (inputText.trim()) extraParts.push(inputText.trim());
      void parseAiImages(attachedImages, extraParts.join('\n\n'));
      return;
    }
    const finalText =
      loadedFile?.mode === 'ai' && trimmedInstruction
        ? `【用户解析要求】\n${trimmedInstruction}\n\n【待解析文件内容】\n${inputText}`
        : inputText;
    void parseAiText(finalText);
  };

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
              id: `img-${Date.now()}-${++uidCounter}`,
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
    [showError],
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
            id: `img-${Date.now()}-${++uidCounter}`,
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
    [showError],
  );

  const handleRemoveImage = useCallback((id: string) => {
    setAttachedImages((prev) => prev.filter((item) => item.id !== id));
  }, []);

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
            id: `doc-img-${Date.now()}-${++uidCounter}`,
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
    [],
  );

  const loadAiFilePath = useCallback(
    async (filePath: string) => {
      setError(null);
      setInputText('');
      setParsedQuestions([]);
      setImportResult(null);
      const fileName = filePath.split(/[/\\]/).pop() || filePath;
      if (isOfficeOrPdfFileName(fileName)) {
        setExtractingFile(true);
        try {
          const extracted = await api.document.extractFile(filePath);
          applyExtractedAiDocument(fileName, extracted, { path: filePath });
        } catch (err) {
          showError('解析文档失败', err instanceof Error ? err.message : '解析文档失败');
        } finally {
          setExtractingFile(false);
        }
        return;
      }

      try {
        const content = await api.file.readText(filePath);
        setInputText(content);
        setLoadedFile({
          mode: 'ai',
          name: fileName,
          path: filePath,
          size: new Blob([content]).size,
        });
        setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
        setShowFileRawEditor(false);
      } catch (err) {
        showError('读取文件失败', err instanceof Error ? err.message : '读取文件失败');
      }
    },
    [applyExtractedAiDocument, showError],
  );

  const handleRemoveQuestion = (uid: string) => {
    setParsedQuestions((prev) => prev.filter((item) => item._uid !== uid));
  };

  const handleUpdateQuestion = (uid: string, updated: Partial<CreateQuestionInput>) => {
    setParsedQuestions((prev) =>
      prev.map((item) =>
        item._uid === uid
          ? {
              ...item,
              ...updated,
              _importError: undefined,
            }
          : item,
      ),
    );
  };

  const handleImport = async () => {
    if (!selectedBankId) {
      showError('未选择目标题库', '请先在右侧顶部选择要导入的目标题库');
      return;
    }
    if (parsedQuestions.length === 0) {
      showError('无可导入题目', '请先解析生成题目列表');
      return;
    }
    setImporting(true);
    setError(null);
    setImportResult(null);
    try {
      const payload: CreateQuestionInput[] = parsedQuestions.map(
        ({ _uid: _ignoredUid, _importError: _ignoredErr, ...rest }) => rest,
      );
      const result = await api.question.createBatch(selectedBankId, payload);
      const successCount = result.success || 0;
      const failCount = result.failed || 0;
      const errors = Array.isArray(result.errors) ? result.errors : [];
      setImportResult(result);

      if (successCount > 0) {
        if (failCount === 0) {
          setParsedQuestions([]);
          if (mode === 'ai') {
            setInputText('');
            setAttachedImages([]);
            setAiInstruction('');
          }
          if (mode === 'json') setJsonInput('');
          if (mode === 'toml') setTomlInput('');
          setLoadedFile((prev) => (prev?.mode === mode ? null : prev));
          setShowFileRawEditor(false);
        } else {
          const errorMap = new Map<number, string>();
          errors.forEach((e: ParseError) => {
            if (typeof e.index === 'number') {
              errorMap.set(e.index, e.message || '导入失败');
            }
          });
          // 保留失败题目并将报错直接绑定在题目卡片上，不再依赖过滤后的旧序号
          setParsedQuestions((prev) =>
            prev.flatMap((q, idx): ParsedQuestionDraft[] => {
              const errMsg = errorMap.get(idx);
              return errMsg !== undefined ? [{ ...q, _importError: errMsg }] : [];
            }),
          );
        }
        void qc.invalidateQueries({ queryKey: ['questions', selectedBankId] });
        void qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() });
        void qc.invalidateQueries({ queryKey: ['dashboard'] });
        void fetchBanks();
      } else if (errors.length > 0) {
        const errorMap = new Map<number, string>();
        errors.forEach((e: ParseError) => {
          if (typeof e.index === 'number') {
            errorMap.set(e.index, e.message || '导入失败');
          }
        });
        setParsedQuestions((prev) =>
          prev.map((q, idx) => (errorMap.has(idx) ? { ...q, _importError: errorMap.get(idx) } : q)),
        );
      }
    } catch (err) {
      showError('导入失败', err instanceof Error ? err.message : '导入失败');
    } finally {
      setImporting(false);
    }
  };

  // 仅清空当前模式的输入与预览结果，不误清其他模式未导入的内容
  const handleClearCurrent = () => {
    if (mode === 'ai') {
      setInputText('');
      setAttachedImages([]);
      setAiInstruction('');
    }
    if (mode === 'json') setJsonInput('');
    if (mode === 'toml') setTomlInput('');
    setLoadedFile((prev) => (prev?.mode === mode ? null : prev));
    setShowFileRawEditor(false);
    setParsedQuestions([]);
    setError(null);
    setImportResult(null);
    setParseWarnings(null);
    setShowParseWarnings(false);
  };

  const parseJsonText = useCallback(
    (text: string) => {
      if (!text.trim()) {
        showError('缺少内容', '请输入 JSON 格式的题目数据');
        return;
      }
      setError(null);
      setParsedQuestions([]);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);
      try {
        let data = JSON.parse(text.trim());
        if (!Array.isArray(data)) data = [data];

        const questions: CreateQuestionInput[] = (data as RawJsonQuestion[]).map((item, index) => {
          const type = item.type || item.题型 || 'short';
          const content = String(item.content || item.题目 || item.question || '');
          const answer = item.answer ?? item.答案 ?? '';
          const analysis = String(item.analysis || item.解析 || '');
          const options = item.options || item.选项 || null;
          const normalizedType = JSON_TYPE_MAP[String(type)] || 'short';
          if (!content) throw new Error(`第 ${index + 1} 道题目缺少题目内容`);

          let normalizedOptions = null;
          if (options && (normalizedType === 'single' || normalizedType === 'multiple')) {
            if (Array.isArray(options)) {
              normalizedOptions = options.map((opt, i) => {
                if (typeof opt === 'string') {
                  const match = opt.match(/^([A-Z])[.、．]\s*(.+)$/);
                  return match
                    ? { id: match[1], text: match[2] }
                    : { id: String.fromCharCode(65 + i), text: opt };
                }
                return opt as { id: string; text: string };
              });
            }
          }

          let normalizedAnswer = String(answer ?? '');
          if (normalizedType === 'multiple') normalizedAnswer = normalizeChoiceAnswer(answer, true);
          if (normalizedType === 'single') normalizedAnswer = normalizeChoiceAnswer(answer, false);
          if (normalizedType === 'fill') {
            const blankCount = countFillBlanks(content);
            if (blankCount === 0) throw new Error(`第 ${index + 1} 道填空题题干必须包含空栏标记`);
            if (Array.isArray(answer)) {
              normalizedAnswer = answer.join('|');
            } else if (typeof answer === 'string' && blankCount > 1 && !answer.includes('|')) {
              normalizedAnswer = answer.replace(/[,，、;；]+/g, '|');
            }
            const answerCount = normalizedAnswer.split('|').length;
            if (answerCount !== blankCount) {
              throw new Error(
                `第 ${index + 1} 道填空题答案数量(${answerCount})与空栏数量(${blankCount})不匹配`,
              );
            }
          }
          if (normalizedType === 'boolean') normalizedAnswer = normalizeBooleanAnswer(answer);

          return {
            type: normalizedType,
            content,
            answer: normalizedAnswer,
            analysis,
            ...(normalizedOptions && { options: normalizedOptions }),
          };
        });

        if (questions.length === 0) {
          showError('JSON 解析失败', '未能解析出有效的题目');
          return;
        }
        setParsedQuestions(attachDraftUids(questions));
      } catch (err) {
        if (err instanceof SyntaxError) {
          showError('JSON 语法错误', `JSON 格式不正确：${err.message}`);
        } else {
          showError('JSON 解析失败', err instanceof Error ? err.message : '解析失败');
        }
      }
    },
    [showError],
  );

  const handleJsonParse = () => parseJsonText(jsonInput);

  const parseTomlText = useCallback(
    (text: string) => {
      setError(null);
      setParsedQuestions([]);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);
      try {
        setParsedQuestions(attachDraftUids(parseTomlQuestions(text)));
      } catch (err) {
        showError('TOML 解析失败', err instanceof Error ? err.message : '解析失败');
      }
    },
    [showError],
  );

  const handleTomlParse = () => parseTomlText(tomlInput);

  const parseTomlFilePath = useCallback(
    async (filePath: string) => {
      const fileName = filePath.split(/[/\\]/).pop() || filePath;
      setLoadedFile({ mode: 'toml', name: fileName, path: filePath });
      setShowFileRawEditor(false);
      setParsing(true);
      setError(null);
      setParsedQuestions([]);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);
      try {
        const [result, rawText] = await Promise.all([
          api.toml.parseFile(filePath),
          api.file.readText(filePath).catch(() => ''),
        ]);
        if (rawText) {
          setTomlInput(rawText);
          setLoadedFile({
            mode: 'toml',
            name: fileName,
            path: filePath,
            size: new Blob([rawText]).size,
          });
        }
        const errors = Array.isArray(result.errors) ? result.errors : [];
        if (result.valid.length > 0) {
          setParsedQuestions(attachDraftUids(result.valid));
          if (errors.length > 0) {
            setParseWarnings({
              source: 'toml',
              questionCount: result.valid.length,
              chunkErrors: errors.map((item, index) => ({
                chunkIndex: Math.max(Number(item.row ?? index + 1) - 1, 0),
                message: item.field ? `${item.field}：${item.message}` : item.message,
              })),
            });
          }
        } else if (errors.length > 0) {
          showError(
            'TOML 解析失败',
            errors
              .map(
                (item, index) =>
                  `第 ${item.row ?? index + 1} 道${item.field ? `，${item.field}` : ''}：${item.message}`,
              )
              .join('\n'),
          );
        } else {
          showError('TOML 解析失败', '未能解析出有效的题目');
        }
      } catch (err) {
        showError('TOML 解析失败', err instanceof Error ? err.message : '解析 TOML 文件失败');
      } finally {
        setParsing(false);
      }
    },
    [showError],
  );

  const handleSelectLocalFile = useCallback(
    async (file: File) => {
      const lowerName = file.name.toLowerCase();
      if (mode === 'ai' && (file.type.startsWith('image/') || isImageFileName(lowerName))) {
        await handleAddImageFiles([file]);
        return;
      }

      const matched =
        mode === 'json'
          ? lowerName.endsWith('.json')
          : mode === 'toml'
            ? lowerName.endsWith('.toml')
            : isAiImportDocumentOrTextFileName(lowerName);

      if (!matched) {
        showError(
          '文件格式不匹配',
          mode === 'json'
            ? '请选择 .json 文件'
            : mode === 'toml'
              ? '请选择 .toml 文件'
              : '请选择 Word (.docx/.doc)、PDF (.pdf)、Excel (.xlsx/.xls)、.md / .txt 或图片文件',
        );
        return;
      }

      setError(null);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);

      if (mode === 'ai' && isOfficeOrPdfFileName(lowerName)) {
        if (file.size > MAX_DOCUMENT_BYTES) {
          showError('文件过大', `文档「${file.name}」超过 30 MB 上限，请拆分后再上传`);
          return;
        }
        setExtractingFile(true);
        setParsedQuestions([]);
        try {
          const dataBase64 = await readFileAsBase64(file);
          const extracted = await api.document.extractBytes(file.name, dataBase64);
          applyExtractedAiDocument(file.name, extracted, { size: file.size });
        } catch (err) {
          showError('解析文档失败', err instanceof Error ? err.message : '解析文档失败');
        } finally {
          setExtractingFile(false);
        }
        return;
      }

      try {
        const content = await file.text();
        setLoadedFile({ mode, name: file.name, size: file.size });
        setShowFileRawEditor(false);
        if (mode === 'json') {
          setJsonInput(content);
          parseJsonText(content);
        } else if (mode === 'toml') {
          setTomlInput(content);
          parseTomlText(content);
        } else {
          setInputText(content);
          setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
        }
      } catch (err) {
        showError('读取文件失败', err instanceof Error ? err.message : '读取文件失败');
      }
    },
    [applyExtractedAiDocument, handleAddImageFiles, mode, parseJsonText, parseTomlText, showError],
  );

  const loadJsonFilePath = useCallback(
    async (filePath: string) => {
      setError(null);
      setJsonInput('');
      setParsedQuestions([]);
      setImportResult(null);
      try {
        const content = await api.file.readText(filePath);
        const fileName = filePath.split(/[/\\]/).pop() || filePath;
        setJsonInput(content);
        setLoadedFile({
          mode: 'json',
          name: fileName,
          path: filePath,
          size: new Blob([content]).size,
        });
        setShowFileRawEditor(false);
        parseJsonText(content);
      } catch (err) {
        showError('读取 JSON 文件失败', err instanceof Error ? err.message : '读取 JSON 文件失败');
      }
    },
    [parseJsonText, showError],
  );

  // 窗口失焦时兜底清理拖拽状态，杜绝浮层滞留
  useEffect(() => {
    const resetDrag = () => {
      setDraggingTomlFile(false);
      setDraggingFilePaths([]);
      setDragPosition(null);
      setDraggingOverEditor(false);
    };
    window.addEventListener('blur', resetDrag);
    return () => window.removeEventListener('blur', resetDrag);
  }, []);

  const draggingFirstPath = draggingFilePaths[0] ?? null;

  useEffect(() => {
    if (!draggingFirstPath) return;
    let cancelled = false;
    void api.icon
      .getFileIcon(draggingFirstPath)
      .then((b64) => {
        if (!cancelled) {
          setFileIconState({ path: draggingFirstPath, url: `data:image/png;base64,${b64}` });
        }
      })
      .catch(() => {
        if (!cancelled) setFileIconState(null);
      });
    return () => {
      cancelled = true;
    };
  }, [draggingFirstPath]);

  const fileIconUrl =
    draggingFirstPath && fileIconState?.path === draggingFirstPath ? fileIconState.url : null;

  const loadedFileIconKey = loadedFile ? (loadedFile.path ?? loadedFile.name) : null;

  useEffect(() => {
    if (!loadedFileIconKey) return;
    let cancelled = false;
    void api.icon
      .getFileIcon(loadedFileIconKey)
      .then((b64) => {
        if (!cancelled && b64) {
          setLoadedFileIconState({
            key: loadedFileIconKey,
            url: `data:image/png;base64,${b64}`,
          });
        }
      })
      .catch(() => {
        if (!cancelled) {
          setLoadedFileIconState((prev) => (prev?.key === loadedFileIconKey ? null : prev));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [loadedFileIconKey]);

  const loadedFileIconUrl =
    loadedFileIconKey && loadedFileIconState?.key === loadedFileIconKey
      ? loadedFileIconState.url
      : null;

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;

    void import('@tauri-apps/api/webview')
      .then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload;
          const dpr = window.devicePixelRatio || 1;
          const checkOver = (rawX: number, rawY: number) => {
            if (!dropZoneRef?.current) return true;
            const r = dropZoneRef.current.getBoundingClientRect();
            const x = rawX / dpr;
            const y = rawY / dpr;
            return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
          };
          if (payload.type === 'enter') {
            setDraggingFilePaths(payload.paths ?? []);
            setDraggingTomlFile(true);
            setDragPosition({ x: payload.position.x / dpr, y: payload.position.y / dpr });
            setDraggingOverEditor(checkOver(payload.position.x, payload.position.y));
            return;
          }
          if (payload.type === 'over') {
            setDraggingTomlFile(true);
            setDragPosition({ x: payload.position.x / dpr, y: payload.position.y / dpr });
            setDraggingOverEditor(checkOver(payload.position.x, payload.position.y));
            return;
          }
          if (payload.type === 'leave') {
            setDraggingTomlFile(false);
            setDraggingFilePaths([]);
            setDragPosition(null);
            setDraggingOverEditor(false);
            return;
          }

          const overEditor = checkOver(payload.position.x, payload.position.y);
          setDraggingTomlFile(false);
          setDraggingFilePaths([]);
          setDragPosition(null);
          setDraggingOverEditor(false);

          // 先判断是否松手在左侧投放区内，再做格式校验，避免用户拖出取消还弹报错
          if (!overEditor) {
            return;
          }

          if (mode === 'ai') {
            const imagePaths = selectAiImageDropPaths(payload.paths);
            if (imagePaths.length > 0) {
              void handleLoadImagePaths(imagePaths);
              return;
            }
          }

          const filePath =
            mode === 'json'
              ? selectJsonDropPath(payload.paths)
              : mode === 'ai'
                ? selectAiDropPath(payload.paths)
                : selectTomlDropPath(payload.paths);
          if (!filePath) {
            showError(
              '文件格式不匹配',
              mode === 'json'
                ? '请拖入 .json 文件'
                : mode === 'ai'
                  ? '请拖入 Word (.docx/.doc)、PDF (.pdf)、Excel (.xlsx/.xls)、图片或 .md / .txt 文件'
                  : '请拖入 .toml 文件',
            );
            return;
          }

          if (mode === 'json') {
            void loadJsonFilePath(filePath);
          } else if (mode === 'ai') {
            void loadAiFilePath(filePath);
          } else {
            void parseTomlFilePath(filePath);
          }
        }),
      )
      .then((cleanup) => {
        if (cancelled) cleanup();
        else unlisten = cleanup;
      })
      .catch((err) => {
        console.warn('初始化文件拖拽监听失败:', err);
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [
    mode,
    dropZoneRef,
    parseTomlFilePath,
    loadJsonFilePath,
    loadAiFilePath,
    handleLoadImagePaths,
    showError,
  ]);

  const handleInputTextChange = (val: string) => {
    setInputText(val);
    setLoadedFile((prev) => (prev?.mode === 'ai' ? null : prev));
  };

  const handleJsonInputChange = (val: string) => {
    setJsonInput(val);
    setLoadedFile((prev) => (prev?.mode === 'json' ? null : prev));
  };

  const handleTomlInputChange = (val: string) => {
    setTomlInput(val);
    setLoadedFile((prev) => (prev?.mode === 'toml' ? null : prev));
  };

  const handleModeChange = (nextMode: ImportMode) => {
    if (nextMode === 'ai' && !hasApiKey) return;
    setMode(nextMode);
    setError(null);
    setImportResult(null);
    setParseWarnings(null);
    setShowParseWarnings(false);
  };

  const handleRemoveLoadedFile = useCallback(() => {
    if (mode === 'ai') {
      setInputText('');
      setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
    }
    if (mode === 'json') setJsonInput('');
    if (mode === 'toml') setTomlInput('');
    setLoadedFile((prev) => (prev?.mode === mode ? null : prev));
    setShowFileRawEditor(false);
  }, [mode]);

  const applyExternalQuestions = useCallback(
    (items: CreateQuestionInput[], options: { append: boolean }) => {
      const current = parsedQuestionsRef.current;
      const result = mergeQuestionsWithDedup(current, items, options.append);
      const nextDrafts = options.append
        ? [...current, ...attachDraftUids(result.merged.slice(current.length))]
        : attachDraftUids(result.merged);
      parsedQuestionsRef.current = nextDrafts;
      setError(null);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);
      setParsedQuestions(nextDrafts);
      return { addedCount: result.addedCount, skippedCount: result.skippedCount };
    },
    [],
  );

  return {
    banks,
    selectedBankId,
    setSelectedBankId,
    mode,
    inputText,
    setInputText: handleInputTextChange,
    jsonInput,
    setJsonInput: handleJsonInputChange,
    tomlInput,
    setTomlInput: handleTomlInputChange,
    loadedFile,
    loadedFileIconUrl,
    showFileRawEditor,
    setShowFileRawEditor,
    attachedImages,
    aiInstruction,
    setAiInstruction,
    handleAddImageFiles,
    handleRemoveImage,
    handleRemoveLoadedFile,
    draggingTomlFile,
    draggingOverEditor,
    draggingFilePaths,
    dragPosition,
    fileIconUrl,
    extractingFile,
    parsing,
    streamProgress,
    parsedQuestions,
    error,
    importing,
    importResult,
    hasApiKey,
    apiChecked,
    parseWarnings,
    showParseWarnings,
    setShowParseWarnings,
    handleParse,
    handleStopParsing,
    handleRemoveQuestion,
    handleUpdateQuestion,
    handleImport,
    handleClearCurrent,
    handleJsonParse,
    handleTomlParse,
    handleSelectLocalFile,
    handleModeChange,
    applyExternalQuestions,
    parseAiText,
  };
};
