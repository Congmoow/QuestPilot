import { describe, expect, it } from 'vitest';
import {
  extractPtaProblemSetIdClient,
  isPtaObjectiveType,
  normalizePtaQuestionForImport,
  ptaTypeLabel,
} from '../../../src/features/csv-import/utils/ptaHelpers';

describe('PTA 导入辅助函数', () => {
  it('仅从纯数字 ID 或 pintia.cn 域名链接提取题集 ID', () => {
    expect(extractPtaProblemSetIdClient('994805046380707840')).toBe('994805046380707840');
    expect(
      extractPtaProblemSetIdClient(
        'https://pintia.cn/problem-sets/994805046380707840/exam/problems/type/7',
      ),
    ).toBe('994805046380707840');
    expect(extractPtaProblemSetIdClient('https://www.pintia.cn/exams/12345/overview')).toBe(
      '12345',
    );
    expect(extractPtaProblemSetIdClient('https://evil.example/problem-sets/12345')).toBeNull();
    expect(extractPtaProblemSetIdClient('not-an-id')).toBeNull();
    expect(extractPtaProblemSetIdClient('')).toBeNull();
  });

  it('区分客观题与编程/主观题并输出中文题型标签', () => {
    expect(isPtaObjectiveType('TRUE_OR_FALSE')).toBe(true);
    expect(isPtaObjectiveType('MULTIPLE_CHOICE')).toBe(true);
    expect(isPtaObjectiveType('FILL_IN_THE_BLANK')).toBe(true);
    expect(isPtaObjectiveType('PROGRAMMING')).toBe(false);
    expect(isPtaObjectiveType('FUNCTION')).toBe(false);
    expect(ptaTypeLabel('PROGRAMMING')).toBe('编程题');
    expect(ptaTypeLabel('TRUE_OR_FALSE')).toBe('判断题');
  });

  it('标准化题目载荷并支持手动覆写答案', () => {
    const normalized = normalizePtaQuestionForImport(
      {
        ptaType: 'MULTIPLE_CHOICE',
        label: '2-1',
        missingAnswer: true,
        answerSource: 'none',
        question: {
          type: 'single',
          content: 'HTTP 默认端口？',
          options: [
            { id: 'A', text: '80' },
            { id: 'B', text: '443' },
          ],
          answer: '',
          analysis: null,
        },
      },
      ' A ',
    );
    expect(normalized).toEqual({
      type: 'single',
      content: 'HTTP 默认端口？',
      options: [
        { id: 'A', text: '80' },
        { id: 'B', text: '443' },
      ],
      answer: 'A',
      analysis: null,
    });
  });
});
