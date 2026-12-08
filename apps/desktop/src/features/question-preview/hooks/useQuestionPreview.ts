import { useCallback, useState, type ChangeEvent, type MouseEvent } from 'react';
import { useNavigate, useSearch } from '@tanstack/react-router';
import { toast } from 'sonner';
import { exportQuestionBank } from '../../../api';
import type {
  CreateQuestionBankInput,
  CreateQuestionInput,
  Question,
  QuestionBank,
  QuestionType,
} from '../../../api';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import {
  DEFAULT_QUESTION_PAGE_SIZE,
  useQuestionMutations,
  useQuestionsPageQuery,
} from '../../../entities/questions/useQuestions';
import { parseUtcDate } from '../../dashboard/hooks/useDashboard';

type TypeFilterValue = QuestionType | 'all';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const useQuestionPreview = () => {
  const searchParams = useSearch({ from: '/question-preview' });
  const navigate = useNavigate({ from: '/question-preview' });

  const {
    banks,
    loading: banksLoading,
    error: banksError,
    addBank,
    editBank,
    removeBank,
    fetchBanks,
  } = useQuestionBanks();

  const selectedBankId = searchParams.bankId ?? null;
  const page = searchParams.page ?? 1;
  const filterType: QuestionType | null = searchParams.type ?? null;
  const searchKeyword = searchParams.q ?? '';

  const [searchInput, setSearchInput] = useState(searchKeyword);
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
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

  const {
    questions,
    total,
    pageSize,
    totalPages,
    loading: questionsLoading,
    error: questionsError,
  } = useQuestionsPageQuery({
    bankId: selectedBankId,
    page,
    pageSize: DEFAULT_QUESTION_PAGE_SIZE,
    keyword: searchKeyword,
    filterType,
  });

  const { removeQuestions, editQuestion } = useQuestionMutations(selectedBankId);

  const clearSelection = useCallback(() => setSelectedIds([]), []);

  const handleSelectAll = (e: ChangeEvent<HTMLInputElement>) => {
    if (e.target.checked) {
      setSelectedIds(questions.map((q) => q.id));
    } else {
      clearSelection();
    }
  };

  const handleSelectOne = (id: number) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((sid) => sid !== id) : [...prev, id],
    );
  };

  const handleEnterBank = (bank: QuestionBank) => {
    setSearchInput('');
    clearSelection();
    void navigate({
      search: { bankId: bank.id, page: 1 },
      replace: true,
    });
  };

  const handleBackToList = () => {
    setSearchInput('');
    clearSelection();
    void navigate({
      search: {},
      replace: true,
    });
  };

  const handleSearch = useCallback(() => {
    if (selectedBankId === null) return;
    clearSelection();
    const trimmed = searchInput.trim();
    void navigate({
      search: (prev) => ({
        ...prev,
        bankId: selectedBankId,
        page: 1,
        q: trimmed || undefined,
      }),
      replace: true,
    });
  }, [selectedBankId, searchInput, clearSelection, navigate]);

  const handleClearSearch = useCallback(() => {
    setSearchInput('');
    clearSelection();
    if (selectedBankId !== null) {
      void navigate({
        search: (prev) => ({
          ...prev,
          bankId: selectedBankId,
          page: 1,
          q: undefined,
        }),
        replace: true,
      });
    }
  }, [selectedBankId, clearSelection, navigate]);

  const handleTypeFilter = useCallback(
    (type: TypeFilterValue) => {
      clearSelection();
      void navigate({
        search: (prev) => ({
          ...prev,
          page: 1,
          type: type === 'all' ? undefined : type,
        }),
        replace: true,
      });
    },
    [clearSelection, navigate],
  );

  const handlePageChange = useCallback(
    (newPage: number) => {
      if (selectedBankId === null || newPage < 1 || newPage > totalPages) return;
      clearSelection();
      void navigate({
        search: (prev) => ({
          ...prev,
          page: newPage,
        }),
        replace: true,
      });
    },
    [selectedBankId, totalPages, clearSelection, navigate],
  );

  const pendingDeleteIds = deletingSingleId !== null ? [deletingSingleId] : selectedIds;

  const handleDeleteQuestions = async () => {
    if (pendingDeleteIds.length === 0) return;
    setSubmitting(true);
    try {
      await removeQuestions(pendingDeleteIds);
      if (questions.length === pendingDeleteIds.length && page > 1) {
        void navigate({
          search: (prev) => ({ ...prev, page: page - 1 }),
          replace: true,
        });
      }
      setSelectedIds((prev) => prev.filter((id) => !pendingDeleteIds.includes(id)));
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
    formatDate,
    duplicateDialogOpen,
    setDuplicateDialogOpen,
    handleConfirmDedup,
  };
};

export type QuestionPreviewState = ReturnType<typeof useQuestionPreview>;
