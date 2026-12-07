import { useContext, useState } from 'react';
import {
  ArrowDown,
  Check,
  Copy,
  Loader2,
  MessageSquarePlus,
  RotateCcw,
  Settings,
  User,
  X,
} from 'lucide-react';
import { ThemeContext } from '../components/Layout';
import { AiChatFeatureIcon } from '../components/MinimalIcons';
import {
  ActionButton,
  AIChatWelcome,
  AlertBanner,
  ChatComposer,
  ChatMessageBubble,
  PageHeaderNoTitle,
  type AIChatWelcomeFeature,
} from '../components/ui';
import AiIcon from '../features/ai-chat/components/AiIcon';
import ChatHistoryPanel from '../features/ai-chat/components/ChatHistoryPanel';
import MessageRenderer from '../features/ai-chat/components/MessageRenderer';
import PromptSelector from '../features/ai-chat/components/PromptSelector';
import { useAiChat } from '../features/ai-chat/hooks/useAiChat';
import {
  getAiProviderDisplayInfo,
  resolveAiProviderId,
} from '../features/ai-chat/utils/providerAssets';

const FeatureIcon0 = (props: { size?: number }) => <AiChatFeatureIcon index={0} {...props} />;
const FeatureIcon1 = (props: { size?: number }) => <AiChatFeatureIcon index={1} {...props} />;
const FeatureIcon2 = (props: { size?: number }) => <AiChatFeatureIcon index={2} {...props} />;
const FeatureIcon3 = (props: { size?: number }) => <AiChatFeatureIcon index={3} {...props} />;

const features: AIChatWelcomeFeature[] = [
  {
    title: '题目解析',
    description: '粘贴题目内容\n获取分步详细解析',
    prompt: '请帮我详细解析下面这道题，并说明解题思路和易错点：\n\n',
    icon: FeatureIcon0,
  },
  {
    title: '知识点总结',
    description: '梳理核心概念\n构建系统知识体系',
    prompt: '请帮我系统总结以下知识点的核心概念、常见考点与记忆方法：\n\n',
    icon: FeatureIcon1,
  },
  {
    title: '错题归因',
    description: '分析错误原因\n提供针对性改进建议',
    prompt: '我做错了下面这道题，请帮我分析原因并给出巩固建议：\n\n题目：\n我的答案：\n正确答案：',
    icon: FeatureIcon2,
  },
  {
    title: '举一反三',
    description: '生成同类型练习\n巩固核心知识掌握',
    prompt: '请围绕以下知识点，为我出 3 道不同难度的练习题（附答案与解析）：\n\n',
    icon: FeatureIcon3,
  },
];

