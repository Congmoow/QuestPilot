import { describe, expect, it } from 'vitest';
import { isFillAnswerCorrect, isFillBlankCorrect } from '../../../src/lib/practiceHelpers';

describe('填空题本地容错判分', () => {
  it('忽略多余空格、全半角与收尾标点，避免误判', () => {
    expect(isFillBlankCorrect('HTTP', '  HTTP。 ')).toBe(true);
    expect(isFillBlankCorrect('HTTP', 'ＨＴＴＰ')).toBe(true);
    expect(isFillBlankCorrect('TCP/IP', 'TCP / IP')).toBe(true);
    expect(isFillBlankCorrect('HyperText Markup Language', 'HyperText   Markup  Language!')).toBe(
      true,
    );
    expect(isFillBlankCorrect('先进先出', '先进先出！')).toBe(true);
    expect(isFillBlankCorrect('O(n log n)', 'O(nlogn)')).toBe(true);
    expect(isFillBlankCorrect('A, B, C', 'A、B、C')).toBe(true);
  });

  it('严格保护正负号与数学/比较运算符，避免把错答案误判为正确', () => {
    expect(isFillBlankCorrect('-5', '5')).toBe(false);
    expect(isFillBlankCorrect('a != b', 'a == b')).toBe(false);
    expect(isFillBlankCorrect('x + y', 'x - y')).toBe(false);
  });

  it('语义同义词但字面不同的填空留给 AI 语义判卷处理', () => {
    expect(
      isFillAnswerCorrect({ content: 'TCP 的中文全称是 ___', answer: '传输控制协议' }, ['TCP协议']),
    ).toBe(false);

    expect(
      isFillAnswerCorrect(
        { content: 'HTTP 默认端口是 ___，HTTPS 默认端口是 ___', answer: '80|443' },
        [' 80。 ', '443 '],
      ),
    ).toBe(true);
  });
});
