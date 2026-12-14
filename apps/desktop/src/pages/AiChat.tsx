import { useContext, useRef, useState, type ClipboardEvent } from 'react';
import {
  ArrowDown,
  Check,
  Copy,
  Database,
  FileUp,
  ImagePlus,
  Loader2,
  MessageSquarePlus,
  Plus,
  RotateCcw,
  Settings,
  X,
  ZoomIn,
} from 'lucide-react';
import Dialog from '../components/Dialog';
import { ThemeContext } from '../components/Layout';
import { AiChatFeatureIcon } from '../components/MinimalIcons';
import {
  ActionButton,
  AIChatWelcome,
  AlertBanner,
  ChatComposer,
  ChatMessageBubble,
  DesktopFileIcon,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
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
import { CHAT_FILE_ACCEPT } from '../lib/documentUpload';

const FeatureIcon0 = (props: { size?: number }) => <AiChatFeatureIcon index={0} {...props} />;
const FeatureIcon1 = (props: { size?: number }) => <AiChatFeatureIcon index={1} {...props} />;
const FeatureIcon2 = (props: { size?: number }) => <AiChatFeatureIcon index={2} {...props} />;
const FeatureIcon3 = (props: { size?: number }) => <AiChatFeatureIcon index={3} {...props} />;

const features: AIChatWelcomeFeature[] = [
  {
    title: '学情诊断',
    description: '结合题库与做题记录\n定位薄弱项与复习优先级',
    prompt:
      '请结合我当前的题库分布、练习正确率和错题情况，帮我做一次学情诊断，指出最薄弱的环节并给出优先复习建议。',
    icon: FeatureIcon0,
  },
  {
    title: '错题归因',
    description: '自动读取错题与待复习题\n总结失分规律与巩固方法',
    prompt:
      '请结合我错题本里的错题和当前到期待复习的题目，帮我总结常见出错原因、易混点，并给出针对性记忆与巩固建议。',
    icon: FeatureIcon1,
  },
  {
    title: '题库串讲',
    description: '检索系统题库原题\n梳理核心考点与解题思路',
    prompt: '请结合我当前系统题库中的题目内容，帮我系统梳理核心考点、常见考法与解题思路。',
    icon: FeatureIcon2,
  },
  {
    title: '举一反三',
    description: '针对薄弱知识点与错题\n生成同类型变式练习',
    prompt:
      '请针对我目前错题较多或掌握度偏低的知识点，为我出 3 道不同难度的变式练习题（附答案与详细解析）。',
    icon: FeatureIcon3,
  },
];

function formatBytes(bytes?: number | null): string | null {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes < 0) return null;
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

const AiChat = () => {
  const { openSettings } = useContext(ThemeContext);
  const [copiedIndex, setCopiedIndex] = useState<number | null>(null);
  const [previewImage, setPreviewImage] = useState<{ name: string; src: string } | null>(null);
  const imageInputRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const {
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

  const handleOpenImagePicker = () => {
    if (!imageInputRef.current) return;
    imageInputRef.current.value = '';
    imageInputRef.current.click();
  };

  const handleOpenFilePicker = () => {
    if (!fileInputRef.current) return;
    fileInputRef.current.value = '';
    fileInputRef.current.click();
  };

  const handleComposerPaste = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    const items = e.clipboardData?.items;
    if (!items) return;
    const pastedImages: File[] = [];
    for (const item of Array.from(items)) {
      if (item.kind === 'file' && item.type.startsWith('image/')) {
        const f = item.getAsFile();
        if (f) pastedImages.push(f);
      }
    }
    if (pastedImages.length > 0) {
      e.preventDefault();
      void handleAddImages(pastedImages);
    }
  };

  const hasAttachments = attachedImages.length > 0 || attachedFiles.length > 0;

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
        {draggingFiles && (
          <div className="pointer-events-none absolute inset-2 z-30 flex items-center justify-center rounded-2xl border-2 border-dashed border-gray-900/50 bg-white/85 backdrop-blur-xs dark:border-gray-200/50 dark:bg-[#161616]/85">
            <div className="flex flex-col items-center gap-2 text-center">
              <FileUp size={26} className="text-gray-700 dark:text-gray-200" />
              <p className="text-sm font-semibold text-gray-900 dark:text-gray-100">
                松开即可添加附件
              </p>
              <p className="text-xs text-gray-500 dark:text-gray-400">
                支持 Word (.docx/.doc)、PDF、Excel (.xlsx/.xls)、图片及常见文本/代码文件
              </p>
            </div>
          </div>
        )}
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
            <div className="mx-auto max-w-3xl space-y-6 py-3">
              {messages.map((msg, index) => (
                <ChatMessageBubble
                  key={`${currentChatId ?? 'new'}-${index}`}
                  role={msg.role}
                  avatar={
                    msg.role === 'assistant' ? (
                      <AiIcon provider={aiConfig.provider} modelId={aiConfig.modelId} size={20} />
                    ) : undefined
                  }
                  actions={
                    msg.role === 'assistant' ? (
                      <button
                        type="button"
                        onClick={() => handleCopyMessage(msg.content, index)}
                        className="-ml-1.5 inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-gray-400 transition-colors hover:bg-gray-100 hover:text-gray-800 dark:hover:bg-gray-800 dark:hover:text-gray-200"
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
                    <div className="space-y-2">
                      {((msg.images && msg.images.length > 0) ||
                        (msg.files && msg.files.length > 0)) && (
                        <div className="flex flex-wrap gap-2">
                          {msg.images?.map((img, imgIdx) => {
                            const src = img.data.startsWith('data:')
                              ? img.data
                              : `data:${img.mimeType};base64,${img.data}`;
                            return (
                              <button
                                key={`${img.name || 'img'}-${imgIdx}`}
                                type="button"
                                onClick={() =>
                                  setPreviewImage({ name: img.name || '图片附件', src })
                                }
                                title={`查看大图：${img.name || '图片附件'}`}
                                className="group relative size-16 overflow-hidden rounded-xl border border-black/10 bg-black/5 dark:border-white/10"
                              >
                                <img
                                  src={src}
                                  alt={img.name || '图片附件'}
                                  className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-105"
                                />
                                <span className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/0 text-white opacity-0 transition-all group-hover:bg-black/25 group-hover:opacity-100">
                                  <ZoomIn size={14} />
                                </span>
                              </button>
                            );
                          })}
                          {msg.files?.map((file, fileIdx) => (
                            <div
                              key={`${file.name}-${fileIdx}`}
                              className="inline-flex max-w-[220px] items-center gap-2 rounded-xl border border-black/10 bg-white/80 px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#191919]"
                            >
                              <DesktopFileIcon fileName={file.name} size={22} />
                              <div className="min-w-0">
                                <p className="truncate font-medium text-gray-800 dark:text-gray-100">
                                  {file.name}
                                </p>
                                {formatBytes(file.size) && (
                                  <p className="text-[10px] tabular-nums text-gray-400">
                                    {formatBytes(file.size)}
                                  </p>
                                )}
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                      {msg.content.trim() && (
                        <div className="whitespace-pre-wrap break-words">{msg.content.trim()}</div>
                      )}
                    </div>
                  ) : (
                    <div className="space-y-2.5">
                      {messageToolTraces[index] && messageToolTraces[index].length > 0 && (
                        <details
                          data-testid="chat-tool-traces-done"
                          className="rounded-xl border border-gray-200/80 bg-gray-50/70 px-3 py-2 text-xs text-gray-500 dark:border-[#2c2c2c] dark:bg-[#1a1a1a] dark:text-gray-400"
                        >
                          <summary className="flex cursor-pointer select-none items-center gap-1.5 font-medium text-gray-600 dark:text-gray-300">
                            <Database size={12} className="shrink-0 text-gray-400" />
                            <span>
                              已实时查阅本地题库（{messageToolTraces[index].length} 次调用）
                            </span>
                          </summary>
                          <ul className="mt-2 space-y-1">
                            {messageToolTraces[index].map((trace) => (
                              <li
                                key={trace.toolCallId}
                                className="flex items-center justify-between gap-2 text-[11px]"
                              >
                                <span className="truncate">{trace.label}</span>
                                <span className="shrink-0 tabular-nums text-gray-400">
                                  {trace.resultSummary ?? '已完成'}
                                </span>
                              </li>
                            ))}
                          </ul>
                        </details>
                      )}
                      <MessageRenderer content={msg.content} />
                    </div>
                  )}
                </ChatMessageBubble>
              ))}
              {loading && (
                <ChatMessageBubble
                  role="assistant"
                  avatar={
                    <AiIcon provider={aiConfig.provider} modelId={aiConfig.modelId} size={20} />
                  }
                >
                  {streamingContent || streamingReasoning || streamingToolTraces.length > 0 ? (
                    <div className="space-y-2.5" data-testid="chat-streaming-bubble">
                      {streamingToolTraces.length > 0 && (
                        <div
                          data-testid="chat-tool-traces"
                          className="rounded-xl border border-gray-200/80 bg-gray-50/80 px-3 py-2 text-xs text-gray-600 dark:border-[#2c2c2c] dark:bg-[#1a1a1a] dark:text-gray-300"
                        >
                          <div className="flex items-center gap-1.5 font-medium text-gray-700 dark:text-gray-200">
                            <Database size={12} className="shrink-0 text-gray-500" />
                            <span>
                              {streamingToolTraces.some((t) => t.status === 'running')
                                ? '正在检索本地题库...'
                                : `已完成本地题库查阅（${streamingToolTraces.length} 次）`}
                            </span>
                          </div>
                          <ul className="mt-1.5 space-y-1">
                            {streamingToolTraces.map((trace) => (
                              <li
                                key={trace.toolCallId}
                                className="flex items-center justify-between gap-2 text-[11px] text-gray-500 dark:text-gray-400"
                              >
                                <span className="inline-flex min-w-0 items-center gap-1.5">
                                  {trace.status === 'running' ? (
                                    <Loader2 size={11} className="shrink-0 animate-spin" />
                                  ) : (
                                    <Check size={11} className="shrink-0 text-success" />
                                  )}
                                  <span className="truncate">{trace.label}</span>
                                </span>
                                {trace.resultSummary && (
                                  <span className="shrink-0 tabular-nums text-gray-400">
                                    {trace.resultSummary}
                                  </span>
                                )}
                              </li>
                            ))}
                          </ul>
                        </div>
                      )}
                      {streamingReasoning && (
                        <details
                          open={!streamingContent}
                          className="rounded-xl border border-gray-200/80 bg-gray-50/80 px-3 py-2 text-xs text-gray-500 dark:border-[#2c2c2c] dark:bg-[#1a1a1a] dark:text-gray-400"
                        >
                          <summary className="cursor-pointer select-none font-medium text-gray-600 dark:text-gray-300">
                            {streamingContent ? '思考过程' : '正在深度思考...'}
                          </summary>
                          <div className="mt-2 whitespace-pre-wrap leading-5">
                            {streamingReasoning}
                          </div>
                        </details>
                      )}
                      {streamingContent ? (
                        <div>
                          <MessageRenderer content={streamingContent} />
                          <span className="mt-1 inline-flex items-center gap-1.5 text-[11px] text-gray-400 dark:text-gray-500">
                            <Loader2 size={11} className="animate-spin" />
                            <span>正在流式输出...</span>
                          </span>
                        </div>
                      ) : (
                        <div className="flex items-center gap-2 text-gray-500 dark:text-gray-400">
                          <Loader2 size={14} className="animate-spin" />
                          <span className="text-xs">
                            {streamingToolTraces.some((t) => t.status === 'running')
                              ? '正在读取题库原题...'
                              : '正在整理回答...'}
                          </span>
                        </div>
                      )}
                    </div>
                  ) : (
                    <div className="flex items-center gap-2 text-gray-500 dark:text-gray-400">
                      <Loader2 size={15} className="animate-spin" />
                      <span className="text-xs">正在思考中...</span>
                    </div>
                  )}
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

        <div className="mx-auto w-full max-w-3xl pt-2">
          <input
            ref={imageInputRef}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif,image/bmp"
            multiple
            data-testid="chat-image-input"
            className="hidden"
            onChange={(e) => {
              if (e.target.files && e.target.files.length > 0) {
                void handleAddImages(e.target.files);
              }
            }}
          />
          <input
            ref={fileInputRef}
            type="file"
            accept={CHAT_FILE_ACCEPT}
            multiple
            data-testid="chat-file-input"
            className="hidden"
            onChange={(e) => {
              if (e.target.files && e.target.files.length > 0) {
                void handleAddFiles(e.target.files);
              }
            }}
          />

          <ChatComposer
            inputRef={inputRef}
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            onPaste={handleComposerPaste}
            onSend={() => void handleSend()}
            onStop={handleStop}
            loading={loading}
            disabled={extractingFiles || (!input.trim() && !hasAttachments)}
            placeholder="可直接问学情、错题规律或题库原题，也可点左下角 + 上传 Word / PDF / Excel 或图片..."
            attachments={
              hasAttachments ? (
                <div className="flex flex-wrap items-center gap-2">
                  {attachedImages.map((img) => (
                    <div
                      key={img.id}
                      data-testid="chat-composer-image"
                      className="group relative size-14 shrink-0 overflow-hidden rounded-xl border border-gray-200/90 bg-gray-100 dark:border-[#323232] dark:bg-[#141414]"
                    >
                      <button
                        type="button"
                        onClick={() => setPreviewImage({ name: img.name, src: img.dataUrl })}
                        className="relative h-full w-full"
                        title={`查看大图：${img.name}`}
                      >
                        <img
                          src={img.dataUrl}
                          alt={img.name}
                          className="h-full w-full object-cover"
                          draggable={false}
                        />
                        <span className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/0 text-white opacity-0 transition-all group-hover:bg-black/25 group-hover:opacity-100">
                          <ZoomIn size={13} />
                        </span>
                      </button>
                      <button
                        type="button"
                        aria-label={`移除图片 ${img.name}`}
                        title="移除图片"
                        disabled={loading}
                        onClick={() => handleRemoveImage(img.id)}
                        className="absolute right-0.5 top-0.5 inline-flex size-4 items-center justify-center rounded-full bg-black/65 text-white transition-colors hover:bg-red-600 disabled:opacity-40"
                      >
                        <X size={10} />
                      </button>
                    </div>
                  ))}
                  {attachedFiles.map((file) => {
                    const sizeText = formatBytes(file.size);
                    const metaLine = [sizeText, file.summary].filter(Boolean).join(' · ');
                    return (
                      <div
                        key={file.id}
                        data-testid="chat-composer-file"
                        className="group relative flex h-14 max-w-[230px] items-center gap-2 rounded-xl border border-gray-200/90 bg-gray-50/90 pl-2.5 pr-7 dark:border-[#323232] dark:bg-[#242424]"
                      >
                        <DesktopFileIcon fileName={file.name} iconUrl={file.iconUrl} size={28} />
                        <div className="min-w-0">
                          <p
                            className="truncate text-xs font-medium text-gray-800 dark:text-gray-100"
                            title={file.name}
                          >
                            {file.name}
                          </p>
                          {metaLine && (
                            <p
                              className="truncate text-[10px] tabular-nums text-gray-400 dark:text-gray-500"
                              title={metaLine}
                            >
                              {metaLine}
                            </p>
                          )}
                        </div>
                        <button
                          type="button"
                          aria-label={`移除文件 ${file.name}`}
                          title="移除文件"
                          disabled={loading || extractingFiles}
                          onClick={() => handleRemoveFile(file.id)}
                          className="absolute right-1.5 top-1.5 inline-flex size-4 items-center justify-center rounded-full bg-black/55 text-white opacity-80 transition-colors hover:bg-red-600 hover:opacity-100 disabled:opacity-40"
                        >
                          <X size={10} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              ) : undefined
            }
            leftActions={
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <button
                    type="button"
                    disabled={loading || extractingFiles}
                    aria-label="添加附件"
                    title={
                      extractingFiles ? '正在解析文档...' : '上传图片或 Word / PDF / Excel 文件'
                    }
                    data-testid="chat-attach-trigger"
                    className="inline-flex size-8 shrink-0 items-center justify-center rounded-full border border-gray-200/90 bg-gray-50/80 text-gray-600 transition-colors hover:border-gray-300 hover:bg-gray-100 hover:text-gray-900 active:scale-95 disabled:cursor-not-allowed disabled:opacity-40 dark:border-[#343434] dark:bg-[#242424] dark:text-gray-300 dark:hover:border-[#484848] dark:hover:bg-[#2c2c2c] dark:hover:text-white"
                  >
                    {extractingFiles ? (
                      <Loader2 size={15} className="animate-spin" />
                    ) : (
                      <Plus size={16} strokeWidth={2} />
                    )}
                  </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent side="top" align="start" sideOffset={8} className="w-60">
                  <DropdownMenuItem
                    onSelect={handleOpenImagePicker}
                    className="cursor-pointer py-2"
                  >
                    <ImagePlus size={16} className="shrink-0 text-gray-500 dark:text-gray-400" />
                    <div className="min-w-0">
                      <p className="text-xs font-semibold text-gray-900 dark:text-gray-100">
                        上传图片
                      </p>
                      <p className="text-[11px] font-normal text-gray-400 dark:text-gray-500">
                        PNG / JPG / WebP，支持 Ctrl+V 贴图
                      </p>
                    </div>
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={handleOpenFilePicker} className="cursor-pointer py-2">
                    <FileUp size={16} className="shrink-0 text-gray-500 dark:text-gray-400" />
                    <div className="min-w-0">
                      <p className="text-xs font-semibold text-gray-900 dark:text-gray-100">
                        上传文件
                      </p>
                      <p className="text-[11px] font-normal text-gray-400 dark:text-gray-500">
                        Word / PDF / Excel / MD / 代码等
                      </p>
                    </div>
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            }
          />
        </div>
      </div>

      <Dialog
        open={previewImage !== null}
        onClose={() => setPreviewImage(null)}
        title={previewImage?.name || '图片预览'}
        size="xl"
      >
        {previewImage && (
          <div className="flex flex-col items-center gap-3">
            <img
              src={previewImage.src}
              alt={previewImage.name}
              className="max-h-[70vh] w-auto rounded-lg object-contain"
            />
          </div>
        )}
      </Dialog>
    </div>
  );
};

export default AiChat;
