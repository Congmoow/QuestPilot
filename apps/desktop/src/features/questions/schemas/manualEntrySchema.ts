import { z } from 'zod';
import type { CreateQuestionInput, QuestionOption, QuestionType } from '../../../api';
import { countFillBlanks } from '../../../lib/fillBlank';

export type ManualEntryFormValues = {
  type: QuestionType;
  content: string;
  options: QuestionOption[];
  answer: string;
  answers: string[];
  fillAnswers: string[];
  analysis: string;
};

const optionSchema = z.object({
  id: z.string().min(1),
  text: z.string(),
});

const baseFields = {
  bankId: z.number({ message: '请选择题库' }).int().positive('请选择题库'),
  content: z.string().trim().min(1, '题干内容不能为空'),
  options: z.array(optionSchema),
  answer: z.string(),
  answers: z.array(z.string()),
  fillAnswers: z.array(z.string()),
  analysis: z.string(),
};

const singleVariantSchema = z
  .object({
    ...baseFields,
    type: z.literal('single'),
  })
  .superRefine((val, ctx) => {
    const valid = val.options.filter((opt) => opt.text.trim() !== '');
    if (valid.length < 2) {
      ctx.addIssue({ code: 'custom', message: '单选题至少需要 2 个非空选项' });
    }
    if (!val.answer) {
      ctx.addIssue({ code: 'custom', message: '请选择正确答案' });
      return;
    }
    const target = val.options.find((opt) => opt.id === val.answer);
    if (!target || target.text.trim() === '') {
      ctx.addIssue({ code: 'custom', message: '所选正确答案对应的选项内容不能为空' });
    }
  });

const multipleVariantSchema = z
  .object({
    ...baseFields,
    type: z.literal('multiple'),
  })
  .superRefine((val, ctx) => {
    const valid = val.options.filter((opt) => opt.text.trim() !== '');
    if (valid.length < 2) {
      ctx.addIssue({ code: 'custom', message: '多选题至少需要 2 个非空选项' });
    }
    if (val.answers.length === 0) {
      ctx.addIssue({ code: 'custom', message: '请选择至少一个正确答案' });
      return;
    }
    const hasEmptyAnswer = val.answers.some((id) => {
      const target = val.options.find((opt) => opt.id === id);
      return !target || target.text.trim() === '';
    });
    if (hasEmptyAnswer) {
      ctx.addIssue({
        code: 'custom',
        message: '所选正确答案包含空白选项，请填写内容或取消勾选',
      });
    }
  });

const booleanVariantSchema = z
  .object({
    ...baseFields,
    type: z.literal('boolean'),
  })
  .superRefine((val, ctx) => {
    if (!val.answer) {
      ctx.addIssue({ code: 'custom', message: '请选择正确答案' });
    }
  });

const fillVariantSchema = z
  .object({
    ...baseFields,
    type: z.literal('fill'),
  })
  .superRefine((val, ctx) => {
    const blankCount = countFillBlanks(val.content);
    if (blankCount === 0) {
      ctx.addIssue({
        code: 'custom',
        message: '填空题题干中必须包含至少一个空栏标记（___、＿＿、（ ）或 ( )）',
      });
      return;
    }
    const emptyFill = Array.from({ length: blankCount }).some(
      (_, i) => !(val.fillAnswers[i] && val.fillAnswers[i].trim() !== ''),
    );
    if (emptyFill) {
      ctx.addIssue({ code: 'custom', message: '请填写所有空栏的答案' });
    }
  });

const shortVariantSchema = z.object({
  ...baseFields,
  type: z.literal('short'),
});

/**
 * 基于题型判别联合的 Zod 4 手动录题校验契约。
 */
export const manualEntrySchema = z.discriminatedUnion('type', [
  singleVariantSchema,
  multipleVariantSchema,
  booleanVariantSchema,
  fillVariantSchema,
  shortVariantSchema,
]);

export function validateManualEntry(
  bankId: number | null,
  values: ManualEntryFormValues,
): { ok: true } | { ok: false; errors: string[] } {
  const result = manualEntrySchema.safeParse({
    ...values,
    bankId: bankId ?? undefined,
  });
  if (result.success) {
    return { ok: true };
  }
  const uniqueMessages = Array.from(new Set(result.error.issues.map((issue) => issue.message)));
  return { ok: false, errors: uniqueMessages };
}

export function buildManualEntrySubmitPayload(
  bankId: number,
  values: ManualEntryFormValues,
): CreateQuestionInput & { bankId: number } {
  const data: CreateQuestionInput & { bankId: number } = {
    bankId,
    type: values.type,
    content: values.content.trim(),
    answer: '',
    analysis: values.analysis.trim() || null,
  };

  if (values.type === 'single' || values.type === 'multiple') {
    const nonEmpty = values.options.filter((opt) => opt.text.trim() !== '');
    const idMap = new Map<string, string>();
    const reindexed = nonEmpty.map((opt, idx) => {
      const newId = String.fromCharCode(65 + idx);
      idMap.set(opt.id, newId);
      return { id: newId, text: opt.text.trim() };
    });
    data.options = reindexed;
    if (values.type === 'single') {
      data.answer = idMap.get(values.answer) || values.answer;
    } else {
      data.answer = values.answers
        .map((id) => idMap.get(id))
        .filter((id): id is string => Boolean(id))
        .sort()
        .join('|');
    }
  } else if (values.type === 'boolean') {
    data.answer = values.answer;
  } else if (values.type === 'fill') {
    const blankCount = countFillBlanks(values.content);
    data.answer = values.fillAnswers
      .slice(0, blankCount)
      .map((a) => a.trim())
      .join('|');
  } else if (values.type === 'short') {
    data.answer = values.answer.trim();
  }

  return data;
}
