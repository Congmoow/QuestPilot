import React, {
  useEffect,
  useRef,
  useCallback,
  useState,
  type ChangeEventHandler,
  type ClipboardEventHandler,
  type ElementType,
  type KeyboardEventHandler,
  type ReactNode,
  type RefObject,
} from 'react';
import { ArrowRight, ArrowUp, ChevronDown, ChevronUp, Edit3, Sparkles, Square } from 'lucide-react';
import CodeAwareText from '../CodeAwareText';
import { AiProviderMonochromeIcon, ParseEmptySvg } from '../MinimalIcons';
import { cn } from '../../lib/utils';
import { EmptyState, SurfaceCard } from './base';

const FILE_EXT_ACCENT: Record<string, string> = {
  JSON: '#d97706',
  TOML: '#2563eb',
  MD: '#6366f1',
  TXT: '#525252',
  CSV: '#16a34a',
  XLSX: '#16a34a',
  XLSM: '#16a34a',
  XLS: '#16a34a',
  XLSB: '#16a34a',
  ODS: '#16a34a',
  DOCX: '#2563eb',
  DOC: '#2563eb',
  PDF: '#dc2626',
};

/**
 * 桌面级文件图标：优先渲染操作系统原生 Shell 图标（Windows SHGetFileInfoW），
 * 在 macOS / Linux / 浏览器或图标加载前平滑降级为带扩展名徽标的折角文档图标。
 */
export function DesktopFileIcon({
  fileName,
  iconUrl,
  size = 52,
  className,
}: {
  fileName: string;
  iconUrl?: string | null;
  size?: number;
  className?: string;
}) {
  if (iconUrl) {
    return (
      <img
        src={iconUrl}
        alt=""
        width={size}
        height={size}
        style={{ width: size, height: size }}
        className={cn('shrink-0 object-contain drop-shadow-xs', className)}
        draggable={false}
      />
    );
  }

  const rawExt = fileName.includes('.') ? (fileName.split('.').pop() ?? '') : '';
  const ext = rawExt.toUpperCase().slice(0, 4) || 'FILE';
  const badgeColor = FILE_EXT_ACCENT[ext] ?? '#525252';

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 56 56"
      fill="none"
      aria-hidden="true"
      className={cn('shrink-0 drop-shadow-xs', className)}
    >
      <path
        d="M12 6.5C12 4.567 13.567 3 15.5 3H34.2C35.128 3 36.018 3.369 36.675 4.025L45.975 13.325C46.631 13.982 47 14.872 47 15.8V49.5C47 51.433 45.433 53 43.5 53H15.5C13.567 53 12 51.433 12 49.5V6.5Z"
        className="fill-white stroke-gray-300 dark:fill-[#222222] dark:stroke-[#3d3d3d]"
        strokeWidth="1.8"
      />
      <path
        d="M35 3.5V12.5C35 13.881 36.119 15 37.5 15H46.5"
        className="fill-gray-100 stroke-gray-300 dark:fill-[#2d2d2d] dark:stroke-[#3d3d3d]"
        strokeWidth="1.6"
        strokeLinejoin="round"
      />
      <rect x="8" y="30" width="32" height="15" rx="4" fill={badgeColor} />
      <text
        x="24"
        y="40.5"
        textAnchor="middle"
        fill="#ffffff"
        fontSize="9.5"
        fontWeight="700"
        fontFamily="system-ui, -apple-system, sans-serif"
      >
        {ext}
      </text>
    </svg>
  );
}

