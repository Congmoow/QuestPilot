import { useCallback, useMemo, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { ExternalLink, RefreshCw, Download, XCircle, AlertTriangle, List } from 'lucide-react';
import { toast } from 'sonner';
import {
  closePtaLoginWindow,
  fetchPtaProblemSet,
  getPtaSessionStatus,
  importQuestions,
  listPtaProblemSets,
  openPtaLoginWindow,
  type PtaFetchResult,
  type PtaProblemSetSummary,
  type PtaWindowStatus,
  type QuestionBank,
} from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import { Dialog } from '../../../components/Dialog';
import { ActionButton, AlertBanner, Field, SelectInput, TextInput } from '../../../components/ui';
import {
  isPtaObjectiveType,
  normalizePtaQuestionForImport,
  ptaTypeLabel,
} from '../utils/ptaHelpers';

type PtaImportDialogProps = {
  open: boolean;
  onClose: () => void;
  banks: QuestionBank[];
  selectedBankId: number | null;
  onSelectBankId: (bankId: number | null) => void;
};

const ANSWER_SOURCE_BADGE: Record<string, { label: string; className: string }> = {
  standard: {
    label: '标准答案',
    className: 'bg-green-100 text-green-700 dark:bg-green-900/40 dark:text-green-300',
  },
  submission: {
    label: '本人提交',
    className: 'bg-blue-100 text-blue-700 dark:bg-blue-900/40 dark:text-blue-300',
  },
  none: {
    label: '待补答案',
    className: 'bg-amber-100 text-amber-700 dark:bg-amber-900/40 dark:text-amber-300',
  },
};

export function PtaImportDialog({
  open,
  onClose,
  banks,
  selectedBankId,
  onSelectBankId,
}: PtaImportDialogProps) {
  const qc = useQueryClient();
  const [status, setStatus] = useState<PtaWindowStatus>({
    isOpen: false,
    currentUrl: null,
    problemSetId: null,
    hasSession: false,
  });
  const [problemSets, setProblemSets] = useState<PtaProblemSetSummary[]>([]);
  const [urlOrId, setUrlOrId] = useState('');
  const [busy, setBusy] = useState<'window' | 'status' | 'list' | 'fetch' | 'import' | null>(null);
  const [error, setError] = useState('');
  const [fetchResult, setFetchResult] = useState<PtaFetchResult | null>(null);
  const [includeSubjective, setIncludeSubjective] = useState(true);
  const [selectedIndices, setSelectedIndices] = useState<Set<number>>(new Set());
  const [answerOverrides, setAnswerOverrides] = useState<Record<number, string>>({});

  const refreshStatus = useCallback(async () => {
    setBusy('status');
    setError('');
    try {
      const next = await getPtaSessionStatus();
      setStatus(next);
      if (next.problemSetId) {
        setUrlOrId((prev) => (prev.trim() ? prev : next.problemSetId || ''));
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : '读取 PTA 窗口状态失败');
    } finally {
      setBusy(null);
    }
  }, []);

  const handleOpenWindow = async () => {
    setBusy('window');
    setError('');
    try {
      const next = await openPtaLoginWindow();
      setStatus(next);
      if (next.problemSetId) {
        setUrlOrId((prev) => (prev.trim() ? prev : next.problemSetId || ''));
      }
      toast.success('已打开 PTA 登录窗口，请完成登录并打开目标题集');
    } catch (err) {
      setError(err instanceof Error ? err.message : '打开 PTA 登录窗口失败');
    } finally {
      setBusy(null);
    }
  };

  const handleCloseWindow = async () => {
    setBusy('window');
    setError('');
    try {
      await closePtaLoginWindow();
      setStatus({ isOpen: false, currentUrl: null, problemSetId: null, hasSession: false });
    } catch (err) {
      setError(err instanceof Error ? err.message : '关闭 PTA 窗口失败');
    } finally {
      setBusy(null);
    }
  };

  const handleLoadProblemSets = async () => {
    setBusy('list');
    setError('');
    try {
      const list = await listPtaProblemSets();
      setProblemSets(list);
      if (list.length === 0) {
        toast.warning('未获取到可用题集，请确认登录窗口已完成登录');
      } else {
        toast.success(`已读取 ${list.length} 个 PTA 题集`);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : '读取 PTA 题集列表失败');
    } finally {
      setBusy(null);
    }
  };

  const handleFetch = async () => {
    setBusy('fetch');
    setError('');
    try {
      const result = await fetchPtaProblemSet(urlOrId.trim() || null);
      setFetchResult(result);
      setAnswerOverrides({});
      const initialSelected = new Set<number>();
      result.questions.forEach((item, idx) => {
        if (includeSubjective || isPtaObjectiveType(item.ptaType)) {
          initialSelected.add(idx);
        }
      });
      setSelectedIndices(initialSelected);
      if (result.questions.length === 0) {
        toast.warning('未获取到可导入题目，请确认已在 PTA 窗口打开目标题集');
      } else {
        toast.success(`已读取 ${result.questions.length} 道 PTA 题目，请核对后导入`);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : '拉取 PTA 题目失败');
    } finally {
      setBusy(null);
    }
  };

  const visibleEntries = useMemo(() => {
    if (!fetchResult) return [];
    return fetchResult.questions
      .map((item, idx) => ({ item, idx }))
      .filter(({ item }) => includeSubjective || isPtaObjectiveType(item.ptaType));
  }, [fetchResult, includeSubjective]);

  const checkedEntries = useMemo(
    () => visibleEntries.filter(({ idx }) => selectedIndices.has(idx)),
    [visibleEntries, selectedIndices],
  );

  const toggleIndex = (idx: number) => {
    setSelectedIndices((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  };

  const toggleAllVisible = () => {
    setSelectedIndices((prev) => {
      const allChecked =
        visibleEntries.length > 0 && visibleEntries.every(({ idx }) => prev.has(idx));
      const next = new Set(prev);
      if (allChecked) {
        visibleEntries.forEach(({ idx }) => next.delete(idx));
      } else {
        visibleEntries.forEach(({ idx }) => next.add(idx));
      }
      return next;
    });
  };

  const handleImport = async () => {
    if (!selectedBankId) {
      setError('请先选择目标题库');
      return;
    }
    if (checkedEntries.length === 0) {
      setError('请至少勾选一道要导入的题目');
      return;
    }
    setBusy('import');
    setError('');
    try {
      const payload = checkedEntries.map(({ item, idx }) =>
        normalizePtaQuestionForImport(item, answerOverrides[idx]),
      );
      const res = await importQuestions(selectedBankId, payload);
      void qc.invalidateQueries({ queryKey: ['questions', selectedBankId] });
      void qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() });
      void qc.invalidateQueries({ queryKey: ['dashboard'] });
      if (res.failed === 0) {
        toast.success(`成功从 PTA 导入 ${res.success} 道题目`);
      } else {
        toast.warning(`PTA 导入完成：成功 ${res.success} 道，失败 ${res.failed} 道`);
      }
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : '导入题目失败');
    } finally {
      setBusy(null);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} title="从 PTA（拼题A）登录导入" size="xl">
      <div className="space-y-5">
        <AlertBanner type="info" title="隐私与安全说明">
          登录在独立的隔离窗口中进行（不向远程网页开放本地 IPC 权限）；会话 Cookie 仅在 Rust
          内存中临时读取，不落盘、不上传至第三方。若出现 SSO 或人机验证，请在登录窗口中手动完成。
        </AlertBanner>

        <div className="flex flex-wrap items-center gap-2.5">
          <ActionButton
            variant="primary"
            icon={ExternalLink}
            onClick={() => void handleOpenWindow()}
            loading={busy === 'window'}
          >
            {status.isOpen ? '切回 PTA 登录窗口' : '打开 PTA 登录窗口'}
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={RefreshCw}
            onClick={() => void refreshStatus()}
            loading={busy === 'status'}
          >
            刷新状态
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={List}
            onClick={() => void handleLoadProblemSets()}
            loading={busy === 'list'}
            disabled={busy !== null && busy !== 'list'}
          >
            加载我的题集
          </ActionButton>
          {status.isOpen && (
            <ActionButton
              variant="secondary"
              icon={XCircle}
              onClick={() => void handleCloseWindow()}
              disabled={busy !== null}
            >
              关闭窗口
            </ActionButton>
          )}
          <div className="flex flex-wrap items-center gap-2 text-xs text-gray-600 dark:text-gray-300">
            <span className="rounded-full border border-gray-200 px-2.5 py-1 dark:border-gray-700">
              窗口：{status.isOpen ? '已打开' : '未打开'}
            </span>
            <span className="rounded-full border border-gray-200 px-2.5 py-1 dark:border-gray-700">
              会话：{status.hasSession ? '已检测到 Cookie' : '未登录'}
            </span>
            {status.problemSetId && (
              <span className="rounded-full border border-green-200 bg-green-50 px-2.5 py-1 text-green-700 dark:border-green-900 dark:bg-green-950/40 dark:text-green-300">
                当前题集：{status.problemSetId}
              </span>
            )}
          </div>
        </div>

        <div className="grid gap-4 sm:grid-cols-2">
          <Field label="目标题库" required>
            <SelectInput
              value={selectedBankId || ''}
              onChange={(e) => onSelectBankId(e.target.value ? Number(e.target.value) : null)}
              disabled={busy === 'import'}
            >
              <option value="">请选择题库...</option>
              {banks.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name}
                </option>
              ))}
            </SelectInput>
          </Field>
          <Field label="PTA 题集链接或数字 ID" hint="留空时自动读取登录窗口当前打开的题集">
            <TextInput
              value={urlOrId}
              onChange={(e) => setUrlOrId(e.target.value)}
              placeholder="例如：https://pintia.cn/problem-sets/..."
              disabled={busy === 'fetch' || busy === 'import'}
            />
          </Field>
        </div>

        {problemSets.length > 0 && (
          <Field label="从我的 PTA 题集选择">
            <SelectInput
              value={urlOrId}
              onChange={(e) => setUrlOrId(e.target.value)}
              disabled={busy === 'fetch' || busy === 'import'}
            >
              <option value="">请选择一个题集...</option>
              {problemSets.map((ps) => (
                <option key={ps.id} value={ps.id}>
                  {ps.name}（{ps.id}）
                </option>
              ))}
            </SelectInput>
          </Field>
        )}

        <div className="flex flex-wrap items-center justify-between gap-3">
          <label className="flex cursor-pointer items-center gap-2 text-sm text-gray-700 dark:text-gray-200">
            <input
              type="checkbox"
              checked={includeSubjective}
              onChange={(e) => setIncludeSubjective(e.target.checked)}
              className="h-4 w-4 rounded border-gray-300"
            />
            包含编程 / 函数 / 代码补全 / 主观题（按简答题导入）
          </label>
          <ActionButton
            variant="primary"
            icon={Download}
            onClick={() => void handleFetch()}
            loading={busy === 'fetch'}
            disabled={busy !== null && busy !== 'fetch'}
          >
            提取题目
          </ActionButton>
        </div>

        {error && (
          <AlertBanner type="danger" title="操作提示">
            {error}
          </AlertBanner>
        )}

        {fetchResult && (
          <div className="space-y-3 rounded-card border border-gray-200 p-4 dark:border-gray-800">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="text-sm font-semibold text-gray-900 dark:text-gray-100">
                {fetchResult.title || `题集 ${fetchResult.problemSetId}`}（共读取{' '}
                {fetchResult.questions.length} 题
                {fetchResult.skippedCount > 0 ? `，跳过 ${fetchResult.skippedCount} 题` : ''}）
              </div>
              <button
                type="button"
                onClick={toggleAllVisible}
                className="text-xs font-medium text-blue-600 hover:underline dark:text-blue-400"
              >
                {visibleEntries.length > 0 &&
                visibleEntries.every(({ idx }) => selectedIndices.has(idx))
                  ? '取消全选'
                  : '全选当前列表'}
              </button>
            </div>

            {fetchResult.warnings.length > 0 && (
              <div className="space-y-1 rounded-xl border border-amber-200 bg-amber-50/70 p-3 text-xs text-amber-800 dark:border-amber-900/50 dark:bg-amber-950/30 dark:text-amber-200">
                {fetchResult.warnings.map((w, i) => (
                  <div key={i} className="flex items-start gap-1.5">
                    <AlertTriangle size={14} className="mt-0.5 shrink-0" />
                    <span>{w}</span>
                  </div>
                ))}
              </div>
            )}

            <div className="max-h-72 space-y-2 overflow-y-auto pr-1">
              {visibleEntries.map(({ item, idx }) => {
                const ansVal = answerOverrides[idx] ?? item.question.answer;
                const badgeKey = !ansVal.trim() ? 'none' : item.answerSource || 'standard';
                const badge = ANSWER_SOURCE_BADGE[badgeKey] ?? ANSWER_SOURCE_BADGE.none;
                return (
                  <div
                    key={idx}
                    className="rounded-xl border border-gray-200/90 p-3 dark:border-gray-800"
                  >
                    <div className="flex items-start gap-2.5">
                      <input
                        type="checkbox"
                        checked={selectedIndices.has(idx)}
                        onChange={() => toggleIndex(idx)}
                        className="mt-1 h-4 w-4 shrink-0 rounded border-gray-300"
                      />
                      <div className="min-w-0 flex-1 space-y-2">
                        <div className="flex flex-wrap items-center gap-2 text-xs">
                          <span className="rounded bg-gray-100 px-1.5 py-0.5 font-medium text-gray-700 dark:bg-gray-800 dark:text-gray-200">
                            {ptaTypeLabel(item.ptaType)}
                          </span>
                          {item.label && (
                            <span className="font-mono text-gray-500">{item.label}</span>
                          )}
                          <span className={`rounded px-1.5 py-0.5 ${badge.className}`}>
                            {badge.label}
                          </span>
                        </div>
                        <p className="line-clamp-2 whitespace-pre-wrap text-sm text-gray-800 dark:text-gray-100">
                          {item.question.content}
                        </p>
                        <TextInput
                          value={ansVal}
                          onChange={(e) =>
                            setAnswerOverrides((prev) => ({ ...prev, [idx]: e.target.value }))
                          }
                          placeholder="答案（PTA 未返回时可在此手动填写）"
                          className="h-8 text-xs"
                        />
                      </div>
                    </div>
                  </div>
                );
              })}
              {visibleEntries.length === 0 && (
                <p className="py-6 text-center text-sm text-gray-500">当前筛选条件下没有题目</p>
              )}
            </div>

            <div className="flex justify-end gap-2 border-t border-gray-200 pt-3 dark:border-gray-800">
              <ActionButton variant="secondary" onClick={onClose} disabled={busy === 'import'}>
                取消
              </ActionButton>
              <ActionButton
                variant="primary"
                onClick={() => void handleImport()}
                loading={busy === 'import'}
                disabled={checkedEntries.length === 0 || !selectedBankId}
              >
                导入所选（{checkedEntries.length}）题
              </ActionButton>
            </div>
          </div>
        )}
      </div>
    </Dialog>
  );
}
