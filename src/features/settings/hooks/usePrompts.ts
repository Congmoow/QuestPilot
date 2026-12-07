import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import type { Prompt } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const usePrompts = () => {
  const qc = useQueryClient();
  const [editingPrompt, setEditingPrompt] = useState<Prompt | null>(null);
  const [promptName, setPromptName] = useState('');
  const [promptContent, setPromptContent] = useState('');
  const [showPromptForm, setShowPromptForm] = useState(false);
  const [deletePromptDialogOpen, setDeletePromptDialogOpen] = useState(false);
  const [deletingPrompt, setDeletingPrompt] = useState<Prompt | null>(null);

  const {
    data: prompts = [],
    isLoading,
    isError,
    refetch,
  } = useQuery({
    queryKey: queryKeys.prompts.all(),
    queryFn: () => api.prompt.getAll(),
  });

  const invalidatePrompts = () => qc.invalidateQueries({ queryKey: queryKeys.prompts.all() });

  const { mutateAsync: createMutation, isPending: creating } = useMutation({
    mutationFn: (data: { name: string; content: string }) => api.prompt.create(data),
    onSuccess: invalidatePrompts,
  });

  const { mutateAsync: updateMutation, isPending: updating } = useMutation({
    mutationFn: ({ id, data }: { id: number; data: { name: string; content: string } }) =>
      api.prompt.update(id, data),
    onSuccess: invalidatePrompts,
  });

  const { mutateAsync: deleteMutation, isPending: deletingPromptLoading } = useMutation({
    mutationFn: (id: number) => api.prompt.delete(id),
    onSuccess: invalidatePrompts,
  });

  const savingPrompt = creating || updating;

  const resetPromptForm = () => {
    setEditingPrompt(null);
    setPromptName('');
    setPromptContent('');
    setShowPromptForm(false);
  };

  const handleSavePrompt = async () => {
    if (!promptName.trim() || !promptContent.trim()) return;
    try {
      if (editingPrompt) {
        await updateMutation({
          id: editingPrompt.id,
          data: { name: promptName.trim(), content: promptContent.trim() },
        });
        toast.success('Prompt 已更新');
      } else {
        await createMutation({ name: promptName.trim(), content: promptContent.trim() });
        toast.success('Prompt 已创建');
      }
      resetPromptForm();
    } catch (error) {
      console.error('保存 Prompt 失败:', error);
      toast.error(errorMessage(error, '保存 Prompt 失败'));
    }
  };

  const handleEditPrompt = (prompt: Prompt) => {
    setEditingPrompt(prompt);
    setPromptName(prompt.name);
    setPromptContent(prompt.content);
    setShowPromptForm(true);
  };

  const handleOpenDeletePromptDialog = (prompt: Prompt) => {
    setDeletingPrompt(prompt);
    setDeletePromptDialogOpen(true);
  };

  const handleCloseDeletePromptDialog = () => {
    setDeletePromptDialogOpen(false);
    setDeletingPrompt(null);
  };

  const handleDeletePrompt = async () => {
    if (!deletingPrompt) return;
    try {
      await deleteMutation(deletingPrompt.id);
      if (editingPrompt?.id === deletingPrompt.id) {
        resetPromptForm();
      }
      handleCloseDeletePromptDialog();
      toast.success('Prompt 已删除');
    } catch (error) {
      toast.error(errorMessage(error, '删除 Prompt 失败'));
      throw error;
    }
  };

  return {
    prompts,
    isLoading,
    isError,
    refetch,
    editingPrompt,
    promptName,
    setPromptName,
    promptContent,
    setPromptContent,
    showPromptForm,
    setShowPromptForm,
    savingPrompt,
    deletePromptDialogOpen,
    deletingPrompt,
    deletingPromptLoading,
    resetPromptForm,
    handleSavePrompt,
    handleEditPrompt,
    handleOpenDeletePromptDialog,
    handleCloseDeletePromptDialog,
    handleDeletePrompt,
  };
};
