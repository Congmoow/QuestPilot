import { isValidElement, memo, useState, type ReactNode } from 'react';
import { Check, Copy } from 'lucide-react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import remarkMath from 'remark-math';
import rehypeKatex from 'rehype-katex';
import 'katex/dist/katex.min.css';
import { preprocessLatex } from '../utils/latex';

type MarkdownComponentProps = {
  children?: ReactNode;
  href?: string;
  className?: string;
};

const extractText = (node: ReactNode): string => {
  if (typeof node === 'string' || typeof node === 'number') {
    return String(node);
  }
  if (Array.isArray(node)) {
    return node.map(extractText).join('');
  }
  if (isValidElement<{ children?: ReactNode }>(node)) {
    return extractText(node.props.children);
  }
  return '';
};

const extractLanguage = (node: ReactNode): string | null => {
  if (isValidElement<{ className?: string }>(node)) {
    const match = /language-([^\s]+)/.exec(node.props.className || '');
    return match ? match[1] : null;
  }
  return null;
};

const CodeBlockPre = ({ children }: MarkdownComponentProps) => {
  const [copied, setCopied] = useState(false);
  const language = extractLanguage(children);

  const handleCopy = async () => {
    const text = extractText(children).replace(/\n$/, '');
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // 忽略剪贴板权限受限
    }
  };

  return (
    <div className="my-3 overflow-hidden rounded-control border border-gray-200 bg-gray-50 dark:border-gray-800 dark:bg-[#121212]">
      <div className="flex items-center justify-between border-b border-gray-200/80 bg-gray-100/70 px-3 py-1.5 text-xs text-gray-500 dark:border-gray-800 dark:bg-[#161616] dark:text-gray-400">
        <span className="font-mono">{language || 'code'}</span>
        <button
          type="button"
          onClick={handleCopy}
          className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-xs font-medium text-gray-600 transition-colors hover:bg-gray-200/80 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-700 dark:hover:text-white"
        >
          {copied ? (
            <>
              <Check size={13} className="text-success" />
              已复制
            </>
          ) : (
            <>
              <Copy size={13} />
              复制
            </>
          )}
        </button>
      </div>
      <pre className="overflow-x-auto p-3 font-mono text-[13px] leading-6 text-gray-800 dark:text-gray-100 [&_code]:block [&_code]:rounded-none [&_code]:bg-transparent [&_code]:p-0 [&_code]:text-inherit">
        {children}
      </pre>
    </div>
  );
};

const markdownComponents = {
  p: ({ children }: MarkdownComponentProps) => <p className="mb-2 last:mb-0">{children}</p>,
  ul: ({ children }: MarkdownComponentProps) => (
    <ul className="mb-2 list-disc space-y-1 pl-5">{children}</ul>
  ),
  ol: ({ children }: MarkdownComponentProps) => (
    <ol className="mb-2 list-decimal space-y-1 pl-5">{children}</ol>
  ),
  li: ({ children }: MarkdownComponentProps) => <li className="leading-7">{children}</li>,
  code: ({ children, className }: MarkdownComponentProps) => (
    <code
      className={
        className ||
        'rounded-md bg-gray-100 px-1.5 py-0.5 font-mono text-[0.875em] text-gray-800 dark:bg-gray-800 dark:text-gray-100'
      }
    >
      {children}
    </code>
  ),
  pre: CodeBlockPre,
  table: ({ children }: MarkdownComponentProps) => (
    <div className="my-2 overflow-x-auto">
      <table className="w-full border-collapse border border-gray-200 text-sm dark:border-gray-600">
        {children}
      </table>
    </div>
  ),
  th: ({ children }: MarkdownComponentProps) => (
    <th className="border border-gray-200 bg-gray-100 px-2.5 py-1.5 text-left font-semibold dark:border-gray-600 dark:bg-gray-800">
      {children}
    </th>
  ),
  td: ({ children }: MarkdownComponentProps) => (
    <td className="border border-gray-200 px-2.5 py-1.5 dark:border-gray-600">{children}</td>
  ),
  h1: ({ children }: MarkdownComponentProps) => (
    <h1 className="mb-2 mt-3 text-lg font-bold first:mt-0">{children}</h1>
  ),
  h2: ({ children }: MarkdownComponentProps) => (
    <h2 className="mb-2 mt-3 text-base font-bold first:mt-0">{children}</h2>
  ),
  h3: ({ children }: MarkdownComponentProps) => (
    <h3 className="mb-1.5 mt-2.5 text-sm font-bold first:mt-0">{children}</h3>
  ),
  blockquote: ({ children }: MarkdownComponentProps) => (
    <blockquote className="my-2 border-l-2 border-gray-300 pl-3 italic text-gray-600 dark:border-gray-600 dark:text-gray-400">
      {children}
    </blockquote>
  ),
  hr: () => <hr className="my-3 border-gray-200 dark:border-gray-800" />,
  a: ({ href, children }: MarkdownComponentProps) => (
    <a
      href={href}
      className="font-medium text-gray-900 underline decoration-gray-400 underline-offset-4 hover:decoration-gray-900 dark:text-gray-100 dark:decoration-gray-500 dark:hover:decoration-gray-100"
      target="_blank"
      rel="noopener noreferrer"
    >
      {children}
    </a>
  ),
};

const REMARK_PLUGINS = [remarkGfm, remarkMath];
const REHYPE_PLUGINS = [rehypeKatex];

type MessageRendererProps = {
  content: string;
};

const MessageRenderer = memo(({ content }: MessageRendererProps) => (
  <div className="min-w-0 max-w-none break-words text-sm leading-7 text-gray-800 dark:text-gray-100 [&_.katex-display]:my-2 [&_.katex-display]:overflow-x-auto [&_.katex-display]:py-1">
    <ReactMarkdown
      remarkPlugins={REMARK_PLUGINS}
      rehypePlugins={REHYPE_PLUGINS}
      components={markdownComponents}
    >
      {preprocessLatex(content.trim())}
    </ReactMarkdown>
  </div>
));

MessageRenderer.displayName = 'MessageRenderer';

export default MessageRenderer;
