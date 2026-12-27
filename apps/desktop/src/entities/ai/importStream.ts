import { z } from 'zod';
import api, { type AiImageInput, type CreateQuestionInput, type QuestionType } from '../../api';
import { QuestionTypeSchema } from '../../api/schemas';
import { countFillBlanks } from '../../lib/fillBlank';
import {
  normalizeBooleanAnswer,
  normalizeChoiceAnswer,
  type ParseChunkError,
} from '../../lib/questionNormalize';
import { isAbortError } from './chatStream';
import { createProxyLanguageModel } from './providerFactory';
import type { ProxyFetchTransport } from './proxyFetch';

const DEFAULT_MAX_CHARS_PER_CHUNK = 3000;
const MAX_IMAGES_PER_OCR_CHUNK = 3;

export const StreamedQuestionOptionSchema = z.object({
  id: z.string().describe('选项编号，如 A、B、C、D'),
  text: z.string().describe('选项具体文本内容'),
});

export const StreamedQuestionElementSchema = z.object({
  type: QuestionTypeSchema.describe(
    '题型：single单选 / multiple多选 / boolean判断 / fill填空 / short简答',
  ),
  content: z.string().describe('完整题干，保留原有数学公式（使用 $...$ 或 $$...$$）'),
  options: z
    .array(StreamedQuestionOptionSchema)
    .optional()
    .describe('仅 single/multiple 选择题填写选项数组'),
  answer: z.string().describe('标准答案：多选用 | 分隔，判断用 正确/错误，多空填空用 | 分隔'),
  analysis: z.string().optional().describe('题目解析（如有则填写）'),
});

export type RawStreamedQuestion = z.infer<typeof StreamedQuestionElementSchema>;

export interface StreamParseProgress {
  currentChunk: number;
  totalChunks: number;
  parsedCount: number;
}

export interface StreamParseResult {
  questions: CreateQuestionInput[];
  chunkErrors: ParseChunkError[];
  chunks: { total: number; success: number };
  aborted: boolean;
}

const TEXT_IMPORT_SYSTEM_PROMPT = `你是 QuestPilot 的专业题目结构化解析助手。请把用户提供的文本精准拆分为题目数组，每道题严格遵循指定 Schema：
- type: single（单选）/ multiple（多选）/ boolean（判断）/ fill（填空）/ short（简答）
- content: 完整题干；数学公式保持标准 LaTeX（行内 $...$，独立 $$...$$）；填空题题干保留 ___ 空栏标记
- options: 仅 single / multiple 填写 [{ id: "A", text: "..." }, ...]；其他题型省略
- answer: single 为单个字母（如 "A"）；multiple 用 "|" 分隔（如 "A|C"）；boolean 统一为 "正确" 或 "错误"；fill 多空用 "|" 分隔；short 为参考答案
- analysis: 解析说明（如有则保留，没有可留空字符串）

要求：逐题完整提取，不要编造输入中不存在的题目；严格按目标 JSON Schema（顶层为包含 elements 数组的 JSON 对象）输出，不要输出 Markdown 代码块或多余解释文字。`;

const OCR_IMPORT_SYSTEM_PROMPT = `${TEXT_IMPORT_SYSTEM_PROMPT}

图片 OCR 专项识别要求：
1. 逐字精准 OCR 识别图片中的印刷体与清晰手写体题目、选项、答案与解析，保留原始题干语义。
2. 数学公式、分式、根号、上下标、矩阵与希腊字母统一转为标准 LaTeX 语法（行内 $...$，独立 $$...$$）。
3. 自动忽略试卷页眉页脚、水印、边角遮挡与无关草稿；若图片中未标明答案，可结合学科知识给出准确参考答案并在解析中注明。`;

export function normalizeStreamedQuestion(raw: RawStreamedQuestion): CreateQuestionInput | null {
  const content = raw.content.trim();
  if (!content) return null;

  let qType: QuestionType = raw.type;
  const rawOptions = Array.isArray(raw.options)
    ? raw.options
        .map((opt, idx) => ({
          id: (opt.id || String.fromCharCode(65 + idx)).trim().toUpperCase(),
          text: opt.text.trim(),
        }))
        .filter((opt) => opt.text.length > 0)
    : [];

  let answer = (raw.answer ?? '').trim();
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

  const options =
    (qType === 'single' || qType === 'multiple') && rawOptions.length > 0 ? rawOptions : undefined;
  const analysis = raw.analysis?.trim() || '';

  return {
    type: qType,
    content,
    answer,
    analysis,
    ...(options ? { options } : {}),
  };
}

