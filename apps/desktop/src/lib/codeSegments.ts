export type TextSegment = {
  kind: 'text' | 'code';
  content: string;
};

/**
 * 仅对明确的代码结构判定为整块代码：
 * 1. 多行缩进或明显代码语法块（换行 + 花括号/分号/关键字）
 * 2. 明确的函数调用/打印语句或完整 SQL 语句
 * 不再因单行普通英语句子包含 `from` / `class` / `return` 等日常单词而误判为代码块。
 */
export const isProbablyCode = (text: unknown): boolean => {
  if (!text) return false;

  const t = String(text).trim();
  if (!t) return false;

  if (t.includes('```')) return true;

  if (t.includes('\n')) {
    if (/\n[ \t]{2,}\S/.test(t)) return true;
    if (
      /[{}();<>]/.test(t) &&
      /\b(function|def|class|const|let|var|return|if|for|while|public|private|int|void|struct|fn)\b/.test(
        t,
      )
    ) {
      return true;
    }
    if (/^\s*(#include|import\s+\S+|package\s+\S+|using\s+\S+)/m.test(t)) {
      return true;
    }
  }

  if (/\b(console\.log|System\.out\.println|printf|fmt\.Println)\s*\(/.test(t)) {
    return true;
  }

  if (
    /^\s*(SELECT\s+.+\s+FROM|INSERT\s+INTO|UPDATE\s+\S+\s+SET|DELETE\s+FROM|CREATE\s+TABLE)\b/i.test(
      t,
    )
  ) {
    return true;
  }

  return false;
};

export const parseCodeSegments = (value: string): TextSegment[] => {
  if (!value.includes('```')) {
    return [{ kind: isProbablyCode(value) ? 'code' : 'text', content: value }];
  }

  const segments: TextSegment[] = [];
  const fenceRegex = /```[a-zA-Z0-9_-]*\n?([\s\S]*?)```/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = fenceRegex.exec(value)) !== null) {
    const before = value.slice(lastIndex, match.index);
    if (before.trim()) {
      segments.push({ kind: 'text', content: before.trim() });
    }
    const codeBody = match[1].replace(/\n$/, '');
    if (codeBody) {
      segments.push({ kind: 'code', content: codeBody });
    }
    lastIndex = fenceRegex.lastIndex;
  }

  const after = value.slice(lastIndex);
  if (after.trim()) {
    segments.push({ kind: 'text', content: after.trim() });
  }

  if (segments.length === 0) {
    const stripped = value.replace(/^```[a-zA-Z0-9_-]*\n?/, '').replace(/\n?```\s*$/, '');
    return [{ kind: 'code', content: stripped }];
  }

  return segments;
};
