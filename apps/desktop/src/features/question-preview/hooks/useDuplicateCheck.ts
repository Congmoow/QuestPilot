import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  chatWithAI,
  findDuplicates,
  findSemanticDuplicates,
  getQuestionsByBankId,
  getSemanticModelStatus,
} from '../../../api';
import type {
  DuplicateGroup,
  Question,
  SemanticDuplicateGroup,
  SemanticModelStatus,
} from '../../../api';
import { translateAppError } from '../../../shared/i18n/locale';

export type DialogMode =
  | 'idle'
  | 'exact-checking'
  | 'semantic-checking'
  | 'ai-checking'
  | 'results'
  | 'no-duplicates'
  | 'error';

export type EnrichedDuplicateGroup = DuplicateGroup & {
  reason?: string;
  items?: Array<{ id: number; content: string; answer: string; isKeep: boolean }>;
};

export type ParsedAiDuplicateGroups = {
  groups?: Array<{ ids?: unknown; reason?: string }>;
};

function parseAiQuestionId(raw: unknown): number | null {
  if (typeof raw === 'number') {
    return Number.isSafeInteger(raw) && raw > 0 ? raw : null;
  }
  if (typeof raw !== 'string' || !/^\d+$/.test(raw)) return null;
  const id = Number(raw);
  return Number.isSafeInteger(id) && id > 0 ? id : null;
}

export function enrichSemanticDuplicateGroups(
  groups: SemanticDuplicateGroup[],
  questions: Question[],
  isBgeActive: boolean,
): EnrichedDuplicateGroup[] {
  const qMap = new Map<number, Question>(questions.map((q) => [q.id, q]));
  const engineLabel = isBgeActive ? 'BGE-Small-ZH 语义相似度' : '本地 n-gram 相似度';
  return groups.map((group) => {
    const allIds = [group.keepId, ...group.duplicateIds];
    const items = allIds
      .map((id, index) => {
        const question = qMap.get(id);
        return question
          ? {
              id: question.id,
              content: question.content,
              answer: question.answer,
              isKeep: index === 0,
            }
          : null;
      })
      .filter((item): item is NonNullable<typeof item> => item !== null);
    return {
      ...group,
      reason: `${engineLabel} ${Math.round((group.avgSimilarity ?? 0) * 100)}%`,
      items: items.length >= 2 ? items : undefined,
    };
  });
}

export function normalizeAiDuplicateGroups(
  parsed: ParsedAiDuplicateGroups,
  questions: Question[],
  allowedGroups?: readonly (readonly number[])[],
): EnrichedDuplicateGroup[] {
  if (!Array.isArray(parsed.groups)) throw new Error('AI 返回结果缺少 groups 字段，请稍后重试');
  const questionMap = new Map<number, Question>(questions.map((q) => [q.id, q]));
  const seenIds = new Set<number>();
  const groups: EnrichedDuplicateGroup[] = [];

  for (const group of parsed.groups) {
    if (!Array.isArray(group.ids)) continue;
    const parsedIds = group.ids.map(parseAiQuestionId);
    if (parsedIds.some((id): id is null => id === null)) continue;
    const rawIds = parsedIds as number[];
    if (
      allowedGroups &&
      !allowedGroups.some((allowed) => rawIds.every((id) => allowed.includes(id)))
    ) {
      continue;
    }
    const validItems = Array.from(
      new Set(rawIds.filter((id) => questionMap.has(id) && !seenIds.has(id))),
    )
      .map((id) => questionMap.get(id)!)
      .sort((a, b) => a.id - b.id);
    if (validItems.length < 2) continue;

    validItems.forEach((item) => seenIds.add(item.id));
    const [keepItem, ...duplicateItems] = validItems;
    groups.push({
      keepId: keepItem.id,
      duplicateIds: duplicateItems.map((item) => item.id),
      sampleContent: keepItem.content,
      count: validItems.length,
      reason: typeof group.reason === 'string' ? group.reason : undefined,
      items: validItems.map((item, index) => ({
        id: item.id,
        content: item.content,
        answer: item.answer,
        isKeep: index === 0,
      })),
    });
  }
  return groups;
}

type UseDuplicateCheckOptions = {
  open: boolean;
  bankId: number;
  submitting: boolean;
  onConfirmDedup: (idsToDelete: number[]) => Promise<void>;
  onClose: () => void;
};