/**
 * 按题号边界与标题边界切分长文本，确保每段既不超过 token 窗口又不把一道题从中间劈断。
 */
export function splitTextIntoParseChunks(
  content: string,
  maxChars = DEFAULT_MAX_CHARS_PER_CHUNK,
): string[] {
  const normalized = content.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
  if (!normalized) return [];
  if (normalized.length <= maxChars) return [normalized];

  const lines = normalized.split('\n');
  const chunks: string[] = [];
  let current = '';

  const isBoundaryLine = (line: string): boolean => {
    const t = line.trim();
    return (
      t.startsWith('# ') ||
      t.startsWith('## ') ||
      t.startsWith('### ') ||
      /^\d+[.、)）:：]/.test(t) ||
      /^[（(]\d+[)）]/.test(t) ||
      /^第\s*\d+\s*题/.test(t)
    );
  };

  for (const line of lines) {
    const candidate = current ? `${current}\n${line}` : line;
    if (candidate.length > maxChars && current.trim().length > 0) {
      if (isBoundaryLine(line) || current.length >= maxChars * 0.65) {
        chunks.push(current.trim());
        current = line;
        continue;
      }
    }
    if (line.length > maxChars) {
      if (current.trim()) {
        chunks.push(current.trim());
        current = '';
      }
      for (let i = 0; i < line.length; i += maxChars) {
        const slice = line.slice(i, i + maxChars).trim();
        if (slice) chunks.push(slice);
      }
    } else {
      current = candidate;
    }
  }

  if (current.trim()) {
    chunks.push(current.trim());
  }

  return chunks;
}

function extractLegacyChunks(
  rawChunks: unknown,
  questionCount: number,
): { total: number; success: number } {
  if (rawChunks && typeof rawChunks === 'object') {
    const record = rawChunks as { total?: unknown; success?: unknown };
    return {
      total: typeof record.total === 'number' ? record.total : 1,
      success: typeof record.success === 'number' ? record.success : questionCount > 0 ? 1 : 0,
    };
  }
  return { total: 1, success: questionCount > 0 ? 1 : 0 };
}

/**
 * 基于 Vercel AI SDK `streamText` + `Output.array` + `elementStream` 逐题流式解析文本题目。
 * 每完成一道合法题目即实时回调 `onQuestion`，并支持中途 `AbortSignal` 停止解析。
 */
