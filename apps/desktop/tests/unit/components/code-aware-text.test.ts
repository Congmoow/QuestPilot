import { describe, expect, it } from 'vitest';
import { isProbablyCode, parseCodeSegments } from '../../../src/lib/codeSegments';

describe('CodeAwareText', () => {
  it('不会把包含英文关键词的普通题干或选项误判为代码块', () => {
    expect(
      isProbablyCode(
        'Choose the correct statements from the following options regarding object-oriented class design and return values in Java.',
      ),
    ).toBe(false);
    expect(isProbablyCode('A class can implement multiple interfaces')).toBe(false);
    expect(isProbablyCode('A private method cannot be overridden')).toBe(false);
    expect(isProbablyCode('public 修饰符在 Java 中的作用范围是？')).toBe(false);
  });

  it('能正确识别真实代码片段与 SQL 语句', () => {
    expect(isProbablyCode('function add(a, b) {\n  return a + b;\n}')).toBe(true);
    expect(isProbablyCode('SELECT id, name FROM users WHERE active = 1')).toBe(true);
    expect(isProbablyCode('console.log(123)')).toBe(true);
  });

  it('能够拆分普通描述与 fenced 代码块混排文本', () => {
    const text = '请分析下方代码输出：\n```js\nconst a = 1;\nconsole.log(a);\n```\n结果为？';
    const segments = parseCodeSegments(text);
    expect(segments).toEqual([
      { kind: 'text', content: '请分析下方代码输出：' },
      { kind: 'code', content: 'const a = 1;\nconsole.log(a);' },
      { kind: 'text', content: '结果为？' },
    ]);
  });
});
