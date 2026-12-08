import { useState } from 'react';
import { Brain, Eye, EyeOff, Loader2, Play, Trash2 } from 'lucide-react';
import CodeAwareText from '../../../components/CodeAwareText';
import ConfirmDialog from '../../../components/ConfirmDialog';
import { cn } from '../../../lib/utils';
import { VirtualStack } from '../../../shared/ui/VirtualStack';
import {
  ActionButton,
  AlertBanner,
  EmptyState,
  Field,
  IconButton,
  PageHeader,
  Pagination,
  SearchInput,
  SelectInput,
  SurfaceCard,
  TextInput,
  ToolbarCard,
  TypeBadge,
} from '../../../components/ui';
import type { WrongBookState } from '../hooks/useWrongBook';
import { TYPE_LABELS } from '../utils/labels';
import CuotiIcon from './CuotiIcon';
import FsrsReviewDialog from './FsrsReviewDialog';

type WrongBookListProps = Pick<
  WrongBookState,
  | 'banks'
  | 'bankNameMap'
  | 'threshold'
  | 'selectedBankId'
  | 'setSelectedBankId'
  | 'practiceCountInput'
  | 'setPracticeCountInput'
  | 'normalizePracticeCountInput'
  | 'searchKeyword'
  | 'setSearchKeyword'
  | 'items'
  | 'total'
  | 'totalPages'
  | 'page'
  | 'loading'
  | 'loadError'
  | 'removingId'
  | 'clearDialogOpen'
  | 'setClearDialogOpen'
  | 'currentBankName'
  | 'loadItems'
  | 'startPractice'
  | 'handleRemoveItem'
  | 'handleClear'
>;

