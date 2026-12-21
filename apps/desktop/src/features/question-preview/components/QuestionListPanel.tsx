import { lazy, Suspense, useEffect, useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ArrowLeft,
  BookOpen,
  Download,
  Edit,
  FileOutput,
  Filter,
  Plus,
  RotateCcw,
  ScanSearch,
  Search,
  Tags,
  Trash2,
  Upload,
} from 'lucide-react';
import { Link } from '@tanstack/react-router';
import { cn } from '../../../lib/utils';
import { VirtualStack } from '../../../shared/ui/VirtualStack';
import ConfirmDialog from '../../../components/ConfirmDialog';
import DuplicateCheckDialog from './DuplicateCheckDialog';
import ExamExportDialog from './ExamExportDialog';
import TrashDialog from './TrashDialog';
import QuestionEditDialog from '../../../components/QuestionEditDialog';
import CodeAwareText from '../../../components/CodeAwareText';
import {
  ActionButton,
  AlertBanner,
  DataTableShell,
  EmptyState,
  IconButton,
  PageHeader,
  SearchInput,
  SelectInput,
  SurfaceCard,
  TableSkeleton,
  TypeBadge,
} from '../../../components/ui';
import api, { type Question, type QuestionType } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type { QuestionPreviewState } from '../hooks/useQuestionPreview';
import { parseUtcDate } from '../../../lib/date';
import { syncBankKnowledgeInBackground } from '../../../entities/knowledge/autoClassify';
import { QuestionDetailSheet } from './QuestionDetailSheet';

const KnowledgeManageDialog = lazy(
  () => import('../../../entities/knowledge/components/KnowledgeManageDialog'),
);

const typeMap: Record<QuestionType, { label: string }> = {
  single: { label: '单选题' },
  multiple: { label: '多选题' },
  boolean: { label: '判断题' },
  fill: { label: '填空题' },
  short: { label: '简答题' },
};

type TypeFilterValue = QuestionType | 'all';

type QuestionListPanelProps = Pick<
  QuestionPreviewState,
  | 'selectedBank'
  | 'questions'
  | 'total'
  | 'page'
  | 'pageSize'
  | 'totalPages'
  | 'questionsLoading'
  | 'questionsError'
  | 'searchKeyword'
  | 'filterType'
  | 'selectedIds'
  | 'pendingDeleteCount'
  | 'searchInput'
  | 'setSearchInput'
  | 'submitting'
  | 'exporting'
  | 'deleteQuestionsDialogOpen'
  | 'setDeleteQuestionsDialogOpen'
  | 'handleCloseDeleteQuestionsDialog'
  | 'editQuestionDialogOpen'
  | 'setEditQuestionDialogOpen'
  | 'editingQuestion'
  | 'handleSelectAll'
  | 'handleSelectOne'
  | 'handleBackToList'
  | 'handleSearch'
  | 'handleClearSearch'
  | 'handleTypeFilter'
  | 'handlePageChange'
  | 'handleDeleteQuestions'
  | 'handleOpenEditQuestion'
  | 'handleDeleteSingleQuestion'
  | 'handleExportBank'
  | 'handleSaveEditQuestion'
  | 'duplicateDialogOpen'
  | 'setDuplicateDialogOpen'
  | 'handleConfirmDedup'
>;

const isOptionAnswer = (q: Question, optId: string) =>
  q.type === 'multiple' ? q.answer.split('|').includes(optId) : q.answer === optId;

const formatCreatedAt = (value: string) => {
  const d = parseUtcDate(value);
  return d ? d.toLocaleString('zh-CN') : '';
};

