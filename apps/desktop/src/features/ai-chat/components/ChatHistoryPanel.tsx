import { useState, type RefObject } from 'react';
import { History, Plus, Trash2 } from 'lucide-react';
import ConfirmDialog from '../../../components/ConfirmDialog';
import { cn } from '../../../lib/utils';
import type { ChatHistory } from '../../../api';

const formatChatTime = (value?: string | null): string => {
  if (!value) return '';
  const trimmed = value.trim();
  const normalized = trimmed.includes('T') ? trimmed : trimmed.replace(' ', 'T');
  const iso = /Z$|[+-]\d\d:\d\d$/.test(normalized) ? normalized : `${normalized}Z`;
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return '';
  return d.toLocaleString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
};

type ChatHistoryPanelProps = {
  panelRef: RefObject<HTMLDivElement | null>;
  show: boolean;
  onToggle: () => void;
  historyList: ChatHistory[];
  currentChatId: number | null;
  onLoad: (chatId: number) => void;
  onDelete: (chatId: number) => Promise<void>;
  onNew: () => void;
};

const ChatHistoryPanel = ({
  panelRef,
  show,
  onToggle,
  historyList,
  currentChatId,
  onLoad,
  onDelete,
  onNew,
}: ChatHistoryPanelProps) => {
  const [pendingDeleteChat, setPendingDeleteChat] = useState<ChatHistory | null>(null);
  const [deleting, setDeleting] = useState(false);

  const handleConfirmDelete = async () => {
    if (!pendingDeleteChat) return;
    setDeleting(true);
    try {
      await onDelete(pendingDeleteChat.id);
      setPendingDeleteChat(null);
    } finally {
      setDeleting(false);
    }
  };

  return (
    <div className="relative" ref={panelRef}>
      <button
        type="button"
        onClick={onToggle}
        className="inline-flex h-9 items-center gap-2 rounded-control border border-gray-200 bg-white px-3.5 text-xs font-medium text-gray-700 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-gray-700 dark:bg-[#161616] dark:text-gray-200 dark:hover:bg-gray-800 dark:hover:text-white"
      >
        <History size={15} />
        历史记录
        {historyList.length > 0 && (
          <span className="rounded-md bg-gray-100 px-1.5 py-0.5 text-[11px] font-semibold text-gray-500 dark:bg-gray-700 dark:text-gray-300">
            {historyList.length}
          </span>
        )}
      </button>
      {show && (
        <div className="absolute right-0 z-30 mt-2 w-80 overflow-hidden rounded-card border border-gray-200 bg-white shadow-popover dark:border-gray-800 dark:bg-[#161616]">
          <div className="flex items-center justify-between border-b border-gray-200/80 p-3.5 dark:border-gray-800">
            <span className="text-xs font-semibold text-gray-700 dark:text-gray-200">历史对话</span>
            <button
              type="button"
              onClick={onNew}
              className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-gray-700 transition-colors hover:bg-gray-100 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-800 dark:hover:text-white"
            >
              <Plus size={14} />
              新对话
            </button>
          </div>
          <div className="max-h-72 overflow-y-auto p-2">
            {historyList.length === 0 ? (
              <div className="p-5 text-center text-sm text-gray-400">暂无历史记录</div>
            ) : (
              historyList.map((chat) => {
                const timeText = formatChatTime(chat.updatedAt || chat.createdAt);
                const active = currentChatId === chat.id;
                return (
                  <div
                    key={chat.id}
                    className={cn(
                      'group flex items-center justify-between gap-2 rounded-xl px-3 py-2 transition-colors',
                      active
                        ? 'bg-gray-100 dark:bg-gray-800'
                        : 'hover:bg-gray-50 dark:hover:bg-gray-800/60',
                    )}
                  >
                    <button
                      type="button"
                      onClick={() => onLoad(chat.id)}
                      className="min-w-0 flex-1 text-left focus:outline-none"
                    >
                      <p
                        className={cn(
                          'truncate text-sm font-semibold',
                          active
                            ? 'text-gray-900 dark:text-gray-100'
                            : 'text-gray-600 dark:text-gray-300',
                        )}
                      >
                        {chat.title}
                      </p>
                      {timeText && (
                        <p className="mt-0.5 text-[11px] text-gray-400 dark:text-gray-500">
                          {timeText}
                        </p>
                      )}
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        setPendingDeleteChat(chat);
                      }}
                      aria-label={`删除对话「${chat.title}」`}
                      title="删除对话"
                      className="shrink-0 rounded-lg p-1.5 text-gray-400 opacity-0 transition-opacity hover:bg-red-50 hover:text-danger focus:opacity-100 group-focus-within:opacity-100 group-hover:opacity-100 dark:hover:bg-red-900/30 dark:hover:text-red-400"
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      <ConfirmDialog
        open={Boolean(pendingDeleteChat)}
        onClose={() => !deleting && setPendingDeleteChat(null)}
        onConfirm={handleConfirmDelete}
        title="删除历史对话"
        message={`确定要删除对话「${pendingDeleteChat?.title || ''}」吗？删除后将无法恢复。`}
        confirmText="删除"
        type="danger"
        loading={deleting}
      />
    </div>
  );
};

export default ChatHistoryPanel;
