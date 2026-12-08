import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import api from '../../../api';
import type { AiMessage, ChatHistory, Prompt } from '../../../api';
import type { AiConfigView } from '../utils/providers';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

const normalizeHistoryMessages = (value: unknown): AiMessage[] =>
  Array.isArray(value)
    ? value.filter(
        (item): item is AiMessage =>
          Boolean(item) && typeof item.role === 'string' && typeof item.content === 'string',
      )
    : [];

export const useAiChat = () => {
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [input, setInput] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [lastFailedInput, setLastFailedInput] = useState('');
  const [prompts, setPrompts] = useState<Prompt[]>([]);
  const [selectedPrompt, setSelectedPrompt] = useState<Prompt | null>(null);
  const [showPromptDropdown, setShowPromptDropdown] = useState(false);
  const [chatHistoryList, setChatHistoryList] = useState<ChatHistory[]>([]);
  const [currentChatId, setCurrentChatId] = useState<number | null>(null);
  const [showHistory, setShowHistory] = useState(false);
  const [aiConfig, setAiConfig] = useState<AiConfigView>({ provider: 'custom', modelId: '' });
  const [hasApiKey, setHasApiKey] = useState(true);
  const [apiConfigLoaded, setApiConfigLoaded] = useState(false);
  const [scrolledUp, setScrolledUp] = useState(false);
  const showScrollBottom = messages.length > 0 && scrolledUp;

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
    const loadAiConfig = async () => {
      try {
        const config = await api.settings.getApiConfig();
        setAiConfig({ provider: config.provider || 'custom', modelId: config.modelId || '' });
        setHasApiKey(Boolean(config.hasApiKey || config.apiKey));
      } catch (err) {
        console.error('加载 AI 配置失败:', err);
      } finally {
        setApiConfigLoaded(true);
      }
    };
    loadAiConfig();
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
    loadPrompts();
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

  const saveChatToHistory = async (
    msgs: AiMessage[],
    chatIdAtSend: number | null,
    promptIdAtSend?: number,
  ) => {
    try {
      const firstUserMsg = msgs.find((m) => m.role === 'user');
      const title = firstUserMsg
        ? firstUserMsg.content.slice(0, 30) + (firstUserMsg.content.length > 30 ? '...' : '')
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

  const sendContent = async (rawContent: string) => {
    const trimmed = rawContent.trim();
    if (!trimmed || loading) return;

    const reqId = ++requestIdRef.current;
    const chatIdAtSend = currentChatId;
    const promptIdAtSend = selectedPrompt?.id;
    const baseMessages = messages;
    const userMessage: AiMessage = { role: 'user', content: trimmed };
    const newMessages = [...baseMessages, userMessage];

    forceScrollRef.current = true;
    setMessages(newMessages);
    setInput('');
    setError('');
    setLastFailedInput('');
    setLoading(true);

    try {
      const result = await api.ai.chat(newMessages, promptIdAtSend);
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
      setLastFailedInput(trimmed);
      setMessages(baseMessages);
      setInput(trimmed);
    } finally {
      if (requestIdRef.current === reqId) {
        setLoading(false);
        inputRef.current?.focus();
      }
    }
  };

  const handleSend = () => sendContent(input);

  const handleRetry = () => {
    if (!lastFailedInput || loading) return;
    void sendContent(lastFailedInput);
  };

  const dismissError = () => {
    setError('');
    setLastFailedInput('');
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
    setLastFailedInput('');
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
        setLastFailedInput('');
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
    setLastFailedInput('');
    setShowHistory(false);
    inputRef.current?.focus();
  };

  return {
    messages,
    input,
    setInput,
    loading,
    error,
    lastFailedInput,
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
