import api, { type AutoKnowledgeResult } from '../../api';

const AI_FAILURE_COOLDOWN_MS = 10 * 60 * 1000;

const inFlightBanks = new Set<number>();
const aiFailureUntil = new Map<number, number>();
const lastSyncedSignature = new Map<number, string>();

export interface SyncBankKnowledgeOptions {
  /** 强制重新自动归纳（清理非手动知识点并重建；人工编辑的知识点与归属始终受保护） */
  forceRebuild?: boolean;
  /** 优先使用本地零额度聚类而非调用 AI */
  localOnly?: boolean;
}

/**
 * 后台静默知识点自动归纳协调器：
 * - 无 API Key 或关闭 AI 自动归纳时：走本地 `qp-embed` 聚类 + TF-IDF 命名（0 token、毫秒级）；
 * - 有 API Key 且开启自动归纳时：首次或大批量新题走受控 1 次 AI 归纳，少量新题走本地向量质心增量归类；
 * - 具备并发去重、签名幂等与 10 分钟失败冷却，防止反复刷接口；失败时静默降级为本地聚类保证开箱有图。
 */
export async function syncBankKnowledgeInBackground(
  bankId: number,
  options: SyncBankKnowledgeOptions = {},
): Promise<AutoKnowledgeResult | null> {
  if (!Number.isFinite(bankId) || bankId <= 0) return null;
  if (inFlightBanks.has(bankId)) return null;

  inFlightBanks.add(bankId);
  try {
    const overview = await api.knowledge.getBankOverview(bankId);
    if (overview.totalQuestions <= 0) {
      return null;
    }

    const [apiCfg, aiEnabled] = await Promise.all([
      api.settings.getApiConfig().catch(() => ({ hasApiKey: false, apiKey: '' })),
      api.settings.getAutoKnowledgeAiEnabled().catch(() => true),
    ]);

    const hasApiKey = Boolean(apiCfg.hasApiKey || apiCfg.apiKey);
    const now = Date.now();
    const inAiCooldown = (aiFailureUntil.get(bankId) ?? 0) > now;
    const canUseAi = !options.localOnly && hasApiKey && aiEnabled && !inAiCooldown;

    const sig = `${overview.totalQuestions}:${overview.linkedQuestions}:${overview.manualPointCount}:${overview.autoAiPointCount}:${overview.autoLocalPointCount}:${canUseAi ? 1 : 0}`;
    if (!options.forceRebuild && lastSyncedSignature.get(bankId) === sig) {
      return null;
    }

    const hasOnlyLocalAuto =
      overview.autoLocalPointCount > 0 &&
      overview.autoAiPointCount === 0 &&
      overview.manualPointCount === 0;

    // 已经全部归类且无需升级为 AI 归纳时直接记录签名并跳过
    if (
      !options.forceRebuild &&
      overview.unlinkedQuestions === 0 &&
      !(canUseAi && hasOnlyLocalAuto)
    ) {
      lastSyncedSignature.set(bankId, sig);
      return null;
    }

    const shouldRunAi =
      canUseAi &&
      (Boolean(options.forceRebuild) ||
        overview.linkedQuestions === 0 ||
        hasOnlyLocalAuto ||
        overview.unlinkedQuestions >= 5);

    if (shouldRunAi) {
      try {
        const { runAiBankTaxonomy } = await import('./aiTaxonomyRunner');
        const res = await runAiBankTaxonomy(bankId, { replaceAuto: true });
        aiFailureUntil.delete(bankId);
        // 若仍有少量未覆盖题目，用本地向量质心补全挂靠
        const after = await api.knowledge.getBankOverview(bankId).catch(() => null);
        if (after && after.unlinkedQuestions > 0) {
          await api.knowledge.autoClassifyLocal(bankId, false).catch(() => null);
        }
        lastSyncedSignature.delete(bankId);
        return res;
      } catch (err) {
        console.warn(`[QuestPilot] 题库 ${bankId} AI 自动知识点归纳失败，已降级本地聚类:`, err);
        aiFailureUntil.set(bankId, Date.now() + AI_FAILURE_COOLDOWN_MS);
        // 若是用户主动触发强制重建且希望用 AI，回退本地并保证图表可用
        const fallback = await api.knowledge.autoClassifyLocal(
          bankId,
          Boolean(options.forceRebuild),
        );
        lastSyncedSignature.delete(bankId);
        return fallback;
      }
    }

    // 离线零额度聚类 / 少量新题本地质心增量挂靠
    const localRes = await api.knowledge.autoClassifyLocal(bankId, Boolean(options.forceRebuild));
    lastSyncedSignature.delete(bankId);
    return localRes;
  } catch (err) {
    console.warn(`[QuestPilot] 题库 ${bankId} 后台知识点同步跳过:`, err);
    return null;
  } finally {
    inFlightBanks.delete(bankId);
  }
}

/**
 * 顺序检查并补齐多个题库的后台自动知识点归类（避免启动时并发突发请求）。
 */
export async function syncAllBanksKnowledgeInBackground(
  banks: ReadonlyArray<{ id: number; questionCount?: number | null }>,
): Promise<boolean> {
  let changed = false;
  for (const bank of banks) {
    if (Number(bank.questionCount ?? 0) <= 0) continue;
    const res = await syncBankKnowledgeInBackground(bank.id);
    if (res && (res.createdPoints > 0 || res.linkedQuestions > 0)) {
      changed = true;
    }
  }
  return changed;
}

/** 仅用于单测重置内存去重与冷却状态 */
export function __resetAutoClassifyStateForTests(): void {
  inFlightBanks.clear();
  aiFailureUntil.clear();
  lastSyncedSignature.clear();
}
