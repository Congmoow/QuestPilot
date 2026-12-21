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
  Prompt,
} from '../../../api';
import { streamAiChat, type AiChatToolTrace } from '../../../entities/ai/chatStream';
import type { ChatAttachedFile, ChatAttachedImage } from '../utils/chatAttachments';
import type { AiConfigView } from '../utils/providers';
import { useChatAttachments } from './useChatAttachments';
import { normalizeHistoryMessages, useChatHistory } from './useChatHistory';

export type { ChatAttachedFile, ChatAttachedImage };

type FailedPayload = {
  text: string;
  images: ChatAttachedImage[];
  files: ChatAttachedFile[];
};

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const useAiChat = () => {
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [input, setInput] = useState('');
  const {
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
  } = useChatAttachments();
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
  const {
    chatHistoryList,
    currentChatId,
    setCurrentChatId,
    showHistory,
    setShowHistory,
    saveChatToHistory,
    fetchChatById,
    removeChatById,
  } = useChatHistory();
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
  }, [setShowHistory]);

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
      const chat = await fetchChatById(chatId);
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
      await removeChatById(chatId);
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
