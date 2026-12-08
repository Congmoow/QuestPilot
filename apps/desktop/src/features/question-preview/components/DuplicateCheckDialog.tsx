import { useState } from 'react';
import {
  AlertTriangle,
  Bot,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Loader2,
  ScanSearch,
  Sparkles,
  Trash2,
} from 'lucide-react';
import {
  chatWithAI,
  findDuplicates,
  findSemanticDuplicates,
  getQuestionsByBankId,
} from '../../../api';
import type { DuplicateGroup, Question } from '../../../api';
import Dialog from '../../../components/Dialog';
import { ActionButton } from '../../../components/ui';

type DialogMode =
  | 'idle'
  | 'exact-checking'
  | 'semantic-checking'
  | 'ai-checking'
  | 'results'
  | 'no-duplicates'
  | 'error';

type EnrichedDuplicateGroup = DuplicateGroup & {
  reason?: string;
  items?: Array<{ id: number; content: string; answer: string; isKeep: boolean }>;
};

type DuplicateCheckDialogProps = {
  open: boolean;
  onClose: () => void;
  onConfirmDedup: (idsToDelete: number[]) => Promise<void>;
  bankId: number;
  submitting: boolean;
};

const MAX_CONTENT_PREVIEW = 72;

function truncate(text: string, max: number) {
  return text.length <= max ? text : text.slice(0, max) + '…';
}

