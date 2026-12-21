import type { CreateQuestionInput } from '../../../api';
import { countFillBlanks } from '../../../lib/fillBlank';
import { normalizeBooleanAnswer, normalizeChoiceAnswer } from '../../../lib/questionNormalize';
import { QUESTION_TYPE_ALIAS_MAP } from '../../../lib/questionTypes';

type RawJsonQuestion = {
  type?: unknown;
  content?: unknown;
  question?: unknown;
  answer?: unknown;
  analysis?: unknown;
  options?: unknown;
  题型?: unknown;
  题目?: unknown;
  答案?: unknown;
  解析?: unknown;
  选项?: unknown;
};

/**
 * 解析 JSON 格式题库文本并规范化为 `CreateQuestionInput[]`。
 * 语法错误会保留原始 `SyntaxError` 以便调用方给出精准提示。
 */
export function parseJsonQuestionsText(text: string): CreateQuestionInput[] {
  let data = JSON.parse(text.trim());
  if (!Array.isArray(data)) data = [data];

  return (data as RawJsonQuestion[]).map((item, index) => {
    const type = item.type || item.题型 || 'short';
    const content = String(item.content || item.题目 || item.question || '');
    const answer = item.answer ?? item.答案 ?? '';
    const analysis = String(item.analysis || item.解析 || '');
    const options = item.options || item.选项 || null;
    const normalizedType = QUESTION_TYPE_ALIAS_MAP[String(type)] || 'short';
    if (!content) throw new Error(`第 ${index + 1} 道题目缺少题目内容`);

    let normalizedOptions = null;
    if (options && (normalizedType === 'single' || normalizedType === 'multiple')) {
      if (Array.isArray(options)) {
        normalizedOptions = options.map((opt, i) => {
          if (typeof opt === 'string') {
            const match = opt.match(/^([A-Z])[.、．]\s*(.+)$/);
            return match
              ? { id: match[1], text: match[2] }
              : { id: String.fromCharCode(65 + i), text: opt };
          }
          return opt as { id: string; text: string };
        });
      }
    }

    let normalizedAnswer = String(answer ?? '');
    if (normalizedType === 'multiple') normalizedAnswer = normalizeChoiceAnswer(answer, true);
    if (normalizedType === 'single') normalizedAnswer = normalizeChoiceAnswer(answer, false);
    if (normalizedType === 'fill') {
      const blankCount = countFillBlanks(content);
      if (blankCount === 0) throw new Error(`第 ${index + 1} 道填空题题干必须包含空栏标记`);
      if (Array.isArray(answer)) {
        normalizedAnswer = answer.join('|');
      } else if (typeof answer === 'string' && blankCount > 1 && !answer.includes('|')) {
        normalizedAnswer = answer.replace(/[,，、;；]+/g, '|');
      }
      const answerCount = normalizedAnswer.split('|').length;
      if (answerCount !== blankCount) {
        throw new Error(
          `第 ${index + 1} 道填空题答案数量(${answerCount})与空栏数量(${blankCount})不匹配`,
        );
      }
    }
    if (normalizedType === 'boolean') normalizedAnswer = normalizeBooleanAnswer(answer);

    return {
      type: normalizedType,
      content,
      answer: normalizedAnswer,
      analysis,
      ...(normalizedOptions && { options: normalizedOptions }),
    };
  });
}
