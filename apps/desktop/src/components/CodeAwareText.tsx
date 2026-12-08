import type { ReactNode } from 'react';
import { cn } from '../lib/utils';
import { parseCodeSegments } from '../lib/codeSegments';

type CodeAwareTextProps = {
  text?: ReactNode;
  className?: string;
};

const CodeAwareText = ({ text, className }: CodeAwareTextProps) => {
  if (text == null || text === '') return null;

  const value = String(text);
  const segments = parseCodeSegments(value);

  if (segments.length === 1 && segments[0].kind === 'text') {
    return (
      <span className={cn('whitespace-pre-wrap break-words leading-relaxed', className)}>
        {segments[0].content}
      </span>
    );
  }

  return (
    <div className={cn('min-w-0 max-w-full space-y-2', className)}>
      {segments.map((segment, index) =>
        segment.kind === 'code' ? (
          <pre
            key={index}
            className="m-0 max-w-full overflow-x-auto whitespace-pre-wrap break-words rounded-lg bg-gray-100/80 p-3 font-mono text-sm leading-relaxed text-gray-800 dark:bg-gray-900/60 dark:text-gray-100"
          >
            <code>{segment.content}</code>
          </pre>
        ) : (
          <p key={index} className="whitespace-pre-wrap break-words leading-relaxed">
            {segment.content}
          </p>
        ),
      )}
    </div>
  );
};

export default CodeAwareText;