const QuestionListPanel = ({
  selectedBank,
  questions,
  total,
  page,
  pageSize,
  totalPages,
  questionsLoading,
  questionsError,
  searchKeyword,
  filterType,
  selectedIds,
  pendingDeleteCount,
  searchInput,
  setSearchInput,
  submitting,
  exporting,
  deleteQuestionsDialogOpen,
  setDeleteQuestionsDialogOpen,
  handleCloseDeleteQuestionsDialog,
  editQuestionDialogOpen,
  setEditQuestionDialogOpen,
  editingQuestion,
  handleSelectAll,
  handleSelectOne,
  handleBackToList,
  handleSearch,
  handleClearSearch,
  handleTypeFilter,
  handlePageChange,
  handleDeleteQuestions,
  handleOpenEditQuestion,
  handleDeleteSingleQuestion,
  handleExportBank,
  handleSaveEditQuestion,
  duplicateDialogOpen,
  setDuplicateDialogOpen,
  handleConfirmDedup,
}: QuestionListPanelProps) => {
  const qc = useQueryClient();
  const [viewingQuestion, setViewingQuestion] = useState<Question | null>(null);
  const [trashDialogOpen, setTrashDialogOpen] = useState(false);
  const [examExportOpen, setExamExportOpen] = useState(false);
  const [knowledgeDialogOpen, setKnowledgeDialogOpen] = useState(false);

  const selectedBankId = selectedBank?.id ?? null;
  const bankTotal = selectedBank?.questionCount ?? total;

  const { data: knowledgePoints = [], refetch: refetchKnowledgePoints } = useQuery({
    queryKey: queryKeys.knowledge.list(selectedBankId ?? 0),
    queryFn: () => api.knowledge.list(selectedBankId as number).catch(() => []),
    enabled: selectedBankId !== null,
  });

  const { data: questionKnowledgeLinks = [], refetch: refetchKnowledgeLinks } = useQuery({
    queryKey: queryKeys.knowledge.questionLinks(selectedBankId ?? 0),
    queryFn: () => api.knowledge.listQuestionLinks(selectedBankId as number).catch(() => []),
    enabled: selectedBankId !== null,
  });

  useEffect(() => {
    if (selectedBankId === null || bankTotal <= 0) return;
    let cancelled = false;
    void syncBankKnowledgeInBackground(selectedBankId).then((res) => {
      if (!cancelled && res && (res.createdPoints > 0 || res.linkedQuestions > 0)) {
        void refetchKnowledgePoints();
        void refetchKnowledgeLinks();
      }
    });
    return () => {
      cancelled = true;
    };
  }, [selectedBankId, bankTotal, refetchKnowledgePoints, refetchKnowledgeLinks]);

  const kpNameById = useMemo(
    () => new Map(knowledgePoints.map((kp) => [kp.id, kp.name])),
    [knowledgePoints],
  );

  const kpIdsByQuestionId = useMemo(() => {
    const map = new Map<number, number[]>();
    for (const link of questionKnowledgeLinks) {
      const list = map.get(link.questionId);
      if (list) list.push(link.kpId);
      else map.set(link.questionId, [link.kpId]);
    }
    return map;
  }, [questionKnowledgeLinks]);

  if (!selectedBank) return null;

  const isFiltered = Boolean(searchKeyword || filterType);

  const handleSaveQuestionKnowledgePoints = async (questionId: number, kpIds: number[]) => {
    await api.knowledge.linkQuestion(questionId, kpIds);
    await Promise.all([
      qc.invalidateQueries({ queryKey: queryKeys.knowledge.all() }),
      qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() }),
      refetchKnowledgeLinks(),
    ]);
  };

  const handleSheetEdit = (question: Question) => {
    setViewingQuestion(null);
    handleOpenEditQuestion(question, { stopPropagation: () => {} } as Parameters<
      typeof handleOpenEditQuestion
    >[1]);
  };

  const handleSheetDelete = (id: number) => {
    setViewingQuestion(null);
    handleDeleteSingleQuestion(id, { stopPropagation: () => {} } as Parameters<
      typeof handleDeleteSingleQuestion
    >[1]);
  };

  const handleCardClick = (q: Question) => {
    // 用户拖选文字复制时不打断打开详情抽屉
    if (window.getSelection()?.toString().trim()) return;
    setViewingQuestion(q);
  };

  return (
    <div className="space-y-6">
      <PageHeader
        title={selectedBank.name}
        subtitle={selectedBank.description || '暂无描述'}
        actions={
          <>
            <Link to="/manual-entry" search={{ bankId: selectedBank.id }}>
              <ActionButton icon={Plus}>手动录入</ActionButton>
            </Link>
            <Link to="/csv-import" search={{ bankId: selectedBank.id }}>
              <ActionButton variant="secondary" icon={Upload}>
                CSV导入
              </ActionButton>
            </Link>
            <ActionButton
              variant="secondary"
              icon={Tags}
              onClick={() => setKnowledgeDialogOpen(true)}
              data-testid="bank-knowledge-manage-btn"
            >
              知识点{knowledgePoints.length > 0 ? ` (${knowledgePoints.length})` : ''}
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={ScanSearch}
              onClick={() => setDuplicateDialogOpen(true)}
              disabled={bankTotal === 0}
            >
              查重去重
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={RotateCcw}
              onClick={() => setTrashDialogOpen(true)}
            >
              回收站
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={FileOutput}
              onClick={() => setExamExportOpen(true)}
              disabled={bankTotal === 0}
            >
              组卷排版 / Anki
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={Download}
              onClick={() => void handleExportBank()}
              disabled={exporting || bankTotal === 0}
              loading={exporting}
            >
              {exporting ? '导出中' : '导出'}
            </ActionButton>
          </>
        }
      />

      <div className="flex items-center gap-3">
        <IconButton
          label="返回题库列表"
          icon={ArrowLeft}
          variant="secondary"
          tooltip={false}
          onClick={handleBackToList}
        />
        <span className="rounded-control border border-gray-200 bg-white px-3 py-1.5 text-xs font-semibold text-gray-700 dark:border-gray-800 dark:bg-[#161616] dark:text-gray-200">
          {isFiltered ? `匹配 ${total} / 共 ${bankTotal} 题` : `${bankTotal} 题`}
        </span>
      </div>

      <DataTableShell
        toolbar={
          <div className="flex flex-col gap-3 md:flex-row md:items-center">
            <div className="flex flex-1 items-center gap-2.5">
              <SearchInput
                value={searchInput}
                onChange={(e) => setSearchInput(e.target.value)}
                onEnter={handleSearch}
                onClear={handleClearSearch}
                placeholder="搜索题目内容..."
                className="min-w-0 flex-1"
              />
              <ActionButton icon={Search} onClick={handleSearch} className="shrink-0">
                搜索
              </ActionButton>
            </div>
            <div className="flex items-center gap-2 md:ml-auto">
              <Filter size={16} className="shrink-0 text-gray-400" />
              <SelectInput
                value={filterType || 'all'}
                onChange={(e) => handleTypeFilter(e.target.value as TypeFilterValue)}
                className="w-full md:w-40"
              >
                <option value="all">所有题型</option>
                <option value="single">单选题</option>
                <option value="multiple">多选题</option>
                <option value="boolean">判断题</option>
                <option value="fill">填空题</option>
                <option value="short">简答题</option>
              </SelectInput>
            </div>
          </div>
        }
      >
        {searchKeyword && (
          <AlertBanner type="info">
            搜索“{searchKeyword}”的结果：{total} 条
            <button
              type="button"
              onClick={handleClearSearch}
              className="ml-2 font-semibold text-gray-900 underline underline-offset-2 hover:opacity-80 dark:text-gray-100"
            >
              清除搜索
            </button>
          </AlertBanner>
        )}

        {questionsError && <AlertBanner type="danger">{questionsError}</AlertBanner>}

        {questionsLoading && <TableSkeleton />}

        {!questionsLoading && questions.length === 0 && (
          <SurfaceCard padding="p-8">
            <EmptyState
              icon={BookOpen}
              title={isFiltered ? '未找到匹配的题目' : '暂无题目'}
              description={
                isFiltered
                  ? '尝试使用其他关键词或切换题型筛选。'
                  : '点击上方按钮添加题目，题目会显示在这里。'
              }
            />
          </SurfaceCard>
        )}

        {!questionsLoading && questions.length > 0 && (
          <div className="space-y-4">
            <SurfaceCard padding="px-5 py-3.5">
              <div className="flex min-h-[36px] items-center justify-between">
                <label className="inline-flex cursor-pointer items-center gap-3 text-sm font-semibold text-gray-500 dark:text-gray-300">
                  <input
                    type="checkbox"
                    className="size-4 rounded border-gray-300 accent-gray-900 dark:accent-gray-100"
                    onChange={handleSelectAll}
                    checked={
                      questions.length > 0 && questions.every((q) => selectedIds.includes(q.id))
                    }
                  />
                  全选本页
                </label>
                {selectedIds.length > 0 && (
                  <ActionButton
                    variant="danger"
                    size="sm"
                    icon={Trash2}
                    onClick={() => setDeleteQuestionsDialogOpen(true)}
                  >
                    删除 ({selectedIds.length})
                  </ActionButton>
                )}
              </div>
            </SurfaceCard>

            <VirtualStack
              items={questions}
              getItemKey={(q) => q.id}
              estimateSize={260}
              renderItem={(q) => (
                <article
                  onClick={() => handleCardClick(q)}
                  className={cn(
                    'ui-card group min-w-0 cursor-pointer overflow-hidden p-5 transition-colors duration-150',
                    selectedIds.includes(q.id)
                      ? 'border-gray-900 ring-1 ring-gray-900/15 dark:border-gray-300'
                      : 'hover:border-gray-300 dark:hover:border-gray-600',
                  )}
                >
                  <div className="flex items-start gap-4">
                    <input
                      type="checkbox"
                      className="mt-2 size-4 shrink-0 rounded border-gray-300 accent-gray-900 dark:accent-gray-100"
                      checked={selectedIds.includes(q.id)}
                      onChange={() => handleSelectOne(q.id)}
                      onClick={(e) => e.stopPropagation()}
                      aria-label={`选择题目 ${q.id}`}
                    />
                    <div className="min-w-0 flex-1 space-y-4">
                      <div className="flex flex-wrap items-center gap-2">
                        <TypeBadge type={q.type} label={typeMap[q.type]?.label || q.type} />
                        {(kpIdsByQuestionId.get(q.id) ?? []).slice(0, 3).map((kpId) => {
                          const name = kpNameById.get(kpId);
                          if (!name) return null;
                          return (
                            <span
                              key={kpId}
                              className="inline-flex items-center rounded-full border border-blue-200/70 bg-blue-50/70 px-2 py-0.5 text-[11px] font-medium text-blue-700 dark:border-sky-900/60 dark:bg-sky-950/40 dark:text-sky-300"
                            >
                              {name}
                            </span>
                          );
                        })}
                        {(kpIdsByQuestionId.get(q.id)?.length ?? 0) > 3 && (
                          <span className="text-[11px] text-gray-400">
                            +{(kpIdsByQuestionId.get(q.id)?.length ?? 0) - 3}
                          </span>
                        )}
                        <span className="ml-auto text-xs text-gray-400">
                          {formatCreatedAt(q.createdAt)}
                        </span>
                      </div>
                      <div className="text-base font-semibold leading-8 text-gray-900 dark:text-gray-100">
                        <CodeAwareText text={q.content} />
                      </div>
                      {q.options && q.options.length > 0 && (
                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                          {q.options.map((opt) => (
                            <div
                              key={opt.id}
                              className={cn(
                                'rounded-2xl border px-4 py-3 text-sm',
                                isOptionAnswer(q, opt.id)
                                  ? 'border-green-200 bg-green-50 text-green-700 dark:border-green-800 dark:bg-green-900/25 dark:text-green-300'
                                  : 'border-gray-100 bg-gray-50 text-gray-600 dark:border-gray-700 dark:bg-gray-800/70 dark:text-gray-300',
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
                          ))}
                        </div>
                      )}
                      <div className="rounded-2xl bg-green-50 px-4 py-3 text-sm text-gray-600 dark:bg-green-900/20 dark:text-gray-300">
                        <span className="font-semibold text-gray-700 dark:text-gray-200">
                          答案：
                        </span>
                        <span className="font-bold text-green-700 dark:text-green-300">
                          {q.type === 'fill'
                            ? q.answer.split('|').join(' / ')
                            : q.answer || '（未填写）'}
                        </span>
                      </div>
                      {q.analysis && (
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
                    <div className="flex shrink-0 items-center gap-1">
                      <IconButton
                        label="编辑题目"
                        icon={Edit}
                        onClick={(e) => handleOpenEditQuestion(q, e)}
                      />
                      <IconButton
                        label="删除题目"
                        icon={Trash2}
                        onClick={(e) => handleDeleteSingleQuestion(q.id, e)}
                        className="hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
                      />
                    </div>
                  </div>
                </article>
              )}
            />
          </div>
        )}

        {!questionsLoading && totalPages > 0 && (
          <SurfaceCard
            className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between"
            padding="px-5 py-4"
          >
            <span className="text-sm text-gray-500 dark:text-gray-400">
              显示 {(page - 1) * pageSize + 1} 到 {Math.min(page * pageSize, total)} 条，共 {total}{' '}
              条
            </span>
            <div className="flex flex-wrap items-center gap-2">
              <ActionButton
                variant="secondary"
                size="sm"
                disabled={page === 1}
                onClick={() => handlePageChange(page - 1)}
              >
                上一页
              </ActionButton>
              <span className="px-3 text-sm font-bold text-gray-500 dark:text-gray-400">
                {page} / {totalPages}
              </span>
              <ActionButton
                variant="secondary"
                size="sm"
                disabled={page === totalPages}
                onClick={() => handlePageChange(page + 1)}
              >
                下一页
              </ActionButton>
            </div>
          </SurfaceCard>
        )}
      </DataTableShell>

      <DuplicateCheckDialog
        open={duplicateDialogOpen}
        onClose={() => setDuplicateDialogOpen(false)}
        onConfirmDedup={handleConfirmDedup}
        bankId={selectedBank.id}
        submitting={submitting}
      />

      <TrashDialog
        open={trashDialogOpen}
        onClose={() => setTrashDialogOpen(false)}
        bankId={selectedBank.id}
      />

      <ExamExportDialog
        open={examExportOpen}
        onClose={() => setExamExportOpen(false)}
        bankId={selectedBank.id}
        bankName={selectedBank.name}
        selectedQuestionIds={selectedIds}
      />

      <QuestionDetailSheet
        question={viewingQuestion}
        open={viewingQuestion !== null}
        onClose={() => setViewingQuestion(null)}
        onEdit={handleSheetEdit}
        onDelete={handleSheetDelete}
      />

      <ConfirmDialog
        open={deleteQuestionsDialogOpen}
        onClose={handleCloseDeleteQuestionsDialog}
        onConfirm={handleDeleteQuestions}
        title="删除题目"
        message={`确定要删除选中的 ${pendingDeleteCount} 道题目吗？题目将移入回收站，可随时恢复。`}
        confirmText="删除"
        type="danger"
        loading={submitting}
      />

      {editQuestionDialogOpen && editingQuestion && (
        <QuestionEditDialog
          open={editQuestionDialogOpen}
          onClose={() => setEditQuestionDialogOpen(false)}
          question={editingQuestion}
          onSave={handleSaveEditQuestion}
          knowledgePoints={knowledgePoints}
          initialKnowledgePointIds={kpIdsByQuestionId.get(editingQuestion.id) ?? []}
          onSaveKnowledgePoints={(kpIds) =>
            handleSaveQuestionKnowledgePoints(editingQuestion.id, kpIds)
          }
        />
      )}

      <Suspense fallback={null}>
        {knowledgeDialogOpen && (
          <KnowledgeManageDialog
            open={knowledgeDialogOpen}
            onClose={() => setKnowledgeDialogOpen(false)}
            banks={[selectedBank]}
            initialBankId={selectedBank.id}
            onChanged={() => {
              void refetchKnowledgePoints();
              void refetchKnowledgeLinks();
            }}
          />
        )}
      </Suspense>
    </div>
  );
};

export default QuestionListPanel;
