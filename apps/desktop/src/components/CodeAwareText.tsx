import { useEffect, useState, type ReactNode } from 'react';
import { ImageOff, X, ZoomIn } from 'lucide-react';
import { cn } from '../lib/utils';
import { parseCodeSegments } from '../lib/codeSegments';
import {
  resolveQuestionMediaUrl,
  splitTextWithQuestionMedia,
  type RichTextSegment,
} from '../lib/questionMedia';

type CodeAwareTextProps = {
  text?: ReactNode;
  className?: string;
  compactImages?: boolean;
};

const QuestionImageTile = ({
  uri,
  alt,
  compact,
  onZoom,
}: {
  uri: string;
  alt: string;
  compact?: boolean;
  onZoom: (src: string, alt: string) => void;
}) => {
  const [failed, setFailed] = useState(false);
  const src = resolveQuestionMediaUrl(uri);

  if (!src || failed) {
    return (
      <span
        data-testid="question-media-broken"
        className="my-1.5 inline-flex items-center gap-1.5 rounded-lg border border-dashed border-gray-300 bg-gray-50 px-2.5 py-1.5 text-xs text-gray-500 dark:border-gray-700 dark:bg-gray-900/50 dark:text-gray-400"
      >
        <ImageOff size={14} />
        <span>{alt || '题目配图'}（暂无法加载）</span>
      </span>
    );
  }

  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        onZoom(src, alt);
      }}
      title={`点击放大查看：${alt}`}
      className="group relative my-2 block max-w-full overflow-hidden rounded-lg border border-gray-200/90 bg-white/90 text-left transition-colors hover:border-gray-400 focus:outline-none focus:ring-2 focus:ring-gray-400/40 dark:border-gray-700/80 dark:bg-[#1a1a1a] dark:hover:border-gray-500"
    >
      <img
        src={src}
        alt={alt}
        loading="lazy"
        onError={() => setFailed(true)}
        className={cn('block max-w-full object-contain', compact ? 'max-h-36' : 'max-h-72')}
      />
      <span className="pointer-events-none absolute right-2 top-2 inline-flex items-center gap-1 rounded-md bg-black/60 px-1.5 py-0.5 text-[11px] text-white opacity-0 transition-opacity group-hover:opacity-100">
        <ZoomIn size={11} />
        放大
      </span>
    </button>
  );
};

const CodeAwareText = ({ text, className, compactImages = false }: CodeAwareTextProps) => {
  const [lightbox, setLightbox] = useState<{ src: string; alt: string } | null>(null);

  useEffect(() => {
    if (!lightbox) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setLightbox(null);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [lightbox]);

  if (text == null || text === '') return null;

  const value = String(text);
  const rawSegments = parseCodeSegments(value);
  const segments: RichTextSegment[] = [];
  for (const seg of rawSegments) {
    if (seg.kind === 'code') {
      segments.push(seg);
    } else {
      segments.push(...splitTextWithQuestionMedia(seg.content));
    }
  }

  if (segments.length === 1 && segments[0].kind === 'text') {
    return (
      <span className={cn('whitespace-pre-wrap break-words leading-relaxed', className)}>
        {segments[0].content}
      </span>
    );
  }

  return (
    <>
      <div className={cn('min-w-0 max-w-full space-y-2', className)}>
        {segments.map((segment, index) => {
          if (segment.kind === 'code') {
            return (
              <pre
                key={index}
                className="m-0 max-w-full overflow-x-auto whitespace-pre-wrap break-words rounded-lg bg-gray-100/80 p-3 font-mono text-sm leading-relaxed text-gray-800 dark:bg-gray-900/60 dark:text-gray-100"
              >
                <code>{segment.content}</code>
              </pre>
            );
          }
          if (segment.kind === 'image') {
            return (
              <QuestionImageTile
                key={index}
                uri={segment.uri}
                alt={segment.alt}
                compact={compactImages}
                onZoom={(src, alt) => setLightbox({ src, alt })}
              />
            );
          }
          if (!segment.content.trim()) return null;
          return (
            <p key={index} className="whitespace-pre-wrap break-words leading-relaxed">
              {segment.content}
            </p>
          );
        })}
      </div>

      {lightbox && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="放大查看题目图片"
          onClick={() => setLightbox(null)}
          className="fixed inset-0 z-[100] flex items-center justify-center bg-black/80 p-6 backdrop-blur-xs"
        >
          <button
            type="button"
            onClick={() => setLightbox(null)}
            aria-label="关闭大图预览"
            className="absolute right-5 top-5 inline-flex size-9 items-center justify-center rounded-full bg-white/15 text-white transition-colors hover:bg-white/25"
          >
            <X size={18} />
          </button>
          <img
            src={lightbox.src}
            alt={lightbox.alt}
            onClick={(e) => e.stopPropagation()}
            className="max-h-[88vh] max-w-[92vw] rounded-xl bg-white object-contain shadow-2xl"
          />
        </div>
      )}
    </>
  );
};

export default CodeAwareText;
