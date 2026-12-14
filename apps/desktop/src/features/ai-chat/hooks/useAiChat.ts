import { useCallback, useEffect, useRef, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type {
  AiChatContextOptions,
  AiFileAttachment,
  AiImageInput,
  AiMessage,
  ChatHistory,
  DocumentExtractResult,
  Prompt,
} from '../../../api';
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
import { streamAiChat, type AiChatToolTrace } from '../../ai-sdk/chatStream';
import type { AiConfigView } from '../utils/providers';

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

type FailedPayload = {
  text: string;
  images: ChatAttachedImage[];
  files: ChatAttachedFile[];
};

const MAX_CHAT_IMAGES = 6;
const MAX_CHAT_FILES = 5;

let attachmentUid = 0;

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

const inferImageMime = (name: string, fallbackType?: string): string => {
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
      if (typeof reader.result === 'string') resolve(reader.result);
      else reject(new Error('无法读取图片内容'));
    };
    reader.onerror = () => reject(new Error('读取图片失败'));
    reader.readAsDataURL(file);
  });

const normalizeHistoryMessages = (value: unknown): AiMessage[] =>
  Array.isArray(value)
    ? value
        .filter(
          (item): item is AiMessage =>
            Boolean(item) && typeof item.role === 'string' && typeof item.content === 'string',
        )
        .map((item) => ({
          role: item.role,
          content: item.content,
          ...(Array.isArray(item.images) && item.images.length > 0 ? { images: item.images } : {}),
          ...(Array.isArray(item.files) && item.files.length > 0 ? { files: item.files } : {}),
        }))
    : [];

const estimateDataUrlBytes = (dataUrl: string): number | undefined => {
  const commaIdx = dataUrl.indexOf(',');
  if (commaIdx < 0) return undefined;
  const b64Len = dataUrl.length - commaIdx - 1;
  return Math.max(0, Math.floor((b64Len * 3) / 4));
};

const fetchDesktopIconUrl = async (fileKey: string): Promise<string | null> => {
  try {
    const b64 = await api.icon.getFileIcon(fileKey);
    return b64 ? `data:image/png;base64,${b64}` : null;
  } catch {
    return null;
  }
};

