import { generateText, Output } from 'ai';
import { z } from 'zod';
import api, { type AutoKnowledgeAssignment, type AutoKnowledgeResult } from '../../api';
import { createProxyLanguageModel } from '../ai-sdk/providerFactory';

const MAX_QUESTIONS_PER_TAXONOMY_CALL = 120;
const MAX_STEM_SUMMARY_CHARS = 85;

const AiTaxonomyResponseSchema = z.object({
  groups: z
    .array(
      z.object({
        kpName: z.string().min(1).max(24).describe('简明规范的知识点名称（2~10字）'),
        questionIds: z.array(z.number().int().positive()).describe('归属该知识点的题目 ID 列表'),
      }),
    )
    .min(1)
    .max(12),
});

const TAXONOMY_SYSTEM_PROMPT = `你是 QuestPilot 的学科知识点体系专家。请把给定题库中的题目归纳为 4~8 个互斥、粒度一致、适合做掌握度（BKT）追踪的核心知识点，并将每道题准确分配到最匹配的知识点的 questionIds 中。

严格要求：
1. 知识点名称精炼清晰（通常 3~10 个汉字或中英短语，如「CNN 与感受野」「Diffusion 扩散模型」「PyTorch 训练机制」），不要出现题型词（如“单选题”“判断题”）或泛词（如“基础知识”“其他”）。
2. 如果用户已存在手动知识点，请优先沿用原有名称并把匹配题目归入其中，不要造同义重复标签。
3. 尽量覆盖全部输入题目 ID，且每个知识点尽量包含 2 道及以上题目（除非该专题确实只有 1 题）。
4. 仅返回严格符合 Schema 的 JSON 对象。`;

function summarizeStem(raw: string): string {
  return raw
    .replace(/!\[[^\]]*]\([^)]*\)/g, '[图]')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, MAX_STEM_SUMMARY_CHARS);
}

/**
 * 通过已配置的 AI 模型（经 Rust 安全密钥代理）对单个题库执行受控词表归纳与映射，
 * 随后原子写入 SQLite 并重放历史 BKT 掌握度。
 * 本模块仅由 `autoClassify.ts` 动态按需加载，不增加首屏包体积。
 */
export async function runAiBankTaxonomy(
  bankId: number,
  options: { replaceAuto?: boolean } = {},
): Promise<AutoKnowledgeResult> {
  const [page, existingKps, runtimeTarget] = await Promise.all([
    api.question.getByBankId(bankId, { page: 1, pageSize: MAX_QUESTIONS_PER_TAXONOMY_CALL }),
    api.knowledge.list(bankId),
    api.ai.getRuntimeTarget(),
  ]);

  const questions = page.data;
  if (questions.length === 0) {
    return {
      bankId,
      mode: 'auto_ai',
      createdPoints: 0,
      linkedQuestions: 0,
      skippedManualQuestions: 0,
      replayedPoints: 0,
    };
  }

  const manualNames = existingKps.filter((kp) => kp.source === 'manual').map((kp) => kp.name);
  const questionLines = questions.map((q) => `[${q.id}] ${summarizeStem(q.content)}`);

  const promptParts = [
    manualNames.length > 0
      ? `已有手动知识点（请优先沿用，勿重复建同义词）：${manualNames.join('、')}`
      : '当前题库尚无手动知识点，请按学科体系归纳 4~8 个核心知识点。',
    '',
    `共 ${questions.length} 道题目摘要（格式：[题目ID] 题干摘要）：`,
    ...questionLines,
  ];

  if (!runtimeTarget) {
    throw new Error('未配置可用的 AI 运行时目标');
  }

  const model = await createProxyLanguageModel(runtimeTarget, { timeoutSecs: 45 });
  const { output } = await generateText({
    model,
    system: TAXONOMY_SYSTEM_PROMPT,
    prompt: promptParts.join('\n'),
    output: Output.object({ schema: AiTaxonomyResponseSchema }),
    temperature: 0.2,
  });

  const assignments: AutoKnowledgeAssignment[] = (output?.groups ?? [])
    .map((g) => ({
      kpName: g.kpName.trim(),
      questionIds: Array.from(new Set(g.questionIds)),
    }))
    .filter((g) => g.kpName.length > 0 && g.questionIds.length > 0);

  if (assignments.length === 0) {
    throw new Error('AI 未返回有效的知识点归类结果');
  }

  return api.knowledge.applyAiTaxonomy(bankId, assignments, options.replaceAuto ?? true);
}
