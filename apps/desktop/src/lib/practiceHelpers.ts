import type { Question } from '@questpilot/bindings';
import { getEffectiveBlankCount } from './fillBlank';
import { areMathExpressionsEquivalentSync } from './mathGrading';
import type { PracticeAnswerValue, PracticeQuestion } from '../types/viewModels';

export const shuffleArray = <T>(array: T[]): T[] => {
  const arr = [...array];
  for (let i = arr.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [arr[i], arr[j]] = [arr[j], arr[i]];
  }
  return arr;
};

export const shuffleQuestionOptions = (question: PracticeQuestion): PracticeQuestion => {
  const originalOptions = Array.isArray(question.options) ? question.options : [];
  const shuffledOptions = shuffleArray(originalOptions);

  const idMap = new Map<string, string>();
  const remappedOptions = shuffledOptions.map((opt, index) => {
    const newId = String.fromCharCode(65 + index);
    if (opt && opt.id != null) idMap.set(String(opt.id), newId);
    return { ...opt, id: newId };
  });

  let remappedAnswer = question.answer;
  if (typeof question.answer === 'string' && question.answer.length > 0) {
    if (question.type === 'multiple') {
      remappedAnswer = question.answer
        .split('|')
        .map((a) => idMap.get(a) || a)
        .sort()
        .join('|');
    } else if (question.type === 'single') {
      remappedAnswer = idMap.get(question.answer) || question.answer;
    }
  }

  return { ...question, options: remappedOptions, answer: remappedAnswer };
};

export const normalizeFillAnswer = (
  value: PracticeAnswerValue | undefined,
  blankCount: number,
): string[] => {
  const n = Math.max(0, Number(blankCount) || 0);
  const arr = Array.isArray(value) ? value : typeof value === 'string' ? value.split('|') : [];

  const normalized = arr.map((v) => String(v ?? ''));
  while (normalized.length < n) normalized.push('');
  if (normalized.length > n) normalized.length = n;
  return normalized;
};

const EDGE_PUNCTUATION_RE =
  /^[，。、；：！？,.;:!?"'“”‘’`~·…\s]+|[，。、；：！？,.;:!?"'“”‘’`~·…\s]+$/g;
const LOOSE_DECORATIVE_RE = /[，。、；：！？,.;:!?"'“”‘’`~·…《》【】\s]+/g;
const SENSITIVE_OPERATOR_RE = /[+\-*/=<>!^]/;

const normalizeComparableText = (s: string) =>
  s
    .normalize('NFKC')
    .trim()
    .toLowerCase()
    .replace(/\s+/g, ' ')
    .replace(EDGE_PUNCTUATION_RE, '')
    .replace(/[，、；;]/g, ',')
    .replace(/：/g, ':')
    .replace(/\s*([/,;:\-()[\]])\s*/g, '$1');

const stripLoosePunctuation = (s: string) =>
  s.normalize('NFKC').trim().toLowerCase().replace(LOOSE_DECORATIVE_RE, '');

/**
 * 判断单个填空空位在本地规则下是否与参考答案等价：
 * 1) 精确 / 忽略多余空格、全半角与收尾标点；
 * 2) 不含数学/比较运算符时忽略装饰性标点与空格（如 `O(n log n)` vs `O(nlogn)`、`TCP，IP` vs `TCP, IP`）；
 * 3) 数学表达式交由符号代数引擎判等价（如 `1/2` vs `0.5`）。
 */
export const isFillBlankCorrect = (expectedRaw: string, actualRaw: string): boolean => {
  const expectedTrimmed = expectedRaw.trim();
  const actualTrimmed = actualRaw.trim();
  if (!expectedTrimmed && !actualTrimmed) return true;
  if (!expectedTrimmed || !actualTrimmed) return false;

  const expected = normalizeComparableText(expectedRaw);
  const actual = normalizeComparableText(actualRaw);
  if (expected && expected === actual) return true;

  if (areMathExpressionsEquivalentSync(expectedRaw, actualRaw)) return true;

  if (!SENSITIVE_OPERATOR_RE.test(expectedRaw) && !SENSITIVE_OPERATOR_RE.test(actualRaw)) {
    const looseExpected = stripLoosePunctuation(expectedRaw);
    const looseActual = stripLoosePunctuation(actualRaw);
    if (looseExpected && looseExpected === looseActual) return true;
  }

  return false;
};

export const isFillAnswerCorrect = (
  question: Pick<Question, 'content' | 'answer'>,
  userValue: PracticeAnswerValue | undefined,
): boolean => {
  const blankCount = getEffectiveBlankCount(question?.content, question?.answer);
  const rawCorrect = normalizeFillAnswer(question?.answer, blankCount);
  const rawUser = normalizeFillAnswer(userValue, blankCount);
  if (blankCount <= 0) return false;
  for (let i = 0; i < blankCount; i++) {
    if (!isFillBlankCorrect(rawCorrect[i], rawUser[i])) {
      return false;
    }
  }
  return true;
};