export const useAiChat = () => {
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [input, setInput] = useState('');
  const [attachedImages, setAttachedImages] = useState<ChatAttachedImage[]>([]);
  const [attachedFiles, setAttachedFiles] = useState<ChatAttachedFile[]>([]);
  const [extractingFiles, setExtractingFiles] = useState(false);
  const [draggingFiles, setDraggingFiles] = useState(false);
  const [loading, setLoading] = useState(false);
  const [streamingContent, setStreamingContent] = useState('');
  const [streamingReasoning, setStreamingReasoning] = useState('');
  const [streamingToolTraces, setStreamingToolTraces] = useState<AiChatToolTrace[]>([]);
  const [messageToolTraces, setMessageToolTraces] = useState<Record<number, AiChatToolTrace[]>>({});
  const [error, setError] = useState('');
  const [lastFailedPayload, setLastFailedPayload] = useState<FailedPayload | null>(null);
  const [prompts, setPrompts] = useState<Prompt[]>([]);
  const [selectedPrompt, setSelectedPrompt] = useState<Prompt | null>(null);
  const [showPromptDropdown, setShowPromptDropdown] = useState(false);
  const [chatHistoryList, setChatHistoryList] = useState<ChatHistory[]>([]);
  const [currentChatId, setCurrentChatId] = useState<number | null>(null);
  const [showHistory, setShowHistory] = useState(false);
  const [scrolledUp, setScrolledUp] = useState(false);
  const showScrollBottom = messages.length > 0 && scrolledUp;

  const { data: apiConfigData, isFetched: apiConfigLoaded } = useQuery({
    queryKey: queryKeys.settings.apiConfig(),
    queryFn: () => api.settings.getApiConfig(),
  });

  const aiConfig: AiConfigView = {
    provider: apiConfigData?.provider || 'custom',
    modelId: apiConfigData?.modelId || '',
  };
  const hasApiKey = apiConfigLoaded
    ? Boolean(apiConfigData?.hasApiKey || apiConfigData?.apiKey)
    : true;

  const messagesEndRef = useRef<HTMLDivElement>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const dropdownRef = useRef<HTMLDivElement>(null);
  const historyRef = useRef<HTMLDivElement>(null);
  const requestIdRef = useRef(0);
  const abortControllerRef = useRef<AbortController | null>(null);
  const isNearBottomRef = useRef(true);
  const forceScrollRef = useRef(false);

  const abortActiveStream = useCallback(() => {
    if (abortControllerRef.current) {
      abortControllerRef.current.abort();
      abortControllerRef.current = null;
    }
  }, []);

  useEffect(() => {
    return () => {
      abortActiveStream();
    };
  }, [abortActiveStream]);

  const loadChatHistory = useCallback(async () => {
    try {
      const list = await api.chatHistory.getAll(50);
      setChatHistoryList(list);
    } catch (err) {
      console.error('加载聊天记录失败:', err);
    }
  }, []);

  useEffect(() => {
    const loadPrompts = async () => {
      try {
        const list = await api.prompt.getAll();
        setPrompts(list);
        if (list.length > 0) {
          const defaultPrompt = list.find((p) => p.isDefault) || list[0];
          setSelectedPrompt(defaultPrompt);
        }
      } catch (err) {
        console.error('加载 Prompt 列表失败:', err);
      }
    };
    void loadPrompts();
  }, []);

  useEffect(() => {
    let cancelled = false;
    void api.chatHistory
      .getAll(50)
      .then((list) => {
        if (!cancelled) setChatHistoryList(list);
      })
      .catch((err) => {
        console.error('加载聊天记录失败:', err);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const scrollToBottom = useCallback((behavior: ScrollBehavior = 'smooth') => {
    messagesEndRef.current?.scrollIntoView({ behavior });
    isNearBottomRef.current = true;
    setScrolledUp(false);
  }, []);

  const handleScroll = useCallback(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
    const nearBottom = distance < 120;
    isNearBottomRef.current = nearBottom;
    setScrolledUp(!nearBottom);
  }, []);

  useEffect(() => {
    if (messages.length === 0) {
      isNearBottomRef.current = true;
      return;
    }
    if (forceScrollRef.current || isNearBottomRef.current) {
      forceScrollRef.current = false;
      messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
    }
  }, [messages, loading, streamingContent, streamingReasoning, streamingToolTraces]);

  useEffect(() => {
    const handleClickOutside = (e: globalThis.MouseEvent) => {
      const target = e.target instanceof Node ? e.target : null;
      if (dropdownRef.current && !dropdownRef.current.contains(target)) {
        setShowPromptDropdown(false);
      }
      if (historyRef.current && !historyRef.current.contains(target)) {
        setShowHistory(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, []);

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

      if (imageBatch.length > 0) {
        await handleAddImages(imageBatch);
      }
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
    let cancelled = false;
    let unlisten: (() => void) | null = null;

    void import('@tauri-apps/api/webview')
      .then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent((event) => {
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
        }),
      )
      .then((cleanup) => {
        if (cancelled) cleanup();
        else unlisten = cleanup;
      })
      .catch(() => {
        // 非 Tauri 环境忽略
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [appendExtractedDocument]);

  const handleRemoveImage = useCallback((id: string) => {
    setAttachedImages((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const handleRemoveFile = useCallback((id: string) => {
    setAttachedFiles((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const saveChatToHistory = async (
    msgs: AiMessage[],
    chatIdAtSend: number | null,
    promptIdAtSend?: number,
  ) => {
    try {
      const firstUserMsg = msgs.find((m) => m.role === 'user');
      let titleSource = firstUserMsg?.content.trim() || '';
      if (!titleSource && firstUserMsg?.files && firstUserMsg.files.length > 0) {
        titleSource = `[文件] ${firstUserMsg.files[0].name}`;
      } else if (!titleSource && firstUserMsg?.images && firstUserMsg.images.length > 0) {
        titleSource = `[图片] ${firstUserMsg.images[0].name || '图片提问'}`;
      }
      const title = titleSource
        ? titleSource.slice(0, 30) + (titleSource.length > 30 ? '...' : '')
        : '新对话';

      if (chatIdAtSend) {
        await api.chatHistory.update(chatIdAtSend, msgs);
      } else {
        const saved = await api.chatHistory.save({
          title,
          messages: msgs,
          promptId: promptIdAtSend,
        });
        setCurrentChatId(saved.id);
      }
      await loadChatHistory();
    } catch (err) {
      console.error('保存聊天记录失败:', err);
      toast.error('保存对话记录失败');
    }
  };

  const sendPayload = async (
    rawContent: string,
    imagesToSend: ChatAttachedImage[],
    filesToSend: ChatAttachedFile[],
  ) => {
    const trimmed = rawContent.trim();
    if (
      (!trimmed && imagesToSend.length === 0 && filesToSend.length === 0) ||
      loading ||
      extractingFiles
    ) {
      return;
    }

    const reqId = ++requestIdRef.current;
    abortActiveStream();
    const controller = new AbortController();
    abortControllerRef.current = controller;

    const chatIdAtSend = currentChatId;
    const promptIdAtSend = selectedPrompt?.id;
    const contextOptionsAtSend: AiChatContextOptions = {
      enabled: true,
      bankId: null,
      includeMatchedQuestions: true,
    };
    const baseMessages = messages;

    const payloadImages: AiImageInput[] = imagesToSend.map((img) => ({
      mimeType: img.mimeType,
      data: img.dataUrl,
      name: img.name,
    }));
    const payloadFiles: AiFileAttachment[] = filesToSend.map((file) => ({
      name: file.name,
      content: file.content,
      size: file.size,
    }));

    const userMessage: AiMessage = {
      role: 'user',
      content: trimmed,
      ...(payloadImages.length > 0 ? { images: payloadImages } : {}),
      ...(payloadFiles.length > 0 ? { files: payloadFiles } : {}),
    };
    const newMessages = [...baseMessages, userMessage];

    forceScrollRef.current = true;
    setMessages(newMessages);
    setInput('');
    setAttachedImages([]);
    setAttachedFiles([]);
    setError('');
    setLastFailedPayload(null);
    setStreamingContent('');
    setStreamingReasoning('');
    setStreamingToolTraces([]);
    setLoading(true);

    try {
      const result = await streamAiChat({
        messages: newMessages,
        promptId: promptIdAtSend,
        contextOptions: contextOptionsAtSend,
        abortSignal: controller.signal,
        onTextDelta: (_delta, accumulated) => {
          if (requestIdRef.current === reqId) {
            setStreamingContent(accumulated);
          }
        },
        onReasoningDelta: (_delta, accumulated) => {
          if (requestIdRef.current === reqId) {
            setStreamingReasoning(accumulated);
          }
        },
        onToolTracesChange: (traces) => {
          if (requestIdRef.current === reqId) {
            setStreamingToolTraces(traces);
          }
        },
      });
      if (requestIdRef.current !== reqId) return;

      if (result.aborted) {
        if (result.content.trim()) {
          const partialAssistant: AiMessage = {
            role: 'assistant',
            content: result.content,
          };
          const finalMessages = [...newMessages, partialAssistant];
          if (result.toolTraces.length > 0) {
            setMessageToolTraces((prev) => ({
              ...prev,
              [finalMessages.length - 1]: result.toolTraces,
            }));
          }
          setMessages(finalMessages);
          await saveChatToHistory(finalMessages, chatIdAtSend, promptIdAtSend);
          toast.info('已停止生成，保留已输出内容');
        } else {
          setMessages(baseMessages);
          setInput(trimmed);
          setAttachedImages(imagesToSend);
          setAttachedFiles(filesToSend);
          toast.info('已停止生成');
        }
        return;
      }

      const assistantMessage: AiMessage = {
        role: 'assistant',
        content: result.content || '抱歉，我无法理解您的问题。',
      };
      const finalMessages = [...newMessages, assistantMessage];
      if (result.toolTraces.length > 0) {
        setMessageToolTraces((prev) => ({
          ...prev,
          [finalMessages.length - 1]: result.toolTraces,
        }));
      }
      setMessages(finalMessages);
      await saveChatToHistory(finalMessages, chatIdAtSend, promptIdAtSend);
    } catch (err) {
      if (requestIdRef.current !== reqId) return;
      setError(errorMessage(err, 'AI 回复失败，请检查配置或网络后重试'));
      setLastFailedPayload({ text: trimmed, images: imagesToSend, files: filesToSend });
      setMessages(baseMessages);
      setInput(trimmed);
      setAttachedImages(imagesToSend);
      setAttachedFiles(filesToSend);
    } finally {
      if (abortControllerRef.current === controller) {
        abortControllerRef.current = null;
      }
      if (requestIdRef.current === reqId) {
        setLoading(false);
        setStreamingContent('');
        setStreamingReasoning('');
        setStreamingToolTraces([]);
        inputRef.current?.focus();
      }
    }
  };

  const handleStop = useCallback(() => {
    abortActiveStream();
  }, [abortActiveStream]);

  const handleSend = () => sendPayload(input, attachedImages, attachedFiles);

  const handleRetry = () => {
    if (!lastFailedPayload || loading) return;
    void sendPayload(lastFailedPayload.text, lastFailedPayload.images, lastFailedPayload.files);
  };

  const dismissError = () => {
    setError('');
    setLastFailedPayload(null);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      void handleSend();
    }
  };

  const applyPromptTemplate = (template: string) => {
    setInput(template);
    setError('');
    window.requestAnimationFrame(() => {
      const el = inputRef.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(template.length, template.length);
    });
  };

  const loadChat = async (chatId: number) => {
    requestIdRef.current += 1;
    abortActiveStream();
    setLoading(false);
    setStreamingContent('');
    setStreamingReasoning('');
    setStreamingToolTraces([]);
    setMessageToolTraces({});
    setError('');
    setLastFailedPayload(null);
    setAttachedImages([]);
    setAttachedFiles([]);
    try {
      const chat = await api.chatHistory.getById(chatId);
      if (chat) {
        forceScrollRef.current = true;
        setMessages(normalizeHistoryMessages(chat.messages));
        setCurrentChatId(chat.id);
        if (chat.promptId && prompts.length > 0) {
          const prompt = prompts.find((p) => p.id === chat.promptId);
          if (prompt) setSelectedPrompt(prompt);
        }
      }
      setShowHistory(false);
    } catch (err) {
      console.error('加载聊天记录失败:', err);
      toast.error('加载历史对话失败');
    }
  };

  const deleteChat = async (chatId: number) => {
    try {
      await api.chatHistory.delete(chatId);
      await loadChatHistory();
      if (chatId === currentChatId) {
        requestIdRef.current += 1;
        abortActiveStream();
        setLoading(false);
        setStreamingContent('');
        setStreamingReasoning('');
        setStreamingToolTraces([]);
        setMessageToolTraces({});
        setMessages([]);
        setCurrentChatId(null);
        setError('');
        setLastFailedPayload(null);
        setAttachedImages([]);
        setAttachedFiles([]);
      }
      toast.success('已删除历史对话');
    } catch (err) {
      console.error('删除聊天记录失败:', err);
      toast.error(errorMessage(err, '删除历史对话失败'));
      throw err;
    }
  };

  const newChat = () => {
    requestIdRef.current += 1;
    abortActiveStream();
    setLoading(false);
    setStreamingContent('');
    setStreamingReasoning('');
    setStreamingToolTraces([]);
    setMessageToolTraces({});
    setMessages([]);
    setCurrentChatId(null);
    setError('');
    setLastFailedPayload(null);
    setAttachedImages([]);
    setAttachedFiles([]);
    setShowHistory(false);
    inputRef.current?.focus();
  };

  return {
    messages,
    input,
    setInput,
    attachedImages,
    attachedFiles,
    extractingFiles,
    draggingFiles,
    handleAddImages,
    handleAddFiles,
    handleRemoveImage,
    handleRemoveFile,
    loading,
    streamingContent,
    streamingReasoning,
    streamingToolTraces,
    messageToolTraces,
    error,
    lastFailedInput: Boolean(lastFailedPayload),
    prompts,
    selectedPrompt,
    setSelectedPrompt,
    showPromptDropdown,
    setShowPromptDropdown,
    chatHistoryList,
    currentChatId,
    showHistory,
    setShowHistory,
    aiConfig,
    hasApiKey,
    apiConfigLoaded,
    showScrollBottom,
    messagesEndRef,
    scrollContainerRef,
    inputRef,
    dropdownRef,
    historyRef,
    handleSend,
    handleStop,
    handleRetry,
    dismissError,
    handleKeyDown,
    handleScroll,
    scrollToBottom,
    applyPromptTemplate,
    loadChat,
    deleteChat,
    newChat,
  };
};