const WrongBookList = ({
  banks,
  bankNameMap,
  threshold,
  selectedBankId,
  setSelectedBankId,
  practiceCountInput,
  setPracticeCountInput,
  normalizePracticeCountInput,
  searchKeyword,
  setSearchKeyword,
  items,
  total,
  totalPages,
  page,
  loading,
  loadError,
  removingId,
  clearDialogOpen,
  setClearDialogOpen,
  currentBankName,
  loadItems,
  startPractice,
  handleRemoveItem,
  handleClear,
}: WrongBookListProps) => {
  const [revealedIds, setRevealedIds] = useState<Record<number, boolean>>({});
  const [revealAll, setRevealAll] = useState(false);
  const [fsrsOpen, setFsrsOpen] = useState(false);

  const toggleReveal = (id: number) => {
    setRevealedIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const handleToggleRevealAll = () => {
    const next = !revealAll;
    setRevealAll(next);
    const map: Record<number, boolean> = {};
    items.forEach((item) => {
      map[item.questionId] = next;
    });
    setRevealedIds(map);
  };

  const isAnswerOption = (answer: string, optionId: string, type: string) =>
    type === 'multiple' ? answer.split('|').includes(optionId) : answer === optionId;

  return (
    <div className="space-y-6">
      <PageHeader title="错题本" subtitle="记录每次练习做错的题目，并支持随机练错题" />

      <ToolbarCard>
        <div className="grid grid-cols-1 gap-4 md:grid-cols-[minmax(0,1fr)_130px_auto] md:items-end">
          <Field label="题库筛选">
            <SelectInput
              value={selectedBankId || ''}
              onChange={(e) => setSelectedBankId(e.target.value ? Number(e.target.value) : null)}
            >
              <option value="">全部题库</option>
              {banks.map((bank) => (
                <option key={bank.id} value={bank.id}>
                  {bank.name}
                </option>
              ))}
            </SelectInput>
          </Field>

          <Field label="练习题数">
            <TextInput
              type="text"
              inputMode="numeric"
              value={practiceCountInput}
              onChange={(e) => setPracticeCountInput(e.target.value.replace(/[^\d]/g, ''))}
              onBlur={normalizePracticeCountInput}
              placeholder="20"
            />
          </Field>

          <div className="flex flex-wrap gap-2.5">
            <ActionButton
              icon={Play}
              onClick={() => void startPractice()}
              disabled={loading || total === 0}
              loading={loading}
            >
              随机练错题
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={Brain}
              onClick={() => setFsrsOpen(true)}
              disabled={loading}
            >
              FSRS 间隔复习
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={Trash2}
              onClick={() => setClearDialogOpen(true)}
              disabled={loading || total === 0}
            >
              清空
            </ActionButton>
          </div>
        </div>

        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="rounded-control border border-gray-200/80 bg-white px-3.5 py-2 text-xs font-medium text-gray-600 dark:border-[#292929] dark:bg-[#161616] dark:text-gray-300">
            当前筛选：
            <span className="font-semibold text-gray-900 dark:text-gray-100">
              {currentBankName}
            </span>
            ，共 <span className="font-semibold text-gray-900 dark:text-gray-100">{total}</span>{' '}
            道错题（累计答对 {threshold} 次自动移出）
          </div>
          {total > 0 && (
            <div className="flex items-center gap-2">
              <SearchInput
                value={searchKeyword}
                onChange={(e) => setSearchKeyword(e.target.value)}
                onClear={() => setSearchKeyword('')}
                placeholder="筛选本页错题..."
                className="w-full sm:w-52"
              />
              <ActionButton
                variant="secondary"
                size="sm"
                icon={revealAll ? EyeOff : Eye}
                onClick={handleToggleRevealAll}
                className="shrink-0"
              >
                {revealAll ? '隐藏答案' : '显示答案'}
              </ActionButton>
            </div>
          )}
        </div>
      </ToolbarCard>

      {loadError && <AlertBanner type="danger">{loadError}</AlertBanner>}

      {loading && items.length === 0 ? (
        <SurfaceCard className="flex min-h-[260px] items-center justify-center gap-3 text-gray-500">
          <Loader2 className="size-7 animate-spin text-primary" />
          <span className="font-semibold">错题加载中...</span>
        </SurfaceCard>
      ) : total === 0 ? (
        <SurfaceCard padding="p-8">
          <EmptyState
            icon={CuotiIcon}
            title="错题本暂无题目"
            description="继续练习，系统会自动收集你的错题，帮助你针对性提升哦～"
            className="min-h-[360px]"
            bareIcon
          />
        </SurfaceCard>
      ) : items.length === 0 ? (
        <SurfaceCard padding="p-8">
          <EmptyState
            title="本页未找到匹配的错题"
            description="尝试更换筛选关键词或清空搜索条件。"
            action={
              <ActionButton variant="secondary" onClick={() => setSearchKeyword('')}>
                清空筛选
              </ActionButton>
            }
          />
        </SurfaceCard>
      ) : (
        <div className="space-y-4">
          <VirtualStack
            items={items}
            getItemKey={(item) => item.questionId}
            estimateSize={240}
            renderItem={(item) => {
              const q = item.question;
              const isRevealed = Boolean(revealedIds[item.questionId]);
              const bankName = bankNameMap.get(item.bankId);
              const isRemoving = removingId === item.questionId;

              return (
                <article className="ui-card min-w-0 overflow-hidden p-6">
                  <div className="flex items-start gap-4">
                    <div className="min-w-0 flex-1 space-y-4">
                      <div className="flex flex-wrap items-center gap-2.5">
                        <TypeBadge type={q?.type} label={TYPE_LABELS[q?.type] || '题目'} />
                        {!selectedBankId && bankName && (
                          <span className="rounded-chip bg-gray-100 px-2.5 py-1 text-xs font-medium text-gray-600 dark:bg-gray-700 dark:text-gray-300">
                            {bankName}
                          </span>
                        )}
                        <span className="ml-auto rounded-chip bg-red-50 px-2.5 py-1 text-xs font-bold text-red-600 dark:bg-red-900/30 dark:text-red-300">
                          错 {item.wrongCount} 次 · 对 {item.correctCount}/{threshold} 次
                        </span>
                      </div>

                      <div className="text-base font-semibold leading-8 text-gray-900 dark:text-gray-100">
                        <CodeAwareText text={q?.content} />
                      </div>

                      {q?.options && q.options.length > 0 && (
                        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                          {q.options.map((opt) => {
                            const correct = isRevealed && isAnswerOption(q.answer, opt.id, q.type);
                            return (
                              <div
                                key={opt.id}
                                className={cn(
                                  'rounded-xl border px-4 py-2.5 text-sm',
                                  correct
                                    ? 'border-green-200 bg-green-50 text-green-700 dark:border-green-800 dark:bg-green-900/25 dark:text-green-300'
                                    : 'border-gray-200/85 bg-white text-gray-700 dark:border-[#292929] dark:bg-[#161616] dark:text-gray-300',
                                )}
                              >
                                <div className="flex gap-2">
                                  <span className="shrink-0 font-bold">{opt.id}.</span>
                                  <CodeAwareText
                                    text={opt.text}
                                    className="min-w-0 flex-1 bg-transparent p-0"
                                  />
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}

                      <div className="flex items-center gap-3">
                        <button
                          type="button"
                          onClick={() => toggleReveal(item.questionId)}
                          className="inline-flex items-center gap-1.5 text-xs font-medium text-gray-700 hover:text-gray-900 hover:underline dark:text-gray-300 dark:hover:text-white"
                        >
                          {isRevealed ? <EyeOff size={14} /> : <Eye size={14} />}
                          {isRevealed ? '隐藏答案与解析' : '查看答案与解析'}
                        </button>
                      </div>

                      {isRevealed && (
                        <div className="space-y-2.5">
                          <div className="rounded-2xl bg-green-50 px-4 py-3 text-sm dark:bg-green-900/20">
                            <span className="font-semibold text-gray-700 dark:text-gray-200">
                              答案：
                            </span>
                            <span className="font-bold text-green-700 dark:text-green-300">
                              {q?.type === 'fill'
                                ? q.answer.split('|').join(' / ')
                                : q?.answer || '（未填写）'}
                            </span>
                          </div>
                          {q?.analysis && (
                            <div className="rounded-control border border-gray-200/80 bg-gray-50 px-4 py-3 text-sm text-gray-600 dark:border-gray-800 dark:bg-gray-800/50 dark:text-gray-300">
                              <span className="font-semibold text-gray-700 dark:text-gray-200">
                                解析：
                              </span>
                              <div className="mt-1">
                                <CodeAwareText text={q.analysis} className="bg-transparent p-0" />
                              </div>
                            </div>
                          )}
                        </div>
                      )}
                    </div>

                    <IconButton
                      label="移除错题"
                      icon={
                        isRemoving ? () => <Loader2 size={18} className="animate-spin" /> : Trash2
                      }
                      onClick={() => void handleRemoveItem(item.questionId)}
                      disabled={isRemoving}
                      className="shrink-0 hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
                    />
                  </div>
                </article>
              );
            }}
          />

          <Pagination
            page={page}
            totalPages={totalPages}
            onPageChange={(next) => loadItems(selectedBankId, next)}
          />
        </div>
      )}

      <ConfirmDialog
        open={clearDialogOpen}
        onClose={() => setClearDialogOpen(false)}
        onConfirm={handleClear}
        title="清空错题本"
        message={
          selectedBankId ? '确定要清空该题库下的全部错题吗？' : '确定要清空全部题库的错题吗？'
        }
        confirmText="清空"
        type="danger"
        loading={loading}
      />

      <FsrsReviewDialog
        open={fsrsOpen}
        onClose={() => setFsrsOpen(false)}
        bankId={selectedBankId}
      />
    </div>
  );
};

export default WrongBookList;
