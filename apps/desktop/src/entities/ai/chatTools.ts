import { tool } from 'ai';
import { z } from 'zod';
import api from '../../api';
import { QuestionTypeSchema } from '../../api/schemas';

export interface AiChatToolTrace {
  toolCallId: string;
  toolName: string;
  label: string;
  status: 'running' | 'done' | 'error';
  resultSummary?: string;
}

const QUESTION_TYPE_ENUM = QuestionTypeSchema;

/**
 * 构建供 Vercel AI SDK `streamText` 使用的只读本地题库与学情查询工具集。
 * 模型按需调用工具并将结果以标准 tool 消息保留在对话上下文中，避免每轮覆盖式 RAG 导致的失忆与噪声。
 */
export function createAiStudyTools() {
  return {
    get_question_by_id: tool({
      description:
        '按题目编号（ID）列表精确读取本机题库中的原题、选项、答案与解析。当用户提及具体题号（如 #388、#325）或需要复核前轮引用过的题目时优先调用。',
      inputSchema: z.object({
        ids: z
          .array(z.number().int().positive())
          .min(1)
          .max(100)
          .describe('要查询的题目数字 ID 列表（最多 100 题），例如 [388, 325]'),
      }),
      execute: async ({ ids }) => {
        const items = await api.aiTools.getQuestionsByIds(ids);
        return {
          requestedIds: ids,
          foundCount: items.length,
          items,
        };
      },
    }),

    search_questions: tool({
      description:
        '对本地题库执行混合检索（显式题号直查 + 题干/选项/答案/解析精确关键词匹配 + 本地语义向量召回）。适合查找特定知识点、选项术语（如「双边滤波」）或变式原题。',
      inputSchema: z.object({
        query: z
          .string()
          .min(1)
          .describe(
            '核心检索词或问题，尽量提炼专业术语与关键概念（如「双边滤波 保边」「MyBatis 动态 SQL」）',
          ),
        bankId: z
          .number()
          .int()
          .positive()
          .nullable()
          .optional()
          .describe('可选：限定在某个题库 ID 内检索（参考系统概况中的 [题库#ID]）'),
        limit: z
          .number()
          .int()
          .min(1)
          .max(50)
          .optional()
          .describe('返回条数上限（默认 20，最大 50）'),
      }),
      execute: async ({ query, bankId, limit }) => {
        return await api.aiTools.searchQuestions(query, bankId ?? null, limit ?? 20);
      },
    }),

    get_bank_outline: tool({
      description:
        '按题库高密度分页获取精简题干大纲（每页最多 300 题，仅含 id、题型、精简题干、是否有解析）。对大题库进行知识点划分、章节归类、考点盘点或整体统计时优先调用此工具（300 题以内单次即可全量获取，更大题库可同一步并行拉取后续页）。',
      inputSchema: z.object({
        bankId: z
          .number()
          .int()
          .positive()
          .describe('要总览的题库数字 ID（参考系统概况中的 [题库#ID]）'),
        onlyWithoutAnalysis: z
          .boolean()
          .optional()
          .describe('是否仅返回暂无解析的题目大纲（默认 false）'),
        questionType: QUESTION_TYPE_ENUM.nullable()
          .optional()
          .describe('可选：按题型筛选（single/multiple/boolean/fill/short）'),
        page: z.number().int().min(1).optional().describe('页码，从 1 开始（默认 1）'),
        pageSize: z
          .number()
          .int()
          .min(1)
          .max(300)
          .optional()
          .describe('每页题数（默认 300，最大 300）'),
      }),
      execute: async ({ bankId, onlyWithoutAnalysis, questionType, page, pageSize }) => {
        return await api.aiTools.getBankOutline({
          bankId,
          onlyWithoutAnalysis: onlyWithoutAnalysis ?? false,
          questionType: questionType ?? null,
          page: page ?? 1,
          pageSize: pageSize ?? 300,
        });
      },
    }),

    list_bank_questions: tool({
      description:
        '按题库、解析缺失状态与题型分页浏览完整原题（含选项、答案与解析，每页最多 100 题）。适合完整审阅题库详情，或设 onlyWithoutAnalysis=true 批量补写解析；若仅需对大题库做知识点划分或考点统计，优先调用 get_bank_outline。',
      inputSchema: z.object({
        bankId: z
          .number()
          .int()
          .positive()
          .nullable()
          .optional()
          .describe('可选：指定题库 ID（不传则跨全部题库分页）'),
        onlyWithoutAnalysis: z
          .boolean()
          .optional()
          .describe('是否仅返回暂无解析的题目（默认 false）'),
        questionType: QUESTION_TYPE_ENUM.nullable()
          .optional()
          .describe('可选：按题型筛选（single/multiple/boolean/fill/short）'),
        page: z.number().int().min(1).optional().describe('页码，从 1 开始（默认 1）'),
        pageSize: z
          .number()
          .int()
          .min(1)
          .max(100)
          .optional()
          .describe('每页题数（默认 50，最大 100）'),
      }),
      execute: async ({ bankId, onlyWithoutAnalysis, questionType, page, pageSize }) => {
        return await api.aiTools.listBankQuestions({
          bankId: bankId ?? null,
          onlyWithoutAnalysis: onlyWithoutAnalysis ?? false,
          questionType: questionType ?? null,
          page: page ?? 1,
          pageSize: pageSize ?? 50,
        });
      },
    }),

    get_wrong_book_and_weakness: tool({
      description:
        '获取指定题库或全库的错题本高频错题原文、FSRS 当前到期复习题数以及 BKT 知识点薄弱排序，适合做复习规划与错因诊断。',
      inputSchema: z.object({
        bankId: z
          .number()
          .int()
          .positive()
          .nullable()
          .optional()
          .describe('可选：限定题库 ID，不传则查全部题库'),
        limit: z
          .number()
          .int()
          .min(1)
          .max(50)
          .optional()
          .describe('返回条数上限（默认 20，最大 50）'),
      }),
      execute: async ({ bankId, limit }) => {
        return await api.aiTools.getWrongBookAndWeakness(bankId ?? null, limit ?? 20);
      },
    }),
  };
}