export function JsonEditorPanel({
  value,
  onChange,
  placeholder,
  title = '输入 JSON 数据',
  supportText,
  headerExtra,
  showLineNumbers = false,
  monospace = false,
  customBody,
  onPaste,
  className,
}: {
  value: string;
  onChange: ChangeEventHandler<HTMLTextAreaElement>;
  placeholder?: string;
  title?: ReactNode;
  supportText?: ReactNode;
  headerExtra?: ReactNode;
  showLineNumbers?: boolean;
  monospace?: boolean;
  customBody?: ReactNode;
  onPaste?: ClipboardEventHandler<HTMLTextAreaElement>;
  className?: string;
}) {
  const lineCount = showLineNumbers
    ? Math.max(18, String(value || placeholder || '').split('\n').length)
    : 0;
  const lineNumbersRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  const handleScroll = useCallback(() => {
    if (lineNumbersRef.current && textareaRef.current) {
      lineNumbersRef.current.scrollTop = textareaRef.current.scrollTop;
    }
  }, []);

  return (
    <SurfaceCard className={cn('overflow-hidden', className)} padding="p-0">
      <div className="flex min-h-[66px] flex-wrap items-center justify-between gap-2 border-b border-gray-200/80 px-5 py-3.5 dark:border-gray-800">
        <div className="min-w-0">
          <h2 className="text-sm font-semibold text-gray-900 dark:text-gray-100">{title}</h2>
          {supportText && (
            <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">{supportText}</p>
          )}
        </div>
        {headerExtra}
      </div>
      {customBody ? (
        <div className="h-[390px] overflow-hidden bg-white dark:bg-[#131313] xl:h-[430px]">
          {customBody}
        </div>
      ) : (
        <div
          className={cn(
            'grid h-[390px] overflow-hidden bg-white text-sm dark:bg-[#131313] xl:h-[430px]',
            showLineNumbers ? 'grid-cols-[48px_1fr]' : 'grid-cols-1',
            monospace || showLineNumbers ? 'font-mono' : 'font-sans',
          )}
        >
          {showLineNumbers && (
            <div
              ref={lineNumbersRef}
              className="select-none overflow-y-hidden border-r border-gray-200/80 bg-gray-50 px-3 py-4 text-right text-xs leading-7 text-gray-400 dark:border-gray-800 dark:bg-[#191919]"
            >
              {Array.from({ length: lineCount }).map((_, i) => (
                <div key={i}>{i + 1}</div>
              ))}
              <div className="h-14" />
            </div>
          )}
          <textarea
            ref={textareaRef}
            onScroll={showLineNumbers ? handleScroll : undefined}
            value={value}
            onChange={onChange}
            onPaste={onPaste}
            placeholder={placeholder}
            spellCheck={false}
            wrap={showLineNumbers ? 'off' : 'soft'}
            className={cn(
              'h-full w-full resize-none overflow-auto border-0 bg-transparent px-4 py-4 leading-7 text-gray-800 placeholder:text-gray-400 focus:shadow-none focus:outline-none dark:text-gray-100 dark:placeholder:text-gray-500',
              showLineNumbers && 'whitespace-pre',
            )}
          />
        </div>
      )}
    </SurfaceCard>
  );
}

