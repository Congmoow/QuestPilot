import { z } from 'zod';
import type {
  AiChatResult,
  AiParseChunkError,
  AiParseChunkStats,
  AiStudyContextSummary,
  ApiConnectionResult,
  PublicApiConfig,
  ReviewState,
} from '@questpilot/bindings';

// ==================== 基础枚举 ====================

export const QuestionTypeSchema = z.enum(['single', 'multiple', 'boolean', 'fill', 'short']);

export const ThemeTypeSchema = z.enum(['light', 'dark', 'system']);

// ==================== 题目相关 ====================

export const QuestionOptionSchema = z.object({
  id: z.string(),
  text: z.string(),
});

export const QuestionSchema = z.object({
  id: z.number(),
  bankId: z.number(),
  type: QuestionTypeSchema,
  content: z.string(),
  options: z.array(QuestionOptionSchema).nullable(),
  answer: z.string(),
  analysis: z.string().nullable(),
  createdAt: z.string(),
  updatedAt: z.string(),
});

export const CreateQuestionInputSchema = z.object({
  bankId: z.number().optional(),
  type: QuestionTypeSchema,
  content: z.string(),
  options: z.array(QuestionOptionSchema).nullable().optional(),
  answer: z.string(),
  analysis: z.string().nullable().optional(),
});

// ==================== 题库 ====================

export const QuestionBankSchema = z.object({
  id: z.number(),
  name: z.string(),
  description: z.string().nullable(),
  createdAt: z.string(),
  updatedAt: z.string(),
  questionCount: z.number().optional(),
  question_count: z.number().optional(),
});

// ==================== API 配置 ====================

export const PublicApiConfigSchema = z.object({
  apiKey: z.string(),
  apiKeyPreview: z.string(),
  hasApiKey: z.boolean(),
  apiUrl: z.string(),
  modelId: z.string(),
  provider: z.string(),
}) satisfies z.ZodType<PublicApiConfig>;

export const ApiConfigSchema = PublicApiConfigSchema;

// ==================== AI 解析结果 ====================

export const AiParseChunkErrorSchema = z.object({
  chunkIndex: z.number(),
  message: z.string(),
}) satisfies z.ZodType<AiParseChunkError>;

export const AiParseChunkStatsSchema = z.object({
  total: z.number(),
  success: z.number(),
}) satisfies z.ZodType<AiParseChunkStats>;

export const AiParseResultSchema = z.object({
  questions: z.array(CreateQuestionInputSchema),
  chunkErrors: z.array(AiParseChunkErrorSchema),
  chunks: AiParseChunkStatsSchema.nullable().optional(),
});

// ==================== 分页结果 ====================

export const PaginatedResultSchema = <T extends z.ZodTypeAny>(itemSchema: T) =>
  z.object({
    data: z.array(itemSchema),
    total: z.number(),
    page: z.number(),
    pageSize: z.number(),
    totalPages: z.number(),
  });

export const ParseErrorSchema = z.object({
  row: z.number().optional(),
  index: z.number().optional(),
  field: z.string().optional(),
  message: z.string(),
});

export const ParseResultSchema = z.object({
  valid: z.array(CreateQuestionInputSchema),
  errors: z.array(ParseErrorSchema),
  totalRows: z.number(),
});

export const DashboardStatsSchema = z.object({
  totalQuestions: z.number(),
  todayQuestions: z.number(),
  weekQuestions: z.number(),
  typeDistribution: z.array(
    z.object({
      type: QuestionTypeSchema,
      count: z.number(),
    }),
  ),
});

export const DraftDataSchema = z.object({
  type: QuestionTypeSchema,
  content: z.string(),
  options: z.array(QuestionOptionSchema).optional(),
  answer: z.string().optional(),
  answers: z.array(z.string()).optional(),
  fillAnswers: z.array(z.string()).optional(),
  analysis: z.string().optional(),
  savedAt: z.string(),
});

export const ApiConnectionResultSchema = z.object({
  success: z.boolean(),
  message: z.string().nullable().optional(),
}) satisfies z.ZodType<ApiConnectionResult>;

export const AiStudyContextSummarySchema = z.object({
  enabled: z.boolean(),
  bankCount: z.number(),
  totalQuestions: z.number(),
  wrongCount: z.number(),
  dueReviewCount: z.number(),
  matchedQuestionCount: z.number(),
  focusedBankName: z.string().nullable(),
}) satisfies z.ZodType<AiStudyContextSummary>;

export const AiChatResultSchema = z.object({
  success: z.boolean(),
  message: z.string().nullable().optional(),
  content: z.string(),
  contextSummary: AiStudyContextSummarySchema.nullable().optional(),
}) satisfies z.ZodType<AiChatResult>;

export const WrongBookItemSchema = z.object({
  questionId: z.number(),
  bankId: z.number(),
  wrongCount: z.number(),
  correctCount: z.number(),
  addedAt: z.string(),
  lastWrongAt: z.string(),
  question: QuestionSchema,
});

export const ReviewStateSchema = z.object({
  questionId: z.number(),
  stability: z.number().nullable(),
  difficulty: z.number().nullable(),
  lapses: z.number(),
  reps: z.number(),
  consecutiveCorrect: z.number(),
  state: z.enum(['new', 'learning', 'review', 'relearning']),
  dueAt: z.string(),
  lastReviewAt: z.string().nullable(),
}) satisfies z.ZodType<ReviewState>;

export const DueReviewItemSchema = z.object({
  question: QuestionSchema,
  reviewState: ReviewStateSchema,
  retrievability: z.number().nullable(),
});

export const SimilarQuestionSchema = z.object({
  question: QuestionSchema,
  similarity: z.number().nullable(),
});

// ==================== 辅助函数 ====================

/**
 * 安全校验：解析失败时记录警告并直接返回原始数据（不抛出），保证已有功能不中断。
 */
export function safeValidate<T>(schema: z.ZodSchema<T>, data: unknown, context: string): T {
  const result = schema.safeParse(data);
  if (!result.success) {
    console.warn(`[schema] ${context} 数据校验失败:`, result.error.flatten());
    return data as T;
  }
  return result.data;
}

/**
 * 严格校验：解析失败时抛出中文错误提示。用于不可信外部输入（AI 响应、JSON 导入等）。
 */
export function strictValidate<T>(schema: z.ZodSchema<T>, data: unknown, context: string): T {
  const result = schema.safeParse(data);
  if (!result.success) {
    const fields = result.error.issues.map((i) => i.path.join('.') || 'root').join(', ');
    throw new Error(
      `${context}：数据格式不符合预期（字段：${fields}），请检查 AI 返回或导入文件。`,
    );
  }
  return result.data;
}
