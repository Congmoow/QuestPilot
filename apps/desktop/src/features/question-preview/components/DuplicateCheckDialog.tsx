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
import Dialog from '../../../components/Dialog';
import { ActionButton } from '../../../components/ui';
import { useDuplicateCheck, type EnrichedDuplicateGroup } from '../hooks/useDuplicateCheck';

type DuplicateCheckDialogProps = {
  open: boolean;
  onClose: () => void;
  onConfirmDedup: (idsToDelete: number[]) => Promise<void>;
  bankId: number;
  submitting: boolean;
};

const MAX_CONTENT_PREVIEW = 72;

function truncate(text: string, max: number) {
  return text.length <= max ? text : `${text.slice(0, max)}…`;
}

export function DuplicateCheckDialog({
  open,
  onClose,
  onConfirmDedup,
  bankId,
  submitting,
}: DuplicateCheckDialogProps) {
  const {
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
  } = useDuplicateCheck({ open, bankId, submitting, onConfirmDedup, onClose });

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
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="font-semibold text-gray-900 dark:text-gray-100">
                    本地语义查重
                  </span>
                  <span className="rounded bg-gray-100 px-1.5 py-0.5 text-[10px] font-medium text-gray-600 dark:bg-[#242424] dark:text-gray-400">
                    {isBgeActive ? 'BGE 512d' : 'n-gram 256d'}
                  </span>
                </div>
                <span className="text-xs text-gray-500 dark:text-gray-400">
                  {isBgeActive
                    ? '使用已下载的 BGE-Small-ZH 离线语义向量聚类，支持展开逐题核对。'
                    : '纯离线本地向量聚类，可在「设置 → AI API」按需下载 BGE 中文语义模型。'}
                </span>
              </button>
              <button
                type="button"
                onClick={() => void handleAiCheck()}
                className="flex flex-col items-start gap-2 rounded-card border border-gray-200 bg-white p-5 text-left transition-colors hover:border-gray-900 hover:bg-gray-50 dark:border-gray-800 dark:bg-[#161616] dark:hover:border-gray-400 dark:hover:bg-gray-800/60"
              >
                <Bot className="size-6 text-gray-800 dark:text-gray-200" strokeWidth={1.65} />
                <span className="font-semibold text-gray-900 dark:text-gray-100">
                  {isBgeActive ? '两阶段 AI 查重' : 'AI 模糊查重'}
                </span>
                <span className="text-xs text-gray-500 dark:text-gray-400">
                  {isBgeActive
                    ? 'BGE 向量全库召回候选对 + AI 精准复判剔除反义混淆题，大题库更省 Token。'
                    : '借助 AI 识别语义相似的题目，大题库自动结合本地向量预召回（需配置 API Key）。'}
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
                发现 {groups.length} 组重复，已勾选{' '}
                {groups.filter((group) => selectedKeepIds.has(group.keepId)).length} 组（将删除{' '}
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
              {groups.map((group: EnrichedDuplicateGroup, index) => {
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
                        aria-label={`选择第 ${index + 1} 组去重`}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="shrink-0 rounded-chip border border-gray-300 bg-white px-2 py-0.5 text-xs font-semibold text-gray-800 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-200">
                            组 {index + 1} · ×{group.count} 条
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
                              <span>收起</span>
                              <ChevronUp size={14} />
                            </>
                          ) : (
                            <>
                              <span>对比</span>
                              <ChevronDown size={14} />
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
              <ActionButton variant="secondary" onClick={handleClose} disabled={busy}>
                取消
              </ActionButton>
              <ActionButton
                variant="danger"
                icon={Trash2}
                onClick={() => void handleConfirm()}
                loading={busy}
                disabled={busy || selectedDeleteCount === 0}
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
