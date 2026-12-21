import type { CreateQuestionInput, QuestionType, WebCollectorRawQuestion } from '../../../api';
import { countFillBlanks } from '../../../lib/fillBlank';
import { normalizeBooleanAnswer, normalizeChoiceAnswer } from '../../ai-import/utils/normalize';

const VALID_TYPES = new Set<QuestionType>(['single', 'multiple', 'boolean', 'fill', 'short']);

function normalizeText(value: string): string {
  return value.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
}

export function buildQuestionFingerprint(q: CreateQuestionInput): string {
  const normStem = normalizeText(q.content).replace(/\s+/g, ' ').toLowerCase();
  const normOpts = (q.options ?? [])
    .map(
      (o) =>
        `${o.id.trim().toUpperCase()}:${normalizeText(o.text).replace(/\s+/g, ' ').toLowerCase()}`,
    )
    .join('|');
  return `${q.type}::${normStem}::${normOpts}`;
}

export function normalizeCollectedQuestion(
  raw: WebCollectorRawQuestion,
): CreateQuestionInput | null {
  const content = normalizeText(raw.content || '');
  if (!content) return null;

  let qType: QuestionType = VALID_TYPES.has(raw.type as QuestionType)
    ? (raw.type as QuestionType)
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

export interface NormalizedWebBatch {
  questions: CreateQuestionInput[];
  uncertainCount: number;
  imageQuestionCount: number;
}

export function normalizeCollectedQuestions(
  rawItems: WebCollectorRawQuestion[],
): NormalizedWebBatch {
  const questions: CreateQuestionInput[] = [];
  let uncertainCount = 0;
  let imageQuestionCount = 0;

  for (const item of rawItems) {
    const normalized = normalizeCollectedQuestion(item);
    if (!normalized) continue;
    if (!normalized.answer.trim() || item.answerUncertain) {
      uncertainCount += 1;
    }
    if (item.imageCount > 0 || normalized.content.includes('qp-media://')) {
      imageQuestionCount += 1;
    }
    questions.push(normalized);
  }

  return { questions, uncertainCount, imageQuestionCount };
}

export interface MergeDedupResult {
  merged: CreateQuestionInput[];
  addedCount: number;
  skippedCount: number;
}

export function mergeQuestionsWithDedup(
  existing: CreateQuestionInput[],
  incoming: CreateQuestionInput[],
  append: boolean,
): MergeDedupResult {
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
