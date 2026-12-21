import { useCallback, useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type { AiImageInput, CreateQuestionInput, ImportResult, ParseError } from '../../../api';
import {
  MAX_DOCUMENT_BYTES,
  isAiImportDocumentOrTextFileName,
  isOfficeOrPdfFileName,
  readFileAsBase64,
} from '../../../lib/documentUpload';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import {
  streamParseQuestions,
  streamParseQuestionsFromImages,
  type StreamParseProgress,
} from '../../../entities/ai/importStream';
import { mergeQuestionsWithDedup, type ParseChunkError } from '../../../lib/questionNormalize';
import type { AttachedImportImage } from '../utils/importAttachments';
import { parseJsonQuestionsText } from '../utils/jsonImport';
import { isImageFileName } from '../utils/tomlFileDrop';
import {
  detectStructuredImportFormat,
  parseTomlQuestions,
  type StructuredImportFormat,
} from '../utils/tomlImport';
import { syncBankKnowledgeInBackground } from '../../../entities/knowledge/autoClassify';
import { useAiImportAttachments } from './useAiImportAttachments';
import { useAiImportDragDrop } from './useAiImportDragDrop';

export type { AttachedImportImage };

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
  const [loadedFile, setLoadedFile] = useState<LoadedImportFile | null>(null);
  const [showFileRawEditor, setShowFileRawEditor] = useState(false);
  const [attachedImages, setAttachedImages] = useState<AttachedImportImage[]>([]);
  const [aiInstruction, setAiInstruction] = useState('');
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

  const detectedStructuredFormat: StructuredImportFormat | null =
    attachedImages.length > 0
      ? null
      : detectStructuredImportFormat(inputText, loadedFile?.structuredFormat);

  const handleParse = () => {
    const trimmedInstruction = aiInstruction.trim();
    if (attachedImages.length > 0) {
      const extraParts: string[] = [];
      if (trimmedInstruction) extraParts.push(trimmedInstruction);
      if (inputText.trim()) extraParts.push(inputText.trim());
      void parseAiImages(attachedImages, extraParts.join('\n\n'));
      return;
    }
    if (detectedStructuredFormat === 'json') {
      parseJsonText(inputText);
      return;
    }
    if (detectedStructuredFormat === 'toml') {
      parseTomlText(inputText);
      return;
    }
    const finalText =
      loadedFile?.mode === 'ai' && trimmedInstruction
        ? `【用户解析要求】\n${trimmedInstruction}\n\n【待解析文件内容】\n${inputText}`
        : inputText;
    void parseAiText(finalText);
  };

  const { handleAddImageFiles, handleLoadImagePaths, handleRemoveImage, applyExtractedAiDocument } =
    useAiImportAttachments({
      setAttachedImages,
      setInputText,
      setLoadedFile,
      setShowFileRawEditor,
      setError,
      setImportResult,
      showError,
    });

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
        void qc.invalidateQueries({ queryKey: queryKeys.questions.byBank(selectedBankId) });
        void qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() });
        void qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() });
        void fetchBanks();
        void syncBankKnowledgeInBackground(selectedBankId);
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
        const questions = parseJsonQuestionsText(text);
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

  const parseTomlFilePath = useCallback(
    async (filePath: string) => {
      const fileName = filePath.split(/[/\\]/).pop() || filePath;
      setLoadedFile({
        mode: 'ai',
        name: fileName,
        path: filePath,
        summary: 'TOML 题目数据',
        structuredFormat: 'toml',
      });
      setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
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
          setInputText(rawText);
          setLoadedFile({
            mode: 'ai',
            name: fileName,
            path: filePath,
            size: new Blob([rawText]).size,
            summary: 'TOML 题目数据',
            structuredFormat: 'toml',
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
      if (file.type.startsWith('image/') || isImageFileName(lowerName)) {
        await handleAddImageFiles([file]);
        return;
      }

      if (!isAiImportDocumentOrTextFileName(lowerName)) {
        showError(
          '文件格式不匹配',
          '请选择 Word (.docx/.doc)、PDF (.pdf)、Excel (.xlsx/.xls)、.json / .toml / .md / .txt 或图片文件',
        );
        return;
      }

      setError(null);
      setImportResult(null);
      setParseWarnings(null);
      setShowParseWarnings(false);

      if (isOfficeOrPdfFileName(lowerName)) {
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
        setInputText(content);
        setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
        setShowFileRawEditor(false);
        if (lowerName.endsWith('.json')) {
          setLoadedFile({
            mode: 'ai',
            name: file.name,
            size: file.size,
            summary: 'JSON 题目数据',
            structuredFormat: 'json',
          });
          parseJsonText(content);
        } else if (lowerName.endsWith('.toml')) {
          setLoadedFile({
            mode: 'ai',
            name: file.name,
            size: file.size,
            summary: 'TOML 题目数据',
            structuredFormat: 'toml',
          });
          parseTomlText(content);
        } else {
          setLoadedFile({ mode: 'ai', name: file.name, size: file.size });
        }
      } catch (err) {
        showError('读取文件失败', err instanceof Error ? err.message : '读取文件失败');
      }
    },
    [applyExtractedAiDocument, handleAddImageFiles, parseJsonText, parseTomlText, showError],
  );

  const loadJsonFilePath = useCallback(
    async (filePath: string) => {
      setError(null);
      setInputText('');
      setParsedQuestions([]);
      setImportResult(null);
      try {
        const content = await api.file.readText(filePath);
        const fileName = filePath.split(/[/\\]/).pop() || filePath;
        setInputText(content);
        setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
        setLoadedFile({
          mode: 'ai',
          name: fileName,
          path: filePath,
          size: new Blob([content]).size,
          summary: 'JSON 题目数据',
          structuredFormat: 'json',
        });
        setShowFileRawEditor(false);
        parseJsonText(content);
      } catch (err) {
        showError('读取 JSON 文件失败', err instanceof Error ? err.message : '读取 JSON 文件失败');
      }
    },
    [parseJsonText, showError],
  );

  const loadAiFilePath = useCallback(
    async (filePath: string) => {
      setError(null);
      setInputText('');
      setParsedQuestions([]);
      setImportResult(null);
      const fileName = filePath.split(/[/\\]/).pop() || filePath;
      const lowerName = fileName.toLowerCase();
      if (lowerName.endsWith('.json')) {
        await loadJsonFilePath(filePath);
        return;
      }
      if (lowerName.endsWith('.toml')) {
        await parseTomlFilePath(filePath);
        return;
      }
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
    [applyExtractedAiDocument, loadJsonFilePath, parseTomlFilePath, showError],
  );

  const loadedFileIconKey = loadedFile ? (loadedFile.path ?? loadedFile.name) : null;

  const {
    draggingTomlFile,
    draggingOverEditor,
    draggingFilePaths,
    dragPosition,
    fileIconUrl,
    loadedFileIconUrl,
  } = useAiImportDragDrop({
    mode,
    dropZoneRef,
    loadedFileIconKey,
    onLoadImagePaths: handleLoadImagePaths,
    onLoadAiFilePath: loadAiFilePath,
    onError: showError,
  });

  const handleInputTextChange = (val: string) => {
    setInputText(val);
    setLoadedFile((prev) => {
      if (!prev || prev.mode !== 'ai') return prev;
      if (!val.trim()) return null;
      // 编辑已载入的 JSON / TOML 原文时保留格式标记，确保本地解析与报错提示准确
      return prev.structuredFormat ? prev : null;
    });
  };

  const handleModeChange = (nextMode: ImportMode) => {
    setMode(nextMode);
    setError(null);
    setImportResult(null);
    setParseWarnings(null);
    setShowParseWarnings(false);
  };

  const handleRemoveLoadedFile = useCallback(() => {
    setInputText('');
    setAttachedImages((prev) => prev.filter((item) => !item.fromDocument));
    setLoadedFile((prev) => (prev?.mode === 'ai' ? null : prev));
    setShowFileRawEditor(false);
  }, []);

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
    detectedStructuredFormat,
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
    handleSelectLocalFile,
    handleModeChange,
    applyExternalQuestions,
    parseAiText,
  };
};
