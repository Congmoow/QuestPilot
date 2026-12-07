import { describe, expect, it } from 'vitest';
import { preprocessLatex } from '../../../src/features/ai-chat/utils/latex';

describe('preprocessLatex', () => {
  it('正确转换块级公式 \\[ ... \\] 为 $$ ... $$，不破坏内容', () => {
    const input = '质能方程：\\[ E = mc^2 \\]';
    const output = preprocessLatex(input);
    expect(output).toContain('$$\nE = mc^2\n$$');
    expect(output).not.toContain('$$1$');
  });

  it('正确转换多行块级公式', () => {
    const input = '解得：\n\\[\n  x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}\n\\]';
    const output = preprocessLatex(input);
    expect(output).toContain('$$\nx = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}\n$$');
  });

  it('正确转换行内公式 \\( ... \\) 为 $...$', () => {
    const input = '当 \\( a^2 + b^2 = c^2 \\) 时成立。';
    expect(preprocessLatex(input)).toBe('当 $a^2 + b^2 = c^2$ 时成立。');
  });

  it('保护围栏代码块与行内代码内的反斜杠定界符不被误替换', () => {
    const input = '示例 `\\(x + 1\\)` 与代码块：\n```tex\n\\[a + b\\]\n```\n正文 \\(y\\)';
    const output = preprocessLatex(input);
    expect(output).toContain('`\\(x + 1\\)`');
    expect(output).toContain('```tex\n\\[a + b\\]\n```');
    expect(output).toContain('正文 $y$');
  });

  it('空字符串直接返回', () => {
    expect(preprocessLatex('')).toBe('');
  });
});
