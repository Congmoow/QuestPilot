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
  Prompt,
} from '../../../api';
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
  iconUrl?: string | null;
};

type FailedPayload = {
  text: string;
  images: ChatAttachedImage[];
  files: ChatAttachedFile[];
};

const MAX_CHAT_IMAGES = 6;
const MAX_CHAT_FILES = 5;
const MAX_IMAGE_BYTES = 15 * 1024 * 1024;
const MAX_TEXT_FILE_BYTES = 1024 * 1024;
const IMAGE_EXT_RE = /\.(png|jpe?g|webp|gif|bmp)$/i;
const TEXT_FILE_EXT_RE =
  /\.(md|markdown|txt|json|toml|csv|tsv|py|js|mjs|cjs|ts|tsx|jsx|java|c|cc|cpp|h|hpp|rs|go|sql|html?|css|scss|xml|ya?ml|log|ini|conf|sh|ps1)$/i;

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

export const useAiChat = () => {
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [input, setInput] = useState('');
  const [attachedImages, setAttachedImages] = useState<ChatAttachedImage[]>([]);
  const [attachedFiles, setAttachedFiles] = useState<ChatAttachedFile[]>([]);
  const [loading, setLoading] = useState(false);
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
  const isNearBottomRef = useRef(true);
  const forceScrollRef = useRef(false);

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
  }, [messages, loading]);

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

  const handleAddImages = useCallback(async (fileList: FileList | File[]) => {
    const files = Array.from(fileList);
    if (files.length === 0) return;

    const valid: File[] = [];
    for (const file of files) {
      const isImg = file.type.startsWith('image/') || IMAGE_EXT_RE.test(file.name);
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
      const textBatch: File[] = [];
      for (const file of files) {
        if (file.type.startsWith('image/') || IMAGE_EXT_RE.test(file.name)) {
          imageBatch.push(file);
          continue;
        }
        const looksText =
          file.type.startsWith('text/') ||
          file.type === 'application/json' ||
          file.type === 'application/xml' ||
          TEXT_FILE_EXT_RE.test(file.name);
        if (!looksText) {
          toast.error(
            `暂不支持「${file.name}」，请上传文本 / Markdown / CSV / JSON / 代码文件或图片`,
          );
          continue;
        }
        if (file.size > MAX_TEXT_FILE_BYTES) {
          toast.error(`文件「${file.name}」超过 1 MB 上限`);
          continue;
        }
        textBatch.push(file);
      }

      if (imageBatch.length > 0) {
        await handleAddImages(imageBatch);
      }
      if (textBatch.length === 0) return;

      try {
        const prepared = await Promise.all(
          textBatch.map(async (file): Promise<ChatAttachedFile> => {
            const content = await file.text();
            let iconUrl: string | null = null;
            try {
              const b64 = await api.icon.getFileIcon(file.name);
              if (b64) iconUrl = `data:image/png;base64,${b64}`;
            } catch {
              // 非 Windows 或不支持原生图标时优雅降级为 SVG 图标
            }
            return {
              id: `chat-file-${Date.now()}-${++attachmentUid}`,
              name: file.name,
              content,
              size: file.size,
              iconUrl,
            };
          }),
        );

        setAttachedFiles((prev) => {
          const remaining = Math.max(0, MAX_CHAT_FILES - prev.length);
          if (remaining === 0) {
            toast.warning(`单条消息最多附带 ${MAX_CHAT_FILES} 个文件`);
            return prev;
          }
          if (prepared.length > remaining) {
            toast.warning(
              `单条消息最多附带 ${MAX_CHAT_FILES} 个文件，已保留前 ${MAX_CHAT_FILES} 个`,
            );
          }
          return [...prev, ...prepared.slice(0, remaining)];
        });
      } catch (err) {
        toast.error(errorMessage(err, '读取文件失败'));
      }
    },
    [handleAddImages],
  );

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
    if ((!trimmed && imagesToSend.length === 0 && filesToSend.length === 0) || loading) return;

    const reqId = ++requestIdRef.current;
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
    setLoading(true);

    try {
      const result = await api.ai.chat(newMessages, promptIdAtSend, contextOptionsAtSend);
      if (requestIdRef.current !== reqId) return;

      const assistantMessage: AiMessage = {
        role: 'assistant',
        content: result.message || result.content || '抱歉，我无法理解您的问题。',
      };
      const finalMessages = [...newMessages, assistantMessage];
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
      if (requestIdRef.current === reqId) {
        setLoading(false);
        inputRef.current?.focus();
      }
    }
  };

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
    setLoading(false);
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
        setLoading(false);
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
    setLoading(false);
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
    handleAddImages,
    handleAddFiles,
    handleRemoveImage,
    handleRemoveFile,
    loading,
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