export function ParsedQuestionItem({
  question,
  index,
  typeLabel,
  errorMessage,
  onEdit,
  onRemove,
  removeIcon: RemoveIcon,
}: {
  question: {
    content: string;
    answer: string;
    options?: Array<{ id: string; text: string }> | null;
    analysis?: string | null;
  };
  index: number;
  typeLabel: ReactNode;
  errorMessage?: string;
  onEdit?: () => void;
  onRemove?: () => void;
  removeIcon?: ElementType;
}) {
  const [expanded, setExpanded] = useState(false);
  const hasDetails =
    (question.options && question.options.length > 0) || Boolean(question.analysis);
  const answerMissing = !String(question.answer ?? '').trim();

  return (
    <div
      className={cn(
        'rounded-card border bg-white p-4 transition-colors dark:bg-[#161616]',
        errorMessage
          ? 'border-red-300 bg-red-50/40 dark:border-red-900 dark:bg-red-950/20'
          : 'border-gray-200/90 hover:border-gray-300 hover:bg-gray-50/60 dark:border-gray-800 dark:hover:border-gray-700 dark:hover:bg-gray-800/40',
      )}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <div className="mb-2 flex flex-wrap items-center gap-2">
            <span className="rounded-chip border border-gray-200 bg-gray-100 px-2 py-0.5 text-xs font-medium text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-200">
              {typeLabel}
            </span>
            <span className="text-xs font-medium text-gray-400">#{index + 1}</span>
            {answerMissing && (
              <span className="rounded-chip border border-amber-300/80 bg-amber-50 px-2 py-0.5 text-[11px] font-medium text-amber-700 dark:border-amber-800/70 dark:bg-amber-950/40 dark:text-amber-300">
                待补答案
              </span>
            )}
            {hasDetails && (
              <button
                type="button"
                onClick={() => setExpanded((prev) => !prev)}
                className="inline-flex items-center gap-0.5 text-xs font-medium text-gray-600 hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
              >
                {expanded ? (
                  <>
                    收起 <ChevronUp size={13} />
                  </>
                ) : (
                  <>
                    展开详情 <ChevronDown size={13} />
                  </>
                )}
              </button>
            )}
          </div>
          <div
            className={cn(
              'text-sm font-medium leading-6 text-gray-900 dark:text-gray-100',
              !expanded && 'line-clamp-3',
            )}
          >
            <CodeAwareText text={question.content} compactImages={!expanded} />
          </div>
          {expanded && question.options && question.options.length > 0 && (
            <ul className="mt-2 space-y-1.5 rounded-control border border-gray-200/80 bg-gray-50 p-2.5 text-xs text-gray-600 dark:border-gray-800 dark:bg-[#121212] dark:text-gray-300">
              {question.options.map((opt) => (
                <li key={opt.id} className="flex items-start gap-1.5">
                  <span className="shrink-0 font-semibold">{opt.id}.</span>
                  <div className="min-w-0 flex-1">
                    <CodeAwareText text={opt.text} compactImages />
                  </div>
                </li>
              ))}
            </ul>
          )}
          <p
            className={cn(
              'mt-2 text-xs font-medium',
              answerMissing
                ? 'text-amber-600 dark:text-amber-400'
                : 'text-success dark:text-green-400',
            )}
          >
            答案：{question.answer || '（待补充，可点击右侧编辑图标完善）'}
          </p>
          {expanded && question.analysis && (
            <div className="mt-1.5 text-xs leading-5 text-gray-500 dark:text-gray-400">
              <span className="font-medium">解析：</span>
              <CodeAwareText text={question.analysis} compactImages />
            </div>
          )}
          {errorMessage && (
            <p className="mt-2 rounded-lg bg-red-100/80 px-2.5 py-1.5 text-xs font-medium text-red-700 dark:bg-red-900/40 dark:text-red-300">
              导入失败：{errorMessage}
            </p>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {onEdit && (
            <button
              type="button"
              onClick={onEdit}
              className="inline-flex size-8 items-center justify-center rounded-lg text-gray-400 transition-colors hover:bg-gray-100 hover:text-gray-900 dark:hover:bg-gray-800 dark:hover:text-gray-100"
              aria-label="编辑题目"
              title="编辑题目"
            >
              <Edit3 size={15} />
            </button>
          )}
          {onRemove && (
            <button
              type="button"
              onClick={onRemove}
              className="inline-flex size-8 items-center justify-center rounded-lg text-gray-400 transition-colors hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
              aria-label="删除解析结果"
              title="删除解析结果"
            >
              {RemoveIcon && <RemoveIcon size={15} />}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

export type AIChatWelcomeFeature = {
  title: string;
  description: string;
  prompt?: string;
  icon?: ElementType;
};

export function AIChatWelcome({
  features,
  onFeatureClick,
  provider = 'custom',
  heroTitle = 'AI 学习助手',
  heroSubtitle,
}: {
  features?: AIChatWelcomeFeature[];
  onFeatureClick?: (feature: AIChatWelcomeFeature) => void;
  provider?: string;
  heroTitle?: string;
  heroSubtitle?: string | null;
}) {
  return (
    <div className="flex w-full max-w-[840px] flex-col items-center text-center">
      <div className="mb-7 flex flex-col items-center justify-center gap-3">
        <div className="flex items-center justify-center text-gray-900 dark:text-gray-100">
          <AiProviderMonochromeIcon provider={provider} size={34} />
        </div>
        <div>
          <h2 className="text-lg font-semibold tracking-tight text-gray-900 dark:text-gray-100">
            {heroTitle}
          </h2>
          {heroSubtitle && (
            <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">{heroSubtitle}</p>
          )}
        </div>
      </div>

      {features && (
        <div className="grid w-full grid-cols-1 gap-3 sm:grid-cols-2 md:grid-cols-4">
          {features.map((feature) => {
            const Icon = feature.icon || Sparkles;
            const clickable = Boolean(onFeatureClick);
            const cardClassName = cn(
              'group relative flex flex-col rounded-card border border-gray-200/90 bg-surface p-4 text-left transition-colors duration-150 dark:border-[#292929] dark:bg-[#1c1c1c]',
              clickable &&
                'cursor-pointer hover:border-gray-300 hover:bg-gray-100/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-gray-400/40 dark:hover:border-[#3d3d3d] dark:hover:bg-[#242424]',
            );

            const content = (
              <>
                <div className="mb-3 flex items-center justify-between">
                  <Icon
                    size={20}
                    className="shrink-0 text-gray-600 transition-colors group-hover:text-gray-900 dark:text-gray-400 dark:group-hover:text-gray-100"
                  />
                  {clickable && (
                    <ArrowRight
                      size={14}
                      strokeWidth={1.7}
                      className="text-gray-300 transition-colors group-hover:text-gray-900 dark:text-gray-600 dark:group-hover:text-gray-100"
                    />
                  )}
                </div>
                <h3 className="text-[14px] font-semibold text-gray-900 dark:text-gray-100">
                  {feature.title}
                </h3>
                <p className="mt-1 whitespace-pre-line text-xs leading-5 text-gray-500 dark:text-gray-400">
                  {feature.description}
                </p>
              </>
            );

            return clickable ? (
              <button
                key={feature.title}
                type="button"
                onClick={() => onFeatureClick?.(feature)}
                className={cardClassName}
              >
                {content}
              </button>
            ) : (
              <div key={feature.title} className={cardClassName}>
                {content}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

export function ChatMessageBubble({
  role,
  children,
  avatar,
  actions,
  className,
}: {
  role: string;
  children?: ReactNode;
  avatar?: ReactNode;
  actions?: ReactNode;
  className?: string;
}) {
  const isUser = role === 'user';

  if (isUser) {
    return (
      <div className={cn('flex justify-end', className)}>
        <div className="flex max-w-[78%] flex-col items-end gap-1.5">
          <div className="min-w-0 max-w-full break-words rounded-2xl bg-[#f2f2f2] px-4 py-2.5 text-sm leading-6 text-gray-900 dark:bg-[#242424] dark:text-gray-100">
            {children}
          </div>
          {actions && <div className="flex items-center gap-1 px-1">{actions}</div>}
        </div>
      </div>
    );
  }

  return (
    <div className={cn('flex items-start gap-3.5', className)}>
      {avatar && <div className="mt-1 shrink-0">{avatar}</div>}
      <div className="min-w-0 flex-1 space-y-2">
        <div className="min-w-0 max-w-full break-words text-sm leading-7 text-gray-800 dark:text-gray-100">
          {children}
        </div>
        {actions && <div className="flex items-center gap-1">{actions}</div>}
      </div>
    </div>
  );
}

export function ChatComposer({
  value,
  onChange,
  onKeyDown,
  onPaste,
  onSend,
  onStop,
  loading,
  disabled,
  inputRef,
  placeholder = '输入你的问题...',
  attachments,
  leftActions,
}: {
  value: string;
  onChange: ChangeEventHandler<HTMLTextAreaElement>;
  onKeyDown?: KeyboardEventHandler<HTMLTextAreaElement>;
  onPaste?: ClipboardEventHandler<HTMLTextAreaElement>;
  onSend: () => void;
  onStop?: () => void;
  loading?: boolean;
  disabled?: boolean;
  inputRef?: RefObject<HTMLTextAreaElement | null>;
  placeholder?: string;
  attachments?: ReactNode;
  leftActions?: ReactNode;
}) {
  const localRef = useRef<HTMLTextAreaElement>(null);
  const resolvedRef = inputRef || localRef;

  useEffect(() => {
    const el = resolvedRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
  }, [value, resolvedRef]);

  return (
    <div className="rounded-2xl border border-gray-200/90 bg-white p-3.5 shadow-[0_2px_12px_rgba(0,0,0,0.04)] transition-colors focus-within:border-gray-400 dark:border-[#303030] dark:bg-[#1c1c1c] dark:focus-within:border-gray-500">
      {attachments && (
        <div className="mb-2.5 border-b border-gray-200/75 pb-2.5 dark:border-[#2a2a2a]">
          {attachments}
        </div>
      )}
      <textarea
        ref={resolvedRef}
        value={value}
        onChange={onChange}
        onKeyDown={onKeyDown}
        onPaste={onPaste}
        placeholder={placeholder}
        rows={1}
        className="max-h-40 min-h-[24px] w-full resize-none overflow-y-auto border-0 bg-transparent px-1 py-0.5 text-sm leading-6 text-gray-900 placeholder:text-gray-400 focus:shadow-none focus:outline-none dark:text-gray-100"
      />
      <div className="mt-2.5 flex items-center justify-between gap-3 px-0.5">
        <div className="flex min-w-0 items-center gap-2.5">
          {leftActions}
          <span className="hidden text-xs text-gray-400 sm:inline">
            按 Enter 发送，Shift + Enter 换行
          </span>
        </div>
        {loading && onStop ? (
          <button
            type="button"
            onClick={onStop}
            data-testid="chat-stop-button"
            className="inline-flex size-8 shrink-0 items-center justify-center rounded-full bg-gray-900 text-white transition-colors hover:bg-red-600 active:scale-95 dark:bg-gray-100 dark:text-gray-900 dark:hover:bg-red-500 dark:hover:text-white"
            aria-label="停止生成"
            title="停止生成"
          >
            <Square size={12} fill="currentColor" strokeWidth={2} />
          </button>
        ) : (
          <button
            type="button"
            onClick={onSend}
            disabled={disabled || loading}
            className="inline-flex size-8 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground transition-opacity hover:bg-primary-hover active:scale-95 disabled:cursor-not-allowed disabled:opacity-30"
            aria-label="发送问题"
            title="发送问题"
          >
            {loading ? (
              <Sparkles size={15} className="animate-pulse" />
            ) : (
              <ArrowUp size={16} strokeWidth={2} />
            )}
          </button>
        )}
      </div>
    </div>
  );
}

const JiexiIcon = ({ size = 34, ...props }: { size?: number; [key: string]: unknown }) => (
  <ParseEmptySvg size={Math.min(size, 48)} {...props} />
);

export function ParseEmptyState() {
  return (
    <EmptyState
      icon={JiexiIcon}
      title="解析结果将显示在这里"
      description="粘贴题目数据并完成解析后，可以在这里检查题型、题干和答案。"
      className="flex-1"
      bareIcon
    />
  );
}
