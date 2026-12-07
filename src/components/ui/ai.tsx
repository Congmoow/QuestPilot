import React, {
  useEffect,
  useRef,
  useCallback,
  useState,
  type ChangeEventHandler,
  type ElementType,
  type KeyboardEventHandler,
  type ReactNode,
  type RefObject,
} from 'react';
import { ChevronDown, ChevronUp, Edit3, Send, Sparkles, ArrowRight } from 'lucide-react';
import { getPublicAssetPath } from '../../lib/assets';
import { cn } from '../../lib/utils';
import { EmptyState, SurfaceCard } from './base';

export function JsonEditorPanel({
  value,
  onChange,
  placeholder,
  title = '输入 JSON 数据',
  supportText,
  headerExtra,
  showLineNumbers = true,
  className,
}: {
  value: string;
  onChange: ChangeEventHandler<HTMLTextAreaElement>;
  placeholder?: string;
  title?: ReactNode;
  supportText?: ReactNode;
  headerExtra?: ReactNode;
  showLineNumbers?: boolean;
  className?: string;
}) {
  const lineCount = Math.max(18, String(value || placeholder || '').split('\n').length);
  const lineNumbersRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  const handleScroll = useCallback(() => {
    if (lineNumbersRef.current && textareaRef.current) {
      lineNumbersRef.current.scrollTop = textareaRef.current.scrollTop;
    }
  }, []);

  return (
    <SurfaceCard className={cn('overflow-hidden', className)} padding="p-0">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-gray-100 px-5 py-3.5 dark:border-gray-700">
        <div className="min-w-0">
          <h2 className="text-base font-bold text-gray-900 dark:text-white">{title}</h2>
          {supportText && (
            <p className="mt-0.5 text-xs text-gray-400 dark:text-gray-400">{supportText}</p>
          )}
        </div>
        {headerExtra}
      </div>
      <div
        className={cn(
          'grid h-[390px] overflow-hidden bg-white text-sm dark:bg-gray-800 xl:h-[430px]',
          showLineNumbers ? 'grid-cols-[52px_1fr] font-mono' : 'grid-cols-1 font-sans',
        )}
      >
        {showLineNumbers && (
          <div
            ref={lineNumbersRef}
            className="select-none overflow-y-hidden border-r border-gray-100 bg-slate-50 px-3 py-4 text-right leading-7 text-gray-400 dark:border-gray-700 dark:bg-gray-900/40"
          >
            {Array.from({ length: lineCount }).map((_, i) => (
              <div key={i}>{i + 1}</div>
            ))}
            <div className="h-14" />
          </div>
        )}
        <textarea
          ref={textareaRef}
          onScroll={handleScroll}
          value={value}
          onChange={onChange}
          placeholder={placeholder}
          spellCheck={false}
          wrap={showLineNumbers ? 'off' : 'soft'}
          className={cn(
            'h-full w-full resize-none overflow-auto border-0 bg-transparent px-5 py-4 leading-7 text-gray-800 placeholder:text-gray-400 focus:shadow-none focus:outline-none dark:text-gray-100',
            showLineNumbers && 'whitespace-pre',
          )}
        />
      </div>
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

  return (
    <div
      className={cn(
        'rounded-2xl border bg-white p-4 transition-colors dark:bg-gray-800',
        errorMessage
          ? 'border-red-300 bg-red-50/40 dark:border-red-800 dark:bg-red-950/20'
          : 'border-gray-100 hover:border-blue-200 hover:bg-blue-50/30 dark:border-gray-700 dark:hover:border-blue-700/60 dark:hover:bg-gray-700/50',
      )}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <div className="mb-2 flex flex-wrap items-center gap-2">
            <span className="rounded-chip bg-primary-soft px-2.5 py-0.5 text-xs font-bold text-primary dark:text-blue-300">
              {typeLabel}
            </span>
            <span className="text-xs font-semibold text-gray-400">#{index + 1}</span>
            {hasDetails && (
              <button
                type="button"
                onClick={() => setExpanded((prev) => !prev)}
                className="inline-flex items-center gap-0.5 text-xs font-medium text-primary hover:underline dark:text-blue-300"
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
          <p
            className={cn(
              'text-sm font-semibold leading-6 text-gray-900 dark:text-white',
              !expanded && 'line-clamp-2',
            )}
          >
            {question.content}
          </p>
          {expanded && question.options && question.options.length > 0 && (
            <ul className="mt-2 space-y-1 rounded-xl bg-gray-50 p-2.5 text-xs text-gray-600 dark:bg-gray-900/40 dark:text-gray-300">
              {question.options.map((opt) => (
                <li key={opt.id}>
                  <span className="font-bold">{opt.id}.</span> {opt.text}
                </li>
              ))}
            </ul>
          )}
          <p className="mt-2 text-xs font-semibold text-success dark:text-green-400">
            答案：{question.answer || '（未填写）'}
          </p>
          {expanded && question.analysis && (
            <p className="mt-1.5 text-xs leading-5 text-gray-500 dark:text-gray-400">
              解析：{question.analysis}
            </p>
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
              className="inline-flex size-8 items-center justify-center rounded-xl text-gray-400 transition-colors hover:bg-primary-soft hover:text-primary dark:hover:bg-gray-700 dark:hover:text-blue-300"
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
              className="inline-flex size-8 items-center justify-center rounded-xl text-gray-400 transition-colors hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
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
  iconSrc?: string;
  iconClass?: string;
};

export function AIChatWelcome({
  features,
  onFeatureClick,
  heroImageSrc = '/ai-bot.webp',
  heroImageAlt = 'AI 助手',
  heroImageClassName = 'h-56',
  heroImageLabel,
}: {
  features?: AIChatWelcomeFeature[];
  onFeatureClick?: (feature: AIChatWelcomeFeature) => void;
  heroImageSrc?: string;
  heroImageAlt?: string;
  heroImageClassName?: string;
  heroImageLabel?: string | null;
}) {
  return (
    <div className="flex w-full max-w-[880px] flex-col items-center text-center">
      <div className="relative mb-2 flex flex-col items-center justify-center gap-2">
        {/* AI 助手主图 */}
        <img
          src={getPublicAssetPath(heroImageSrc)}
          alt={heroImageAlt}
          className={cn('relative max-h-36 w-auto object-contain xl:max-h-48', heroImageClassName)}
        />
        {heroImageLabel && (
          <div className="text-sm font-semibold text-gray-600 dark:text-gray-300">
            {heroImageLabel}
          </div>
        )}
      </div>

      {features && (
        <div
          className={cn(
            'grid w-full grid-cols-1 gap-3.5 sm:grid-cols-2 md:grid-cols-4',
            heroImageLabel ? 'mt-5' : 'mt-2',
          )}
        >
          {features.map((feature) => {
            const Icon = feature.icon || Sparkles;
            const clickable = Boolean(onFeatureClick);
            const cardClassName = cn(
              'group relative overflow-hidden rounded-[20px] border border-gray-100 bg-white text-left transition-all duration-200 dark:border-gray-700 dark:bg-gray-800',
              clickable &&
                'cursor-pointer hover:border-blue-200 hover:shadow-lg hover:shadow-blue-100/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/30 dark:hover:border-blue-500/50 dark:hover:bg-gray-700/60 dark:hover:shadow-none',
            );

            const content = (
              <>
                {feature.iconSrc ? (
                  <img
                    src={getPublicAssetPath(feature.iconSrc)}
                    alt=""
                    className="h-20 w-full object-contain object-left"
                  />
                ) : (
                  <div
                    className={cn(
                      'flex h-20 items-center justify-center',
                      feature.iconClass || 'bg-primary-soft text-primary',
                    )}
                  >
                    <Icon size={44} />
                  </div>
                )}
                <div className="px-4 pb-4 pt-2.5 pr-11">
                  <h3 className="text-[15px] font-bold text-gray-900 dark:text-white">
                    {feature.title}
                  </h3>
                  <p className="mt-1 whitespace-pre-line text-[13px] leading-[1.6] text-gray-500 dark:text-gray-400">
                    {feature.description}
                  </p>
                </div>
                {clickable && (
                  <div className="absolute bottom-4 right-4 flex size-7 items-center justify-center rounded-full bg-gray-50 text-gray-400 transition-colors group-hover:bg-primary-soft group-hover:text-primary dark:bg-gray-700 dark:group-hover:text-blue-300">
                    <ArrowRight size={14} />
                  </div>
                )}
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
  return (
    <div className={cn('flex gap-3', isUser && 'flex-row-reverse', className)}>
      {avatar && (
        <div
          className={cn(
            'flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-2xl',
            isUser ? 'bg-primary text-white' : 'bg-primary-soft text-primary',
          )}
        >
          {avatar}
        </div>
      )}
      <div className={cn('flex min-w-0 max-w-[82%] flex-col gap-1.5', isUser && 'items-end')}>
        <div
          className={cn(
            'min-w-0 max-w-full break-words rounded-3xl px-5 py-4 text-sm leading-7 shadow-sm',
            isUser
              ? 'rounded-tr-md bg-primary text-white'
              : 'rounded-tl-md bg-white text-gray-800 dark:bg-gray-700 dark:text-gray-100',
          )}
        >
          {children}
        </div>
        {actions && <div className="flex items-center gap-1 px-1">{actions}</div>}
      </div>
    </div>
  );
}

export function ChatComposer({
  value,
  onChange,
  onKeyDown,
  onSend,
  loading,
  disabled,
  inputRef,
  placeholder = '输入你的问题...',
}: {
  value: string;
  onChange: ChangeEventHandler<HTMLTextAreaElement>;
  onKeyDown?: KeyboardEventHandler<HTMLTextAreaElement>;
  onSend: () => void;
  loading?: boolean;
  disabled?: boolean;
  inputRef?: RefObject<HTMLTextAreaElement>;
  placeholder?: string;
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
    <div className="rounded-[20px] border border-blue-200/60 bg-white p-4 shadow-[0_2px_16px_rgba(37,99,235,0.06)] dark:border-gray-700 dark:bg-gray-800">
      <textarea
        ref={resolvedRef}
        value={value}
        onChange={onChange}
        onKeyDown={onKeyDown}
        placeholder={placeholder}
        rows={1}
        className="max-h-40 min-h-[24px] w-full resize-none overflow-y-auto border-0 bg-transparent p-0 text-[15px] leading-6 text-gray-900 placeholder:text-gray-400 focus:shadow-none focus:outline-none dark:text-white"
      />
      <div className="mt-3 flex items-center justify-between gap-3">
        <span className="text-[12px] text-gray-400">按 Enter 发送，Shift + Enter 换行</span>
        <button
          type="button"
          onClick={onSend}
          disabled={disabled || loading}
          className="inline-flex size-10 shrink-0 items-center justify-center rounded-full bg-primary text-white shadow-md shadow-blue-500/25 transition-all hover:bg-primary-hover active:scale-95 disabled:cursor-not-allowed disabled:bg-primary/40"
          aria-label="发送问题"
          title="发送问题"
        >
          {loading ? <Sparkles size={18} className="animate-pulse" /> : <Send size={18} />}
        </button>
      </div>
    </div>
  );
}

const JiexiIcon = ({ size = 44, ...props }: { size?: number; [key: string]: unknown }) => (
  <img
    src={getPublicAssetPath('/jiexi-icon.webp')}
    alt="解析"
    width={size}
    height={size}
    {...props}
  />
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