export function describeToolCall(toolName: string, rawInput: unknown): string {
  const input =
    rawInput && typeof rawInput === 'object' ? (rawInput as Record<string, unknown>) : {};

  switch (toolName) {
    case 'get_question_by_id': {
      const ids = Array.isArray(input.ids)
        ? input.ids
            .filter((v): v is number => typeof v === 'number')
            .slice(0, 5)
            .map((id) => `#${id}`)
        : [];
      return ids.length > 0 ? `按题号查阅 ${ids.join('、')}` : '按题号查阅原题';
    }
    case 'search_questions': {
      const q = typeof input.query === 'string' ? input.query.trim() : '';
      const snippet = q.length > 18 ? `${q.slice(0, 18)}…` : q;
      const bankScope = typeof input.bankId === 'number' ? `（题库#${input.bankId}）` : '';
      return snippet ? `检索题库「${snippet}」${bankScope}` : `检索本地题库${bankScope}`;
    }
    case 'get_bank_outline': {
      const bankScope = typeof input.bankId === 'number' ? `题库#${input.bankId}` : '题库';
      const filterText = input.onlyWithoutAnalysis ? '无解析大纲' : '题目大纲';
      const page =
        typeof input.page === 'number' && input.page > 1 ? `（第 ${input.page} 页）` : '';
      return `总览${bankScope}${filterText}${page}`;
    }
    case 'list_bank_questions': {
      const bankScope = typeof input.bankId === 'number' ? `题库#${input.bankId}` : '全部题库';
      const filterText = input.onlyWithoutAnalysis ? '无解析题目' : '题目列表';
      const page =
        typeof input.page === 'number' && input.page > 1 ? `（第 ${input.page} 页）` : '';
      return `浏览${bankScope}${filterText}${page}`;
    }
    case 'get_wrong_book_and_weakness': {
      const bankScope = typeof input.bankId === 'number' ? `题库#${input.bankId}` : '全库';
      return `诊断${bankScope}错题与薄弱点`;
    }
    default:
      return `调用本地工具 ${toolName}`;
  }
}

export function summarizeToolResult(toolName: string, rawOutput: unknown): string {
  const output =
    rawOutput && typeof rawOutput === 'object' ? (rawOutput as Record<string, unknown>) : {};

  switch (toolName) {
    case 'get_question_by_id': {
      const count =
        typeof output.foundCount === 'number'
          ? output.foundCount
          : Array.isArray(output.items)
            ? output.items.length
            : 0;
      return count > 0 ? `已获取 ${count} 题` : '未找到对应题号';
    }
    case 'search_questions': {
      const count =
        typeof output.totalReturned === 'number'
          ? output.totalReturned
          : Array.isArray(output.items)
            ? output.items.length
            : 0;
      return count > 0 ? `命中 ${count} 题` : '无高相关命中';
    }
    case 'get_bank_outline': {
      const itemsLen = Array.isArray(output.items) ? output.items.length : 0;
      const total = typeof output.total === 'number' ? output.total : itemsLen;
      const page = typeof output.page === 'number' ? output.page : 1;
      const totalPages = typeof output.totalPages === 'number' ? output.totalPages : 0;
      const pagePart = totalPages > 1 ? `（第 ${page}/${totalPages} 页）` : '';
      return `获取 ${itemsLen} / 共 ${total} 题${pagePart}`;
    }
    case 'list_bank_questions': {
      const itemsLen = Array.isArray(output.items) ? output.items.length : 0;
      const total = typeof output.total === 'number' ? output.total : itemsLen;
      return `获取 ${itemsLen} / 共 ${total} 题`;
    }
    case 'get_wrong_book_and_weakness': {
      const wrongTotal = typeof output.totalWrongCount === 'number' ? output.totalWrongCount : 0;
      const weakLen = Array.isArray(output.weakKnowledgePoints)
        ? output.weakKnowledgePoints.length
        : 0;
      return `错题 ${wrongTotal} 道 · 薄弱点 ${weakLen} 项`;
    }
    default:
      return '已完成';
  }
}