export function DuplicateCheckDialog({
  open,
  onClose,
  onConfirmDedup,
  bankId,
  submitting,
}: DuplicateCheckDialogProps) {
  const [mode, setMode] = useState<DialogMode>('idle');
  const [groups, setGroups] = useState<EnrichedDuplicateGroup[]>([]);
  const [selectedKeepIds, setSelectedKeepIds] = useState<Set<number>>(new Set());
  const [expandedKeepIds, setExpandedKeepIds] = useState<Set<number>>(new Set());
  const [truncatedNotice, setTruncatedNotice] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState('');
  const [checkType, setCheckType] = useState<'exact' | 'semantic' | 'ai'>('exact');

  const reset = () => {
    setMode('idle');
    setGroups([]);
    setSelectedKeepIds(new Set());
    setExpandedKeepIds(new Set());
    setTruncatedNotice(null);
    setErrorMsg('');
  };

  const handleClose = () => {
    if (submitting) return;
    reset();
    onClose();
  };

  const applyGroups = (nextGroups: EnrichedDuplicateGroup[]) => {
    setGroups(nextGroups);
    setSelectedKeepIds(new Set(nextGroups.map((g) => g.keepId)));
    setExpandedKeepIds(new Set());
    setMode(nextGroups.length > 0 ? 'results' : 'no-duplicates');
  };

  const handleExactCheck = async () => {
    setCheckType('exact');
    setMode('exact-checking');
    setTruncatedNotice(null);
    try {
      const res = await findDuplicates(bankId);
      applyGroups(res.groups);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : '查重失败，请重试');
      setMode('error');
    }
  };

  const handleSemanticCheck = async () => {
    setCheckType('semantic');
    setMode('semantic-checking');
    setTruncatedNotice(null);
    try {
      const res = await findSemanticDuplicates(bankId, 0.72);
      const enriched: EnrichedDuplicateGroup[] = res.groups.map((g) => ({
        keepId: g.keepId,
        duplicateIds: g.duplicateIds,
        sampleContent: g.sampleContent,
        count: g.count,
        reason: `本地语义相似度 ${Math.round((g.avgSimilarity ?? 0) * 100)}%`,
      }));
      applyGroups(enriched);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : '本地语义查重失败，请重试');
      setMode('error');
    }
  };

  const handleAiCheck = async () => {
    setCheckType('ai');
    setMode('ai-checking');
    setTruncatedNotice(null);
    try {
      const page = await getQuestionsByBankId(bankId, { page: 1, pageSize: 500 });
      const questions = page.data;
      if (page.total > questions.length) {
        setTruncatedNotice(
          `当前题库共 ${page.total} 题，AI 模糊查重已扫描前 ${questions.length} 题。`,
        );
      }
      if (questions.length === 0) {
        applyGroups([]);
        return;
      }

      const listText = questions
        .map((q) => `${q.id}|${q.content.slice(0, 100)}|${q.answer}`)
        .join('\n');

      const prompt = `你是一个题目查重助手。以下是题库中的题目列表（格式：ID|题干|答案），请找出其中语义相同或高度相似的题目。

${listText}

请以JSON格式返回重复组，只返回JSON，不要有任何其他内容：
{"groups":[{"ids":[1,2],"reason":"题干语义相同"}]}

如果没有发现重复，返回：{"groups":[]}`;

      const aiRes = await chatWithAI([{ role: 'user', content: prompt }]);
      const content = aiRes.content ?? '';

      const match = content.match(/\{[\s\S]*\}/);
      if (!match) {
        throw new Error('AI 未返回有效的 JSON 查重结果，请稍后重试或改用精确查重');
      }

      let parsed: { groups?: Array<{ ids?: unknown; reason?: string }> };
      try {
        parsed = JSON.parse(match[0]) as { groups?: Array<{ ids?: unknown; reason?: string }> };
      } catch {
        throw new Error('AI 返回的查重结果 JSON 格式损坏，无法可靠判断重复题目');
      }

      if (!Array.isArray(parsed.groups)) {
        throw new Error('AI 返回结果缺少 groups 字段，请稍后重试');
      }

      const questionMap = new Map<number, Question>(questions.map((q) => [q.id, q]));
      const seenIds = new Set<number>();
      const dupGroups: EnrichedDuplicateGroup[] = [];

      for (const g of parsed.groups) {
        if (!Array.isArray(g.ids)) continue;
        // 仅保留真实存在的 ID、去重，并按 ID / 创建时间升序确保保留最早创建的条目
        const validItems = Array.from(
          new Set(
            g.ids
              .map((raw) => Number(raw))
              .filter((id) => Number.isFinite(id) && questionMap.has(id) && !seenIds.has(id)),
          ),
        )
          .map((id) => questionMap.get(id)!)
          .sort((a, b) => a.id - b.id);

        if (validItems.length < 2) continue;

        validItems.forEach((item) => seenIds.add(item.id));
        const [keepItem, ...dupItems] = validItems;
        dupGroups.push({
          keepId: keepItem.id,
          duplicateIds: dupItems.map((d) => d.id),
          sampleContent: keepItem.content,
          count: validItems.length,
          reason: typeof g.reason === 'string' ? g.reason : undefined,
          items: validItems.map((item, idx) => ({
            id: item.id,
            content: item.content,
            answer: item.answer,
            isKeep: idx === 0,
          })),
        });
      }

      applyGroups(dupGroups);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : 'AI 查重失败，请确认已配置 API Key');
      setMode('error');
    }
  };

  const toggleGroupSelect = (keepId: number) => {
    setSelectedKeepIds((prev) => {
      const next = new Set(prev);
      if (next.has(keepId)) next.delete(keepId);
      else next.add(keepId);
      return next;
    });
  };

  const toggleGroupExpand = (keepId: number) => {
    setExpandedKeepIds((prev) => {
      const next = new Set(prev);
      if (next.has(keepId)) next.delete(keepId);
      else next.add(keepId);
      return next;
    });
  };

  const selectedGroups = groups.filter((g) => selectedKeepIds.has(g.keepId));
  const selectedDeleteCount = selectedGroups.reduce((sum, g) => sum + g.duplicateIds.length, 0);

  const handleConfirm = async () => {
    if (selectedDeleteCount === 0) return;
    const idsToDelete = selectedGroups.flatMap((g) => g.duplicateIds);
    try {
      await onConfirmDedup(idsToDelete);
      reset();
      onClose();
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : '执行去重失败');
      setMode('error');
    }
  };

  return (
    <Dialog open={open} onClose={handleClose} title="批量查重去重" size="lg">
      <div className="space-y-6">
        {mode === 'idle' && (
          <div className="space-y-4">
            <p className="text-sm text-gray-500 dark:text-gray-400">
              选择查重方式，系统将自动识别重复题目并默认保留最早创建的一条，支持勾选审核后再去重。
            </p>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
              <button
                type="button"
                onClick={() => void handleExactCheck()}
                className="flex flex-col items-start gap-2 rounded-card border border-gray-200 bg-white p-5 text-left transition-colors hover:border-gray-900 hover:bg-gray-50 dark:border-gray-800 dark:bg-[#161616] dark:hover:border-gray-400 dark:hover:bg-gray-800/60"
              >
                <ScanSearch
                  className="size-6 text-gray-800 dark:text-gray-200"
                  strokeWidth={1.65}
                />
                <span className="font-semibold text-gray-900 dark:text-gray-100">精确查重</span>
                <span className="text-xs text-gray-500 dark:text-gray-400">
                  匹配题干 + 答案 + 选项完全一致的题目，速度快、无需联网。
                </span>
              </button>

              <button
                type="button"
                onClick={() => void handleSemanticCheck()}
                className="flex flex-col items-start gap-2 rounded-card border border-gray-200 bg-white p-5 text-left transition-colors hover:border-gray-900 hover:bg-gray-50 dark:border-gray-800 dark:bg-[#161616] dark:hover:border-gray-400 dark:hover:bg-gray-800/60"
              >
                <Sparkles className="size-6 text-gray-800 dark:text-gray-200" strokeWidth={1.65} />
                <span className="font-semibold text-gray-900 dark:text-gray-100">本地语义查重</span>
                <span className="text-xs text-gray-500 dark:text-gray-400">
                  纯离线本地向量聚类，快速识别改写或近义重复题，无需 API Key。
                </span>
              </button>

              <button
                type="button"
                onClick={() => void handleAiCheck()}
                className="flex flex-col items-start gap-2 rounded-card border border-gray-200 bg-white p-5 text-left transition-colors hover:border-gray-900 hover:bg-gray-50 dark:border-gray-800 dark:bg-[#161616] dark:hover:border-gray-400 dark:hover:bg-gray-800/60"
              >
                <Bot className="size-6 text-gray-800 dark:text-gray-200" strokeWidth={1.65} />
                <span className="font-semibold text-gray-900 dark:text-gray-100">AI 模糊查重</span>
                <span className="text-xs text-gray-500 dark:text-gray-400">
                  借助 AI 识别语义相似的题目，可逐组展开核对后再删除（需已配置 API Key）。
                </span>
              </button>
            </div>
          </div>
        )}

        {(mode === 'exact-checking' || mode === 'semantic-checking' || mode === 'ai-checking') && (
          <div className="flex flex-col items-center gap-4 py-10">
            <Loader2 className="size-10 animate-spin text-primary" />
            <p className="font-semibold text-gray-600 dark:text-gray-300">
              {mode === 'ai-checking'
                ? 'AI 正在分析题目相似度…'
                : mode === 'semantic-checking'
                  ? '正在计算本地语义向量并聚类…'
                  : '正在扫描重复题目…'}
            </p>
          </div>
        )}

        {mode === 'no-duplicates' && (
          <div className="flex flex-col items-center gap-4 py-10">
            <CheckCircle2 className="size-12 text-green-500" />
            <p className="text-lg font-bold text-gray-800 dark:text-gray-100">未发现重复题目</p>
            <p className="text-sm text-gray-500 dark:text-gray-400">
              {checkType === 'ai' ? 'AI' : '精确扫描'}完成，当前扫描范围内没有重复内容。
            </p>
            {truncatedNotice && <p className="text-xs text-amber-600">{truncatedNotice}</p>}
            <ActionButton variant="secondary" onClick={handleClose}>
              关闭
            </ActionButton>
          </div>
        )}

        {mode === 'error' && (
          <div className="space-y-4">
            <div className="flex items-start gap-3 rounded-2xl bg-red-50 p-4 text-red-700 dark:bg-red-900/20 dark:text-red-300">
              <AlertTriangle className="mt-0.5 size-5 shrink-0" />
              <p className="text-sm">{errorMsg}</p>
            </div>
            <div className="flex justify-end gap-3">
              <ActionButton variant="secondary" onClick={reset}>
                重试
              </ActionButton>
              <ActionButton variant="secondary" onClick={handleClose}>
                关闭
              </ActionButton>
            </div>
          </div>
        )}

        {mode === 'results' && groups.length > 0 && (
          <div className="space-y-4">
            <div className="rounded-control border border-amber-200/80 bg-amber-50/70 px-4 py-3 dark:border-amber-900/50 dark:bg-amber-950/30">
              <p className="text-xs font-medium text-amber-900 dark:text-amber-200">
                发现 {groups.length} 组重复，已勾选 {selectedGroups.length} 组（将删除{' '}
                <span className="text-sm font-bold">{selectedDeleteCount}</span>{' '}
                道多余题目，每组保留最早创建的一条）。
              </p>
              {truncatedNotice && (
                <p className="mt-1 text-xs text-amber-700/90 dark:text-amber-300/80">
                  {truncatedNotice}
                </p>
              )}
            </div>

            <ul className="max-h-72 space-y-2.5 overflow-y-auto pr-1">
              {groups.map((group, i) => {
                const checked = selectedKeepIds.has(group.keepId);
                const expanded = expandedKeepIds.has(group.keepId);
                return (
                  <li
                    key={group.keepId}
                    className="rounded-xl border border-gray-200 bg-gray-50/80 p-3 text-sm dark:border-gray-700 dark:bg-gray-800/70"
                  >
                    <div className="flex items-start gap-3">
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleGroupSelect(group.keepId)}
                        className="mt-1 size-4 shrink-0 rounded border-gray-300 accent-gray-900 dark:accent-gray-100"
                        aria-label={`选择第 ${i + 1} 组去重`}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="shrink-0 rounded-chip border border-gray-300 bg-white px-2 py-0.5 text-xs font-semibold text-gray-800 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-200">
                            组 {i + 1} · ×{group.count} 条
                          </span>
                          {group.reason && (
                            <span className="text-xs text-gray-500 dark:text-gray-400">
                              原因：{group.reason}
                            </span>
                          )}
                        </div>
                        <p className="mt-1.5 text-gray-700 dark:text-gray-200">
                          {truncate(group.sampleContent, MAX_CONTENT_PREVIEW)}
                        </p>
                      </div>
                      {group.items && group.items.length > 0 && (
                        <button
                          type="button"
                          onClick={() => toggleGroupExpand(group.keepId)}
                          className="inline-flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-gray-700 hover:bg-gray-200/70 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-700 dark:hover:text-white"
                        >
                          {expanded ? (
                            <>
                              收起 <ChevronUp size={14} />
                            </>
                          ) : (
                            <>
                              对比 <ChevronDown size={14} />
                            </>
                          )}
                        </button>
                      )}
                    </div>

                    {expanded && group.items && (
                      <div className="mt-3 space-y-2 border-t border-gray-200 pt-2.5 dark:border-gray-700">
                        {group.items.map((item) => (
                          <div
                            key={item.id}
                            className="rounded-lg bg-white px-3 py-2 text-xs dark:bg-gray-900/60"
                          >
                            <div className="mb-1 flex items-center gap-2">
                              <span
                                className={
                                  item.isKeep
                                    ? 'rounded bg-green-100 px-1.5 py-0.5 font-bold text-green-700 dark:bg-green-900/40 dark:text-green-300'
                                    : 'rounded bg-red-100 px-1.5 py-0.5 font-bold text-red-700 dark:bg-red-900/40 dark:text-red-300'
                                }
                              >
                                {item.isKeep ? '保留' : '将删除'}
                              </span>
                              <span className="text-gray-400">ID #{item.id}</span>
                            </div>
                            <p className="whitespace-pre-wrap text-gray-700 dark:text-gray-200">
                              {item.content}
                            </p>
                            <p className="mt-1 text-gray-500 dark:text-gray-400">
                              答案：{item.answer}
                            </p>
                          </div>
                        ))}
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>

            <div className="flex justify-end gap-3 pt-1">
              <ActionButton variant="secondary" onClick={handleClose} disabled={submitting}>
                取消
              </ActionButton>
              <ActionButton
                variant="danger"
                icon={Trash2}
                onClick={() => void handleConfirm()}
                loading={submitting}
                disabled={submitting || selectedDeleteCount === 0}
              >
                确认去重（删除 {selectedDeleteCount} 题）
              </ActionButton>
            </div>
          </div>
        )}
      </div>
    </Dialog>
  );
}

export default DuplicateCheckDialog;
