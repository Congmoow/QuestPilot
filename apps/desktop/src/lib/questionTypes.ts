export type QuestionTypeId = 'single' | 'multiple' | 'boolean' | 'fill' | 'short';

export interface QuestionTypeSpec {
  readonly id: QuestionTypeId;
  readonly label: string;
  readonly aliases: readonly string[];
}

/**
 * 全站唯一的题型元数据真源：
 * 同时驱动筛选项、表单选项、图表顺序、展示标签与 JSON/文本别名解析。
 */
export const QUESTION_TYPE_SPECS: readonly QuestionTypeSpec[] = [
  { id: 'single', label: '单选题', aliases: ['single', '单选题', '单选'] },
  { id: 'multiple', label: '多选题', aliases: ['multiple', '多选题', '多选'] },
  { id: 'boolean', label: '判断题', aliases: ['boolean', '判断题', '判断'] },
  { id: 'fill', label: '填空题', aliases: ['fill', '填空题', '填空'] },
  { id: 'short', label: '简答题', aliases: ['short', '简答题', '简答'] },
];

export const QUESTION_TYPE_ORDER: readonly QuestionTypeId[] = QUESTION_TYPE_SPECS.map(
  (spec) => spec.id,
);

export const QUESTION_TYPE_OPTIONS: ReadonlyArray<{ value: QuestionTypeId; label: string }> =
  QUESTION_TYPE_SPECS.map((spec) => ({ value: spec.id, label: spec.label }));

export const QUESTION_TYPE_LABEL_MAP: Record<QuestionTypeId, string> = Object.fromEntries(
  QUESTION_TYPE_SPECS.map((spec) => [spec.id, spec.label]),
) as Record<QuestionTypeId, string>;

export const QUESTION_TYPE_ALIAS_MAP: Record<string, QuestionTypeId> = Object.fromEntries(
  QUESTION_TYPE_SPECS.flatMap((spec) => spec.aliases.map((alias) => [alias, spec.id])),
) as Record<string, QuestionTypeId>;
