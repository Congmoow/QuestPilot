import { describe, expect, it } from 'vitest';
import { countFillBlanks, getEffectiveBlankCount } from '../../../src/lib/fillBlank';
import { isFillAnswerCorrect } from '../../../src/lib/practiceHelpers';

describe('fillBlank helpers', () => {
  it('不会误判代码变量下划线和函数调用空括号', () => {
    expect(countFillBlanks('在 Python 中 user_id 字段和 main() 函数的空位是 ___')).toBe(1);
    expect(countFillBlanks('调用 foo() 后返回 __init__ 中的值，答案填入（ ）')).toBe(1);
  });

  it('兼容常见空栏标记', () => {
    expect(countFillBlanks('空1：___，空2：＿＿，空3：（ ），空4：( )')).toBe(4);
    expect(countFillBlanks('空格包裹单下划线 _ 也应识别')).toBe(1);
  });

  it('题干无空栏标记时按答案段数兜底防止死锁', () => {
    expect(getEffectiveBlankCount('请写出 TCP 三次握手的两个关键标志位', 'SYN|ACK')).toBe(2);
    expect(getEffectiveBlankCount('请写出 HTTP 默认端口', '80')).toBe(1);
    expect(isFillAnswerCorrect({ content: 'HTTP 默认端口是？', answer: '80' }, [' 80 '])).toBe(
      true,
    );
  });
});