const AiChat = () => {
  const { openSettings } = useContext(ThemeContext);
  const [copiedIndex, setCopiedIndex] = useState<number | null>(null);
  const {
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
  } = useAiChat();

  const resolvedProvider = resolveAiProviderId(aiConfig.provider, aiConfig.modelId);
  const aiDisplayInfo = getAiProviderDisplayInfo(aiConfig.provider, aiConfig.modelId);

  const handleCopyMessage = async (content: string, index: number) => {
    try {
      await navigator.clipboard.writeText(content);
      setCopiedIndex(index);
      window.setTimeout(() => {
        setCopiedIndex((prev) => (prev === index ? null : prev));
      }, 1800);
    } catch {
      // 忽略剪贴板权限受限
    }
  };

  const subtitle = aiConfig.modelId
    ? `当前模型：${aiDisplayInfo.name} · ${aiConfig.modelId}`
    : '有任何学习问题，都可以问我';

  return (
    <div className="flex h-full min-h-0 flex-col gap-5">
      <PageHeaderNoTitle
        subtitle={subtitle}
        actions={
          <div className="flex flex-wrap items-center gap-2.5">
            <ChatHistoryPanel
              panelRef={historyRef}
              show={showHistory}
              onToggle={() => setShowHistory(!showHistory)}
              historyList={chatHistoryList}
              currentChatId={currentChatId}
              onLoad={loadChat}
              onDelete={deleteChat}
              onNew={newChat}
            />
            <PromptSelector
              panelRef={dropdownRef}
              prompts={prompts}
              selectedPrompt={selectedPrompt}
              showDropdown={showPromptDropdown}
              onToggle={() => setShowPromptDropdown(!showPromptDropdown)}
              onSelect={(prompt) => {
                setSelectedPrompt(prompt);
                setShowPromptDropdown(false);
              }}
            />
            {messages.length > 0 && (
              <button
                type="button"
                onClick={newChat}
                className="inline-flex h-9 items-center gap-2 rounded-control border border-gray-200 bg-white px-3.5 text-xs font-medium text-gray-700 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-gray-700 dark:bg-[#161616] dark:text-gray-200 dark:hover:bg-gray-800 dark:hover:text-white"
              >
                <MessageSquarePlus size={14} strokeWidth={1.7} />
                新对话
              </button>
            )}
          </div>
        }
      />

      {apiConfigLoaded && !hasApiKey && (
        <AlertBanner type="warning" title="尚未配置 AI API Key">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <span>请先在「系统设置」中配置 API Key 与模型，方可发起 AI 问答。</span>
            <ActionButton
              size="sm"
              variant="secondary"
              icon={Settings}
              onClick={() => openSettings('api')}
            >
              前往配置
            </ActionButton>
          </div>
        </AlertBanner>
      )}

      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        <div
          ref={scrollContainerRef}
          onScroll={handleScroll}
          className="min-h-0 flex-1 overflow-y-auto px-2 pb-6 pt-3 sm:px-4"
        >
          {messages.length === 0 ? (
            <div className="flex min-h-full items-center justify-center py-4">
              <AIChatWelcome
                features={features}
                onFeatureClick={(feature) => {
                  if (feature.prompt) {
                    applyPromptTemplate(feature.prompt);
                  }
                }}
                provider={resolvedProvider}
                heroTitle={aiDisplayInfo.name}
                heroSubtitle={aiConfig.modelId || '输入问题或选择下方模板开始学习对话'}
              />
            </div>
          ) : (
            <div className="mx-auto max-w-4xl space-y-5 py-2">
              {messages.map((msg, index) => (
                <ChatMessageBubble
                  key={`${currentChatId ?? 'new'}-${index}`}
                  role={msg.role}
                  avatar={
                    msg.role === 'user' ? (
                      <User size={15} strokeWidth={1.8} />
                    ) : (
                      <AiIcon
                        provider={aiConfig.provider}
                        modelId={aiConfig.modelId}
                        size={32}
                        className="border-0 bg-transparent"
                      />
                    )
                  }
                  actions={
                    msg.role === 'assistant' ? (
                      <button
                        type="button"
                        onClick={() => handleCopyMessage(msg.content, index)}
                        className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-gray-400 transition-colors hover:bg-gray-100 hover:text-gray-800 dark:hover:bg-gray-800 dark:hover:text-gray-200"
                      >
                        {copiedIndex === index ? (
                          <>
                            <Check size={13} className="text-success" />
                            已复制
                          </>
                        ) : (
                          <>
                            <Copy size={13} />
                            复制回答
                          </>
                        )}
                      </button>
                    ) : undefined
                  }
                >
                  {msg.role === 'user' ? (
                    <div className="whitespace-pre-wrap break-words">{msg.content.trim()}</div>
                  ) : (
                    <MessageRenderer content={msg.content} />
                  )}
                </ChatMessageBubble>
              ))}
              {loading && (
                <ChatMessageBubble
                  role="assistant"
                  avatar={
                    <AiIcon
                      provider={aiConfig.provider}
                      modelId={aiConfig.modelId}
                      size={32}
                      className="border-0 bg-transparent"
                    />
                  }
                >
                  <div className="flex items-center gap-2 text-gray-500 dark:text-gray-400">
                    <Loader2 size={16} className="animate-spin" />
                    <span className="text-xs">正在思考中...</span>
                  </div>
                </ChatMessageBubble>
              )}
              <div ref={messagesEndRef} />
            </div>
          )}
        </div>

        {showScrollBottom && (
          <button
            type="button"
            onClick={() => scrollToBottom('smooth')}
            aria-label="滚动到底部"
            className="absolute bottom-28 right-8 z-20 inline-flex size-8 items-center justify-center rounded-full border border-gray-200 bg-white/95 text-gray-600 shadow-card backdrop-blur transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-gray-700 dark:bg-[#161616]/95 dark:text-gray-300 dark:hover:bg-gray-800"
          >
            <ArrowDown size={15} />
          </button>
        )}

        {error && (
          <div className="px-6 pb-3">
            <AlertBanner type="danger">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <span className="min-w-0 flex-1 break-words">{error}</span>
                <div className="flex shrink-0 items-center gap-2">
                  {lastFailedInput && (
                    <button
                      type="button"
                      onClick={handleRetry}
                      disabled={loading}
                      className="inline-flex items-center gap-1 rounded-lg bg-red-100 px-2.5 py-1 text-xs font-semibold text-red-700 transition-colors hover:bg-red-200 disabled:opacity-50 dark:bg-red-900/50 dark:text-red-200 dark:hover:bg-red-900/80"
                    >
                      <RotateCcw size={12} />
                      重试
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={dismissError}
                    aria-label="关闭错误提示"
                    className="rounded-lg p-1 text-red-500 transition-colors hover:bg-red-100 dark:text-red-300 dark:hover:bg-red-900/40"
                  >
                    <X size={14} />
                  </button>
                </div>
              </div>
            </AlertBanner>
          </div>
        )}

        <div className="mx-auto w-full max-w-4xl pt-2">
          <ChatComposer
            inputRef={inputRef}
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            onSend={handleSend}
            loading={loading}
            disabled={!input.trim()}
            placeholder="输入你的问题..."
          />
        </div>
      </div>
    </div>
  );
};

export default AiChat;