export async function streamParseQuestions(options: {
  content: string;
  abortSignal?: AbortSignal;
  transport?: ProxyFetchTransport;
  onQuestion?: (question: CreateQuestionInput) => void;
  onProgress?: (progress: StreamParseProgress) => void;
}): Promise<StreamParseResult> {
  const { content, abortSignal, transport, onQuestion, onProgress } = options;

  const target = await api.ai.getRuntimeTarget();
  // 兼容未配置流式代理 mock 的轻量测试环境
  if (!target || !target.apiUrl) {
    const legacy = await api.ai.parseQuestions(content);
    if (abortSignal?.aborted) {
      return { questions: [], chunkErrors: [], chunks: { total: 0, success: 0 }, aborted: true };
    }
    const questions = legacy.questions ?? [];
    for (const q of questions) {
      onQuestion?.(q);
    }
    const chunkErrors = Array.isArray(legacy.chunkErrors)
      ? (legacy.chunkErrors as ParseChunkError[])
      : [];
    return {
      questions,
      chunkErrors,
      chunks: extractLegacyChunks(legacy.chunks, questions.length),
      aborted: false,
    };
  }

  const chunks = splitTextIntoParseChunks(content);
  const totalChunks = chunks.length;
  if (totalChunks === 0) {
    return { questions: [], chunkErrors: [], chunks: { total: 0, success: 0 }, aborted: false };
  }

  const [{ Output, streamText }, model] = await Promise.all([
    import('ai'),
    createProxyLanguageModel(target, { timeoutSecs: 180, transport }),
  ]);

  const allQuestions: CreateQuestionInput[] = [];
  const chunkErrors: ParseChunkError[] = [];
  let successCount = 0;
  let aborted = false;

  for (let idx = 0; idx < totalChunks; idx += 1) {
    if (abortSignal?.aborted) {
      aborted = true;
      break;
    }
    onProgress?.({
      currentChunk: idx + 1,
      totalChunks,
      parsedCount: allQuestions.length,
    });

    const chunkText = chunks[idx];
    const hint =
      totalChunks > 1
        ? `（当前第 ${idx + 1}/${totalChunks} 段，请仅解析本段中的题目，不要编造其他段落）\n\n`
        : '';

    let yieldedInChunk = 0;
    try {
      const result = streamText({
        model,
        system: TEXT_IMPORT_SYSTEM_PROMPT,
        prompt: `请解析以下题目内容：\n${hint}${chunkText}`,
        output: Output.array({ element: StreamedQuestionElementSchema }),
        temperature: 0.1,
        maxOutputTokens: 8192,
        abortSignal,
      });

      for await (const rawItem of result.elementStream) {
        if (abortSignal?.aborted) {
          aborted = true;
          break;
        }
        const normalized = normalizeStreamedQuestion(rawItem);
        if (normalized) {
          yieldedInChunk += 1;
          allQuestions.push(normalized);
          onQuestion?.(normalized);
          onProgress?.({
            currentChunk: idx + 1,
            totalChunks,
            parsedCount: allQuestions.length,
          });
        }
      }

      if (aborted) break;
      successCount += 1;
    } catch (err) {
      if (abortSignal?.aborted || isAbortError(err)) {
        aborted = true;
        break;
      }

      // 针对不支持严格结构化输出的兼容中转网关：该片段若尚未产出题目，自动回退 Rust JSON 容错解析
      if (yieldedInChunk === 0) {
        try {
          const fallback = await api.ai.parseQuestions(chunkText);
          if (abortSignal?.aborted) {
            aborted = true;
            break;
          }
          const fallbackQuestions = fallback.questions ?? [];
          if (fallbackQuestions.length > 0) {
            for (const q of fallbackQuestions) {
              allQuestions.push(q);
              onQuestion?.(q);
            }
            successCount += 1;
            onProgress?.({
              currentChunk: idx + 1,
              totalChunks,
              parsedCount: allQuestions.length,
            });
            continue;
          }
        } catch {
          if (abortSignal?.aborted) {
            aborted = true;
            break;
          }
          // 保留原始流式错误信息
        }
      }

      chunkErrors.push({
        chunkIndex: idx,
        message: err instanceof Error ? err.message : '该片段流式解析失败',
      });
    }
  }

  return {
    questions: allQuestions,
    chunkErrors,
    chunks: { total: totalChunks, success: successCount },
    aborted,
  };
}

/**
 * 基于 Vercel AI SDK `streamText` + `Output.array` + `elementStream` 逐题流式识别图片 OCR 题目。
 */
