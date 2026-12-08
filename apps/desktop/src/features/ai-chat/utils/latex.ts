const CODE_SEGMENT_REGEX = /(```[\s\S]*?```|`[^`\n]+`)/g;

const convertMathDelimiters = (segment: string): string =>
  segment
    .replace(/\\\[([\s\S]*?)\\\]/g, (_, expr: string) => `\n$$\n${expr.trim()}\n$$\n`)
    .replace(/\\\(([\s\S]*?)\\\)/g, (_, expr: string) => `$${expr.trim()}$`);

export const preprocessLatex = (content: string): string => {
  if (!content) return content;

  const parts = content.split(CODE_SEGMENT_REGEX);
  return parts
    .map((part, index) => (index % 2 === 1 ? part : convertMathDelimiters(part)))
    .join('');
};
