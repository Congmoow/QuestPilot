import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { deleteSemanticModel, getSemanticModelStatus, setSemanticModelBackend } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import { startSemanticModelDownload } from '../semanticDownloadStore';

export function useSemanticModel() {
  const qc = useQueryClient();

  const { data: status, isLoading } = useQuery({
    queryKey: queryKeys.semantic.modelStatus(),
    queryFn: getSemanticModelStatus,
  });

  const switchMutation = useMutation({
    mutationFn: (backend: 'ngram' | 'bge-small-zh-v1.5') => setSemanticModelBackend(backend),
    onSuccess: (next) => {
      qc.setQueryData(queryKeys.semantic.modelStatus(), next);
      toast.success(
        next.activeBackend === 'bge-small-zh-v1.5'
          ? '已切换为本地 BGE-Small-ZH 512 维语义模型（下次查重/检索自动增量重建索引）'
          : '已切换回轻量哈希 n-gram 引擎并释放模型内存',
      );
    },
    onError: (err) => {
      toast.error(err instanceof Error ? err.message : '切换语义检索引擎失败');
    },
  });

  const deleteMutation = useMutation({
    mutationFn: deleteSemanticModel,
    onSuccess: (next) => {
      qc.setQueryData(queryKeys.semantic.modelStatus(), next);
      toast.success('已删除本地语义模型并释放磁盘空间');
    },
    onError: (err) => {
      toast.error(err instanceof Error ? err.message : '删除本地语义模型失败');
    },
  });

  const startDownload = () => {
    void startSemanticModelDownload(qc, status?.expectedSizeBytes);
  };

  return {
    status,
    isLoading,
    switching: switchMutation.isPending,
    deleting: deleteMutation.isPending,
    switchBackend: (backend: 'ngram' | 'bge-small-zh-v1.5') => switchMutation.mutate(backend),
    deleteModel: () => deleteMutation.mutate(),
    startDownload,
  };
}