export async function streamParseQuestionsFromImages(options: {
  images: AiImageInput[];
  extraText?: string | null;
  abortSignal?: AbortSignal;
  transport?: ProxyFetchTransport;
  onQuestion?: (question: CreateQuestionInput) => void;
  onProgress?: (progress: StreamParseProgress) => void;
}): Promise<StreamParseResult> {
  const { images, extraText, abortSignal, transport, onQuestion, onProgress } = options;

  const target = await api.ai.getRuntimeTarget();
  if (!target || !target.apiUrl) {
    const legacy = await api.ai.parseQuestionsFromImages(images, extraText ?? null);
    if (abortSignal?.aborted) {
      return { questions: [], chunkErrors: [], chunks: { total: 0, success: 0 }, aborted: true };
    }
    const questions = legacy.questions ?? [];
    for (const q of questions) {
      onQuestion?.(q);
    }
    const chunkErrors = Array.isArray(legacy.chunkErrors)
      ? (legacy.chunkErrors as ParseChunkError[])
      : [];
    return {
      questions,
      chunkErrors,
      chunks: extractLegacyChunks(legacy.chunks, questions.length),
      aborted: false,
    };
  }

  const batches: AiImageInput[][] = [];
  for (let i = 0; i < images.length; i += MAX_IMAGES_PER_OCR_CHUNK) {
    batches.push(images.slice(i, i + MAX_IMAGES_PER_OCR_CHUNK));
  }
  const totalChunks = batches.length;
  if (totalChunks === 0) {
    return { questions: [], chunkErrors: [], chunks: { total: 0, success: 0 }, aborted: false };
  }

  const [{ Output, streamText }, model] = await Promise.all([
    import('ai'),
    createProxyLanguageModel(target, { timeoutSecs: 240, transport }),
  ]);

  const allQuestions: CreateQuestionInput[] = [];
  const chunkErrors: ParseChunkError[] = [];
  let successCount = 0;
  let aborted = false;

  for (let idx = 0; idx < totalChunks; idx += 1) {
    if (abortSignal?.aborted) {
      aborted = true;
      break;
    }
    onProgress?.({
      currentChunk: idx + 1,
      totalChunks,
      parsedCount: allQuestions.length,
    });

    const batch = batches[idx];
    const hint =
      totalChunks > 1 ? `（第 ${idx + 1}/${totalChunks} 批，共 ${batch.length} 张图）` : '';
    let instruction = `请对以下图片进行高精度 OCR 文字与公式识别${hint}，并逐题输出结构化题目数组。`;
    if (idx === 0 && extraText?.trim()) {
      instruction += `\n\n用户补充说明或附带文本：\n${extraText.trim()}`;
    }

    const userParts: Array<
      { type: 'text'; text: string } | { type: 'image'; image: string; mediaType?: string }
    > = [{ type: 'text', text: instruction }];
    for (const img of batch) {
      const dataUrl = img.data.startsWith('data:')
        ? img.data
        : `data:${img.mimeType || 'image/png'};base64,${img.data}`;
      userParts.push({
        type: 'image',
        image: dataUrl,
        mediaType: img.mimeType || 'image/png',
      });
    }

    let yieldedInBatch = 0;
    try {
      const result = streamText({
        model,
        system: OCR_IMPORT_SYSTEM_PROMPT,
        messages: [{ role: 'user', content: userParts }],
        output: Output.array({ element: StreamedQuestionElementSchema }),
        temperature: 0.1,
        maxOutputTokens: 8192,
        abortSignal,
      });

      for await (const rawItem of result.elementStream) {
        if (abortSignal?.aborted) {
          aborted = true;
          break;
        }
        const normalized = normalizeStreamedQuestion(rawItem);
        if (normalized) {
          yieldedInBatch += 1;
          allQuestions.push(normalized);
          onQuestion?.(normalized);
          onProgress?.({
            currentChunk: idx + 1,
            totalChunks,
            parsedCount: allQuestions.length,
          });
        }
      }

      if (aborted) break;
      successCount += 1;
    } catch (err) {
      if (abortSignal?.aborted || isAbortError(err)) {
        aborted = true;
        break;
      }

      if (yieldedInBatch === 0) {
        try {
          const fallback = await api.ai.parseQuestionsFromImages(
            batch,
            idx === 0 ? (extraText ?? null) : null,
          );
          if (abortSignal?.aborted) {
            aborted = true;
            break;
          }
          const fallbackQuestions = fallback.questions ?? [];
          if (fallbackQuestions.length > 0) {
            for (const q of fallbackQuestions) {
              allQuestions.push(q);
              onQuestion?.(q);
            }
            successCount += 1;
            onProgress?.({
              currentChunk: idx + 1,
              totalChunks,
              parsedCount: allQuestions.length,
            });
            continue;
          }
        } catch {
          if (abortSignal?.aborted) {
            aborted = true;
            break;
          }
          // 保留原始流式错误信息
        }
      }

      chunkErrors.push({
        chunkIndex: idx,
        message: err instanceof Error ? err.message : '该批图片 OCR 流式解析失败',
      });
    }
  }

  return {
    questions: allQuestions,
    chunkErrors,
    chunks: { total: totalChunks, success: successCount },
    aborted,
  };
}
