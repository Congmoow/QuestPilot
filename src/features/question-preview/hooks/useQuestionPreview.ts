import { useCallback, useEffect, useState, type ChangeEvent, type MouseEvent } from 'react';
import { useSearchParams } from 'react-router-dom';
import { toast } from 'sonner';
import { exportQuestionBank } from '../../../api';
import type {
  CreateQuestionBankInput,
  CreateQuestionInput,
  Question,
  QuestionBank,
  QuestionType,
} from '../../../api';
import { useQuestionBanks } from '../../../contexts/QuestionBankContext';
import { useQuestions } from '../../../contexts/QuestionContext';
import { parseUtcDate } from '../../dashboard/hooks/useDashboard';

type QuestionLoadOptions = { page?: number; type?: QuestionType | null };
type TypeFilterValue = QuestionType | 'all';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const useQuestionPreview = () => {
  const {
    banks,
    loading: banksLoading,
    error: banksError,
    addBank,
    editBank,
    removeBank,
    fetchBanks,
  } = useQuestionBanks();
  const {
    questions,
    total,
    page,
    pageSize,
    totalPages,
    loading: questionsLoading,
    error: questionsError,
    searchKeyword,
    filterType,
    selectedIds,
    fetchQuestions,
    search,
    setPage,
    setSearchKeyword,
    setFilterType,
    setSelectedIds,
    clearSelection,
    selectAll,
    reset: resetQuestions,
    removeQuestions,
    editQuestion,
  } = useQuestions();

  const [searchParams, setSearchParams] = useSearchParams();
  const bankIdFromUrl = searchParams.get('bankId');

  const [selectedBankId, setSelectedBankId] = useState<number | null>(null);
  const [searchInput, setSearchInput] = useState('');
  const [createDialogOpen, setCreateDialogOpen] = useState(false);
  const [editDialogOpen, setEditDialogOpen] = useState(false);
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
  const [editingBank, setEditingBank] = useState<QuestionBank | null>(null);
  const [deletingBank, setDeletingBank] = useState<QuestionBank | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [deleteQuestionsDialogOpen, setDeleteQuestionsDialogOpen] = useState(false);
  const [deletingSingleId, setDeletingSingleId] = useState<number | null>(null);
  const [editQuestionDialogOpen, setEditQuestionDialogOpen] = useState(false);
  const [editingQuestion, setEditingQuestion] = useState<Question | null>(null);
  const [exporting, setExporting] = useState(false);
  const [duplicateDialogOpen, setDuplicateDialogOpen] = useState(false);

  const selectedBank = selectedBankId ? (banks.find((b) => b.id === selectedBankId) ?? null) : null;

  const loadQuestions = useCallback(
    async (bankId: number, options: QuestionLoadOptions = {}) => {
      await fetchQuestions(bankId, {
        page: options.page || 1,
        type: options.type !== undefined ? options.type : filterType,
      });
    },
    [fetchQuestions, filterType],
  );

  // 仅当选中的题库 ID 真正变化时重载第 1 页，避免 banks 列表刷新导致跳回第 1 页
  useEffect(() => {
    if (selectedBankId !== null) {
      void loadQuestions(selectedBankId, { page: 1 });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedBankId]);

  useEffect(() => {
    if (!bankIdFromUrl || !banks.length) return;
    const id = parseInt(bankIdFromUrl, 10);
    if (banks.some((b) => b.id === id)) {
      setSelectedBankId((prev) => (prev === id ? prev : id));
    }
  }, [bankIdFromUrl, banks]);

  useEffect(() => {
    if (selectedBankId !== null) {
      clearSelection();
      void loadQuestions(selectedBankId, { page: 1, type: filterType });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filterType]);

  const handleSelectAll = (e: ChangeEvent<HTMLInputElement>) => {
    if (e.target.checked) {
      selectAll();
    } else {
      clearSelection();
    }
  };

  const handleSelectOne = (id: number) => {
    setSelectedIds(
      selectedIds.includes(id) ? selectedIds.filter((sid) => sid !== id) : [...selectedIds, id],
    );
  };

  const handleEnterBank = (bank: QuestionBank) => {
    setSelectedBankId(bank.id);
    setSearchParams({ bankId: String(bank.id) }, { replace: true });
    setSearchInput('');
    setSearchKeyword('');
    setFilterType(null);
    clearSelection();
  };

  const handleBackToList = () => {
    setSelectedBankId(null);
    setSearchParams({}, { replace: true });
    resetQuestions();
    setSearchInput('');
  };

  const handleSearch = useCallback(() => {
    if (selectedBankId === null) return;
    clearSelection();
    if (searchInput.trim()) {
      void search(selectedBankId, searchInput.trim(), { page: 1, type: filterType });
    } else {
      setSearchKeyword('');
      void loadQuestions(selectedBankId, { page: 1 });
    }
  }, [
    selectedBankId,
    searchInput,
    filterType,
    search,
    setSearchKeyword,
    loadQuestions,
    clearSelection,
  ]);

  const handleClearSearch = useCallback(() => {
    setSearchInput('');
    setSearchKeyword('');
    clearSelection();
    if (selectedBankId !== null) {
      void loadQuestions(selectedBankId, { page: 1 });
    }
  }, [selectedBankId, setSearchKeyword, loadQuestions, clearSelection]);

  const handleTypeFilter = useCallback(
    (type: TypeFilterValue) => {
      setFilterType(type === 'all' ? null : type);
    },
    [setFilterType],
  );

  const handlePageChange = useCallback(
    (newPage: number) => {
      if (selectedBankId === null || newPage < 1 || newPage > totalPages) return;
      clearSelection();
      setPage(newPage);
      if (searchKeyword) {
        void search(selectedBankId, searchKeyword, { page: newPage, type: filterType });
      } else {
        void loadQuestions(selectedBankId, { page: newPage });
      }
    },
    [
      selectedBankId,
      totalPages,
      setPage,
      searchKeyword,
      search,
      filterType,
      loadQuestions,
      clearSelection,
    ],
  );

  const pendingDeleteIds = deletingSingleId !== null ? [deletingSingleId] : selectedIds;

  const handleDeleteQuestions = async () => {
    if (pendingDeleteIds.length === 0) return;
    setSubmitting(true);
    try {
      await removeQuestions(pendingDeleteIds);
      toast.success(`已删除 ${pendingDeleteIds.length} 道题目`);
      setDeleteQuestionsDialogOpen(false);
      setDeletingSingleId(null);
      void fetchBanks();
    } catch (error) {
      toast.error(errorMessage(error, '删除题目失败'));
      throw error;
    } finally {
      setSubmitting(false);
    }
  };

  const handleOpenEditQuestion = (question: Question, e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    setEditingQuestion(question);
    setEditQuestionDialogOpen(true);
  };

  const handleDeleteSingleQuestion = (id: number, e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    setDeletingSingleId(id);
    setDeleteQuestionsDialogOpen(true);
  };

  const handleCloseDeleteQuestionsDialog = () => {
    setDeleteQuestionsDialogOpen(false);
    setDeletingSingleId(null);
  };

  const handleCreateBank = async (data: CreateQuestionBankInput) => {
    setSubmitting(true);
    try {
      await addBank(data);
      toast.success('题库创建成功');
      setCreateDialogOpen(false);
    } finally {
      setSubmitting(false);
    }
  };

  const handleOpenEditDialog = (bank: QuestionBank, e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    setEditingBank(bank);
    setEditDialogOpen(true);
  };

  const handleEditBank = async (data: CreateQuestionBankInput) => {
    if (!editingBank) return;
    setSubmitting(true);
    try {
      await editBank(editingBank.id, data);
      toast.success('题库信息已更新');
      setEditDialogOpen(false);
      setEditingBank(null);
    } finally {
      setSubmitting(false);
    }
  };

  const handleOpenDeleteDialog = (bank: QuestionBank, e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    setDeletingBank(bank);
    setDeleteDialogOpen(true);
  };

  const handleDeleteBank = async () => {
    if (!deletingBank) return;
    setSubmitting(true);
    try {
      await removeBank(deletingBank.id);
      toast.success(`已删除题库「${deletingBank.name}」`);
      setDeleteDialogOpen(false);
      setDeletingBank(null);
    } catch (error) {
      toast.error(errorMessage(error, '删除题库失败'));
      throw error;
    } finally {
      setSubmitting(false);
    }
  };

  const handleConfirmDedup = async (idsToDelete: number[]) => {
    if (idsToDelete.length === 0) return;
    setSubmitting(true);
    try {
      await removeQuestions(idsToDelete);
      void fetchBanks();
      toast.success(`去重完成，已清理 ${idsToDelete.length} 道重复题目`);
    } catch (error) {
      toast.error(errorMessage(error, '去重失败'));
      throw error;
    } finally {
      setSubmitting(false);
    }
  };

  const handleExportBank = async () => {
    if (!selectedBank) return;
    setExporting(true);
    try {
      const result = await exportQuestionBank(selectedBank.id);
      if (result.success) {
        const countPart = result.count !== undefined ? `（共 ${result.count} 题）` : '';
        toast.success(`题库导出成功${countPart}`);
      } else if (!result.canceled) {
        toast.error('导出失败，请重试');
      }
    } catch (error) {
      console.error('导出失败:', error);
      toast.error(errorMessage(error, '导出失败'));
    } finally {
      setExporting(false);
    }
  };

  const handleSaveEditQuestion = async (data: Partial<CreateQuestionInput>) => {
    if (!editingQuestion || selectedBankId === null) return;
    await editQuestion(editingQuestion.id, data);
    toast.success('题目已更新');
    setEditQuestionDialogOpen(false);
    setEditingQuestion(null);
  };

  const formatDate = (dateStr: string) => {
    const d = parseUtcDate(dateStr);
    return d ? d.toLocaleDateString('zh-CN') : '';
  };

  return {
    banks,
    banksLoading,
    banksError,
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
    pendingDeleteCount: pendingDeleteIds.length,
    selectedBank,
    searchInput,
    setSearchInput,
    createDialogOpen,
    setCreateDialogOpen,
    editDialogOpen,
    setEditDialogOpen,
    deleteDialogOpen,
    setDeleteDialogOpen,
    editingBank,
    deletingBank,
    submitting,
    deleteQuestionsDialogOpen,
    setDeleteQuestionsDialogOpen,
    handleCloseDeleteQuestionsDialog,
    editQuestionDialogOpen,
    setEditQuestionDialogOpen,
    editingQuestion,
    exporting,
    handleSelectAll,
    handleSelectOne,
    handleEnterBank,
    handleBackToList,
    handleSearch,
    handleClearSearch,
    handleTypeFilter,
    handlePageChange,
    handleDeleteQuestions,
    handleOpenEditQuestion,
    handleDeleteSingleQuestion,
    handleCreateBank,
    handleOpenEditDialog,
    handleEditBank,
    handleOpenDeleteDialog,
    handleDeleteBank,
    handleExportBank,
    handleSaveEditQuestion,
    clearSelection,
    loadQuestions,
    formatDate,
    duplicateDialogOpen,
    setDuplicateDialogOpen,
    handleConfirmDedup,
  };
};

export type QuestionPreviewState = ReturnType<typeof useQuestionPreview>;
