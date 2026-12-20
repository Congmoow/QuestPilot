import type {
  CreateQuestionInput,
  PtaImportedQuestion,
  QuestionOption,
  QuestionType,
} from '../../../api';

const PTA_OBJECTIVE_TYPES = new Set([
  'TRUE_OR_FALSE',
  'MULTIPLE_CHOICE',
  'MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER',
  'FILL_IN_THE_BLANK',
  'FILL_IN_THE_BLANKS',
]);

export const PTA_TYPE_LABELS: Record<string, string> = {
  TRUE_OR_FALSE: '判断题',
  MULTIPLE_CHOICE: '单选题',
  MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER: '多选题',
  FILL_IN_THE_BLANK: '填空题',
  FILL_IN_THE_BLANKS: '填空题',
  PROGRAMMING: '编程题',
  FUNCTION: '函数题',
  CODE_COMPLETION: '代码补全',
  SUBJECTIVE: '主观题',
};

export function isPtaObjectiveType(ptaType: string): boolean {
  return PTA_OBJECTIVE_TYPES.has(ptaType.toUpperCase());
}

export function ptaTypeLabel(ptaType: string): string {
  return PTA_TYPE_LABELS[ptaType.toUpperCase()] ?? ptaType;
}

export function extractPtaProblemSetIdClient(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^\d{1,24}$/.test(trimmed)) return trimmed;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return null;
    const host = parsed.hostname.toLowerCase();
    if (host !== 'pintia.cn' && !host.endsWith('.pintia.cn')) return null;
    const parts = parsed.pathname.split('/').filter(Boolean);
    for (let i = 0; i < parts.length - 1; i += 1) {
      if (
        (parts[i] === 'problem-sets' || parts[i] === 'exams') &&
        /^\d{1,24}$/.test(parts[i + 1])
      ) {
        return parts[i + 1];
      }
    }
    return null;
  } catch {
    return null;
  }
}

export function normalizePtaQuestionForImport(
  item: PtaImportedQuestion,
  answerOverride?: string,
): CreateQuestionInput {
  const rawOptions = item.question.options;
  const options: QuestionOption[] | null = Array.isArray(rawOptions)
    ? rawOptions
        .filter(
          (entry): entry is { id: string; text: string } =>
            Boolean(entry) &&
            typeof entry === 'object' &&
            typeof (entry as { id?: unknown }).id === 'string' &&
            typeof (entry as { text?: unknown }).text === 'string',
        )
        .map((entry) => ({ id: entry.id, text: entry.text }))
    : null;

  return {
    type: item.question.type as QuestionType,
    content: item.question.content,
    options,
    answer: (answerOverride ?? item.question.answer).trim(),
    analysis: item.question.analysis ?? null,
  };
}
