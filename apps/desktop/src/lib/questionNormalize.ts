import { countFillBlanks } from './fillBlank';

export type NormalizedQuestionType = 'single' | 'multiple' | 'boolean' | 'fill' | 'short';

export interface NormalizedQuestionOption {
  id: string;
  text: string;
}

export interface NormalizedQuestionInput {
  type: NormalizedQuestionType;
  content: string;
  answer: string;
  analysis?: string | null;
  options?: NormalizedQuestionOption[] | null;
}

export const normalizeBooleanAnswer = (answer: unknown): string => {
  if (answer === true) return '正确';
  if (answer === false) return '错误';
  const raw = String(answer ?? '').trim();
  const lower = raw.toLowerCase();
  const trueValues = ['正确', '对', '是', '√', 'true', 't', 'yes', 'y', '1'];
  const falseValues = ['错误', '错', '否', '×', 'false', 'f', 'no', 'n', '0'];
  if (trueValues.includes(raw) || trueValues.includes(lower)) return '正确';
  if (falseValues.includes(raw) || falseValues.includes(lower)) return '错误';
  return raw;
};

export const normalizeChoiceAnswer = (answer: unknown, multiple = false): string => {
  if (Array.isArray(answer)) {
    return answer
      .map((a) => normalizeChoiceAnswer(a, false))
      .filter(Boolean)
      .join('|');
  }
  const raw = String(answer ?? '')
    .trim()
    .toUpperCase();
  if (!raw) return raw;
  const parts = raw
    .replace(/[，,、;；\s]+/g, '|')
    .split('|')
    .map((part) => part.trim())
    .filter(Boolean);
  const letters: string[] = [];
  for (const part of parts) {
    if (/^[A-Z]+$/.test(part)) {
      letters.push(...part.split(''));
      continue;
    }
    const match = part.match(/^([A-Z])(?:\s*[.、．:：)]|\s|$)/) || part.match(/[A-Z]/);
    if (match) letters.push(match[1] || match[0]);
  }
  const uniqueLetters = [...new Set(letters)];
  if (multiple) return uniqueLetters.join('|');
  return uniqueLetters[0] || raw;
};

export type ParseChunkError = { chunkIndex?: number; message?: string };

export const getChunkIndex = (item: ParseChunkError, fallbackIndex: number): number => {
  const parsed = Number(item?.chunkIndex);
  return Number.isFinite(parsed) ? parsed : fallbackIndex;
};

const VALID_TYPES = new Set<NormalizedQuestionType>([
  'single',
  'multiple',
  'boolean',
  'fill',
  'short',
]);

function normalizeText(value: string): string {
  return value.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
}

export interface RawParsedQuestionInput {
  type: string;
  content: string;
  options?: Array<{ id?: string; text: string }>;
  answer?: string;
  analysis?: string | null;
  answerUncertain?: boolean;
}

export function normalizeParsedQuestion(
  raw: RawParsedQuestionInput,
): NormalizedQuestionInput | null {
  const content = normalizeText(raw.content || '');
  if (!content) return null;

  let qType: NormalizedQuestionType = VALID_TYPES.has(raw.type as NormalizedQuestionType)
    ? (raw.type as NormalizedQuestionType)
    : 'short';

  const rawOptions = Array.isArray(raw.options)
    ? raw.options
        .map((opt, idx) => ({
          id: (opt.id || String.fromCharCode(65 + idx)).trim().toUpperCase(),
          text: normalizeText(opt.text || ''),
        }))
        .filter((opt) => opt.text.length > 0)
    : [];

  let answer = raw.answerUncertain ? '' : normalizeText(raw.answer || '');
  if (answer) {
    if (qType === 'single') {
      answer = normalizeChoiceAnswer(answer, false);
    } else if (qType === 'multiple') {
      answer = normalizeChoiceAnswer(answer, true);
    } else if (qType === 'boolean') {
      answer = normalizeBooleanAnswer(answer);
    } else if (qType === 'fill') {
      const blankCount = countFillBlanks(content);
      if (blankCount === 0) {
        qType = 'short';
      } else if (blankCount > 1 && !answer.includes('|')) {
        answer = answer.replace(/[,，、;；]+/g, '|');
      }
    }
  } else if (qType === 'fill' && countFillBlanks(content) === 0) {
    qType = 'short';
  }

  const options =
    (qType === 'single' || qType === 'multiple') && rawOptions.length > 0 ? rawOptions : undefined;
  const analysis = normalizeText(raw.analysis || '');

  return {
    type: qType,
    content,
    answer,
    analysis,
    ...(options ? { options } : {}),
  };
}

export function buildQuestionFingerprint(q: NormalizedQuestionInput): string {
  const normStem = normalizeText(q.content).replace(/\s+/g, ' ').toLowerCase();
  const normOpts = (q.options ?? [])
    .map(
      (o) =>
        `${o.id.trim().toUpperCase()}:${normalizeText(o.text).replace(/\s+/g, ' ').toLowerCase()}`,
    )
    .join('|');
  return `${q.type}::${normStem}::${normOpts}`;
}

export interface MergeDedupResult<T extends NormalizedQuestionInput = NormalizedQuestionInput> {
  merged: T[];
  addedCount: number;
  skippedCount: number;
}

export function mergeQuestionsWithDedup<T extends NormalizedQuestionInput>(
  existing: T[],
  incoming: T[],
  append: boolean,
): MergeDedupResult<T> {
  const base = append ? [...existing] : [];
  const seen = new Set<string>(base.map(buildQuestionFingerprint));
  let addedCount = 0;
  let skippedCount = 0;

  for (const item of incoming) {
    const fp = buildQuestionFingerprint(item);
    if (seen.has(fp)) {
      skippedCount += 1;
      continue;
    }
    seen.add(fp);
    base.push(item);
    addedCount += 1;
  }

  return {
    merged: base,
    addedCount,
    skippedCount,
  };
}