export function useDuplicateCheck({
  open,
  bankId,
  submitting,
  onConfirmDedup,
  onClose,
}: UseDuplicateCheckOptions) {
  const [mode, setMode] = useState<DialogMode>('idle');
  const [groups, setGroups] = useState<EnrichedDuplicateGroup[]>([]);
  const [selectedKeepIds, setSelectedKeepIds] = useState<Set<number>>(new Set());
  const [expandedKeepIds, setExpandedKeepIds] = useState<Set<number>>(new Set());
  const [truncatedNotice, setTruncatedNotice] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState('');
  const [checkType, setCheckType] = useState<'exact' | 'semantic' | 'ai'>('exact');
  const [semanticStatus, setSemanticStatus] = useState<SemanticModelStatus | null>(null);
  const [deduping, setDeduping] = useState(false);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    void getSemanticModelStatus()
      .then((status) => {
        if (!cancelled) setSemanticStatus(status);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [open]);

  const isBgeActive = semanticStatus?.activeBackend === 'bge-small-zh-v1.5';
  const selectedGroups = useMemo(
    () => groups.filter((group) => selectedKeepIds.has(group.keepId)),
    [groups, selectedKeepIds],
  );
  const selectedDeleteCount = selectedGroups.reduce(
    (sum, group) => sum + group.duplicateIds.length,
    0,
  );
  const busy = submitting || deduping || mode.endsWith('checking');

  const reset = useCallback(() => {
    setMode('idle');
    setGroups([]);
    setSelectedKeepIds(new Set());
    setExpandedKeepIds(new Set());
    setTruncatedNotice(null);
    setErrorMsg('');
  }, []);

  const handleClose = useCallback(() => {
    if (busy) return;
    reset();
    onClose();
  }, [busy, onClose, reset]);

  const applyGroups = useCallback((nextGroups: EnrichedDuplicateGroup[]) => {
    setGroups(nextGroups);
    setSelectedKeepIds(new Set(nextGroups.map((group) => group.keepId)));
    setExpandedKeepIds(new Set());
    setMode(nextGroups.length > 0 ? 'results' : 'no-duplicates');
  }, []);

  const handleExactCheck = useCallback(async () => {
    setCheckType('exact');
    setMode('exact-checking');
    setTruncatedNotice(null);
    setErrorMsg('');
    try {
      const result = await findDuplicates(bankId);
      applyGroups(result.groups);
    } catch (cause) {
      setErrorMsg(translateAppError(cause, '查重失败，请重试'));
      setMode('error');
    }
  }, [applyGroups, bankId]);

  const handleSemanticCheck = useCallback(async () => {
    setCheckType('semantic');
    setMode('semantic-checking');
    setTruncatedNotice(null);
    setErrorMsg('');
    try {
      const threshold = isBgeActive ? 0.62 : 0.72;
      const [result, page] = await Promise.all([
        findSemanticDuplicates(bankId, threshold),
        getQuestionsByBankId(bankId, { page: 1, pageSize: 1000 }),
      ]);
      if (isBgeActive) {
        setTruncatedNotice(
          '提示：本地向量召回可能会把同主题对照题（如“三次握手 vs 四次挥手”）归为高相似，建议展开对比或改用「两阶段 AI 查重」精准复判。',
        );
      }
      applyGroups(enrichSemanticDuplicateGroups(result.groups, page.data, isBgeActive));
    } catch (cause) {
      setErrorMsg(translateAppError(cause, '本地语义查重失败，请重试'));
      setMode('error');
    }
  }, [applyGroups, bankId, isBgeActive]);

  const handleAiCheck = useCallback(async () => {
    setCheckType('ai');
    setMode('ai-checking');
    setTruncatedNotice(null);
    setErrorMsg('');
    try {
      const page = await getQuestionsByBankId(bankId, { page: 1, pageSize: 1000 });
      const questions = page.data;
      if (questions.length === 0) {
        applyGroups([]);
        return;
      }

      const questionMap = new Map<number, Question>(
        questions.map((question) => [question.id, question]),
      );
      let prompt = '';
      let aiValidationQuestions = questions;
      let aiAllowedGroups: readonly (readonly number[])[] | undefined;
      const shouldUseTwoStage = isBgeActive || questions.length > 60;
      let usedTwoStage = false;

      if (shouldUseTwoStage) {
        const recallThreshold = isBgeActive ? 0.52 : 0.55;
        const recalled = await findSemanticDuplicates(bankId, recallThreshold);
        if (recalled.groups.length > 0) {
          usedTwoStage = true;
          const candidateGroups = recalled.groups.slice(0, 60);
          aiAllowedGroups = candidateGroups.map((group) => [group.keepId, ...group.duplicateIds]);
          aiValidationQuestions = Array.from(
            new Map(
              aiAllowedGroups
                .flat()
                .map((id) => [id, questionMap.get(id)] as const)
                .filter((entry): entry is readonly [number, Question] => entry[1] !== undefined),
            ).values(),
          );
          const candidateText = candidateGroups
            .map((group, index) => {
              const ids = [group.keepId, ...group.duplicateIds];
              const rows = ids
                .map((id) => {
                  const question = questionMap.get(id);
                  return question
                    ? `  ${question.id}|${question.content.slice(0, 140)}|${question.answer.slice(0, 80)}`
                    : null;
                })
                .filter(Boolean)
                .join('\n');
              return `候选组 ${index + 1}（向量相似度 ${Math.round((group.avgSimilarity ?? 0) * 100)}%）：\n${rows}`;
            })
            .join('\n\n');
          setTruncatedNotice(
            `两阶段混合查重：${isBgeActive ? 'BGE-Small-ZH' : '本地向量'} 从 ${questions.length} 题中召回 ${recalled.groups.length} 组候选，已由 AI 复判过滤易混淆对照题。`,
          );
          prompt = `你是一个严谨的题目查重复判专家。以下是本地语义向量初筛召回的候选重复组（格式：ID|题干|答案）。
请逐组仔细核对，**仅保留真正考查同一知识点且等价重复的题目**；务必剔除同主题但考点/答案相反或不同的易混淆对照题（例如：三次握手 vs 四次挥手、过拟合 vs 欠拟合、定积分 vs 不定积分、L1 vs L2 正则化、快排 vs 归并）。

${candidateText}

请以JSON格式返回确认重复的组，只返回JSON，不要有任何其他内容：
{"groups":[{"ids":[1,2],"reason":"题干语义等价且答案一致"}]}

若全部候选均非真正重复，返回：{"groups":[]}`;
        } else if (isBgeActive) {
          setTruncatedNotice(
            `两阶段混合查重：BGE-Small-ZH 扫描全部 ${questions.length} 题未召回疑似重复候选，无需额外消耗 AI Token。`,
          );
          applyGroups([]);
          return;
        }
      }

      if (!usedTwoStage) {
        const capped = questions.slice(0, 500);
        aiValidationQuestions = capped;
        aiAllowedGroups = undefined;
        if (page.total > capped.length) {
          setTruncatedNotice(
            `当前题库共 ${page.total} 题，AI 模糊查重已扫描前 ${capped.length} 题。`,
          );
        }
        const listText = capped
          .map((question) => `${question.id}|${question.content.slice(0, 100)}|${question.answer}`)
          .join('\n');
        prompt = `你是一个题目查重助手。以下是题库中的题目列表（格式：ID|题干|答案），请找出其中语义相同或高度相似的题目（注意区分同主题反义对照题）。

${listText}

请以JSON格式返回重复组，只返回JSON，不要有任何其他内容：
{"groups":[{"ids":[1,2],"reason":"题干语义相同"}]}

如果没有发现重复，返回：{"groups":[]}`;
      }

      const aiResult = await chatWithAI([{ role: 'user', content: prompt }]);
      const match = (aiResult.content ?? '').match(/\{[\s\S]*\}/);
      if (!match) throw new Error('AI 未返回有效的 JSON 查重结果，请稍后重试或改用精确查重');
      let parsed: ParsedAiDuplicateGroups;
      try {
        parsed = JSON.parse(match[0]) as ParsedAiDuplicateGroups;
      } catch {
        throw new Error('AI 返回的查重结果 JSON 格式损坏，无法可靠判断重复题目');
      }
      applyGroups(normalizeAiDuplicateGroups(parsed, aiValidationQuestions, aiAllowedGroups));
    } catch (cause) {
      setErrorMsg(translateAppError(cause, 'AI 查重失败，请确认已配置 API Key'));
      setMode('error');
    }
  }, [applyGroups, bankId, isBgeActive]);

  const toggleGroupSelect = useCallback((keepId: number) => {
    setSelectedKeepIds((previous) => {
      const next = new Set(previous);
      if (next.has(keepId)) next.delete(keepId);
      else next.add(keepId);
      return next;
    });
  }, []);

  const toggleGroupExpand = useCallback((keepId: number) => {
    setExpandedKeepIds((previous) => {
      const next = new Set(previous);
      if (next.has(keepId)) next.delete(keepId);
      else next.add(keepId);
      return next;
    });
  }, []);

  const handleConfirm = useCallback(async () => {
    if (selectedDeleteCount === 0 || deduping || submitting) return;
    const idsToDelete = selectedGroups.flatMap((group) => group.duplicateIds);
    setDeduping(true);
    setErrorMsg('');
    try {
      await onConfirmDedup(idsToDelete);
      reset();
      onClose();
    } catch (cause) {
      setErrorMsg(translateAppError(cause, '执行去重失败'));
      setMode('error');
    } finally {
      setDeduping(false);
    }
  }, [deduping, onClose, onConfirmDedup, reset, selectedDeleteCount, selectedGroups, submitting]);

  return {
    mode,
    groups,
    selectedKeepIds,
    expandedKeepIds,
    truncatedNotice,
    errorMsg,
    checkType,
    isBgeActive,
    selectedDeleteCount,
    busy,
    reset,
    handleClose,
    handleExactCheck,
    handleSemanticCheck,
    handleAiCheck,
    toggleGroupSelect,
    toggleGroupExpand,
    handleConfirm,
  };
}
