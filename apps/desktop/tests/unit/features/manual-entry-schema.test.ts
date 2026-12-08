import { describe, expect, it } from 'vitest';
import {
  buildManualEntrySubmitPayload,
  validateManualEntry,
  type ManualEntryFormValues,
} from '../../../src/features/questions/schemas/manualEntrySchema';

const baseValues = (overrides: Partial<ManualEntryFormValues> = {}): ManualEntryFormValues => ({
  type: 'single',
  content: '测试题干',
  options: [
    { id: 'A', text: '选项一' },
    { id: 'B', text: '' },
    { id: 'C', text: '选项三' },
  ],
  answer: 'C',
  answers: [],
  fillAnswers: [],
  analysis: '解析内容',
  ...overrides,
});

describe('手动录题 Zod 4 判别联合校验与载荷规范化', () => {
  it('未选择题库或题干为空时拦截提交', () => {
    const res = validateManualEntry(null, baseValues({ content: '   ' }));
    expect(res.ok).toBe(false);
    if (!res.ok) {
      expect(res.errors).toContain('请选择题库');
      expect(res.errors).toContain('题干内容不能为空');
    }
  });

  it('单选题跳过空选项自动连续重编号并同步重映射答案字母', () => {
    const values = baseValues();
    expect(validateManualEntry(1, values)).toEqual({ ok: true });

    const payload = buildManualEntrySubmitPayload(1, values);
    expect(payload.options).toEqual([
      { id: 'A', text: '选项一' },
      { id: 'B', text: '选项三' },
    ]);
    expect(payload.answer).toBe('B');
  });

  it('多选题要求至少一个非空正确答案并按字母序拼接', () => {
    const bad = validateManualEntry(1, baseValues({ type: 'multiple', answers: ['B'] }));
    expect(bad.ok).toBe(false);

    const goodValues = baseValues({ type: 'multiple', answers: ['C', 'A'] });
    expect(validateManualEntry(1, goodValues)).toEqual({ ok: true });
    const payload = buildManualEntrySubmitPayload(1, goodValues);
    expect(payload.answer).toBe('A|B');
  });

  it('填空题严格检查题干空栏与答案数量一致', () => {
    const noBlank = validateManualEntry(
      1,
      baseValues({ type: 'fill', content: '没有空栏的句子', fillAnswers: [] }),
    );
    expect(noBlank.ok).toBe(false);

    const validFill = baseValues({
      type: 'fill',
      content: 'HTTP 默认端口 ___，HTTPS 默认端口 ___。',
      fillAnswers: [' 80 ', ' 443 '],
    });
    expect(validateManualEntry(1, validFill)).toEqual({ ok: true });
    expect(buildManualEntrySubmitPayload(1, validFill).answer).toBe('80|443');
  });

  it('判断题与简答题按各自规则校验', () => {
    expect(validateManualEntry(1, baseValues({ type: 'boolean', answer: '' })).ok).toBe(false);
    expect(validateManualEntry(1, baseValues({ type: 'boolean', answer: '正确' })).ok).toBe(true);
    expect(validateManualEntry(1, baseValues({ type: 'short', answer: '' })).ok).toBe(true);
  });
});
