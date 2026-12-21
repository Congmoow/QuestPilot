import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import api, { type AiMessage, type ChatHistory } from '../../../api';

export const normalizeHistoryMessages = (value: unknown): AiMessage[] =>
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

export function useChatHistory() {
  const [chatHistoryList, setChatHistoryList] = useState<ChatHistory[]>([]);
  const [currentChatId, setCurrentChatId] = useState<number | null>(null);
  const [showHistory, setShowHistory] = useState(false);

  const loadChatHistory = useCallback(async () => {
    try {
      const list = await api.chatHistory.getAll(50);
      setChatHistoryList(list);
    } catch (err) {
      console.error('加载聊天记录失败:', err);
    }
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

  const saveChatToHistory = useCallback(
    async (msgs: AiMessage[], chatIdAtSend: number | null, promptIdAtSend?: number) => {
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
    },
    [loadChatHistory],
  );

  const fetchChatById = useCallback((chatId: number) => api.chatHistory.getById(chatId), []);

  const removeChatById = useCallback(
    async (chatId: number) => {
      await api.chatHistory.delete(chatId);
      await loadChatHistory();
    },
    [loadChatHistory],
  );

  return {
    chatHistoryList,
    currentChatId,
    setCurrentChatId,
    showHistory,
    setShowHistory,
    loadChatHistory,
    saveChatToHistory,
    fetchChatById,
    removeChatById,
  };
}
