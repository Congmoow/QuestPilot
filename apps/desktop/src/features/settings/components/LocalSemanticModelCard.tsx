import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { CheckCircle2, Cpu, Download, HardDrive, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import {
  abortSemanticModelDownload,
  deleteSemanticModel,
  downloadSemanticModel,
  getSemanticModelStatus,
  setSemanticModelBackend,
  type SemanticModelDownloadEvent,
} from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import ConfirmDialog from '../../../components/ConfirmDialog';
import { ActionButton, SelectInput } from '../../../components/ui';

function formatMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function LocalSemanticModelCard() {
  const qc = useQueryClient();
  const [downloadSource, setDownloadSource] = useState<'huggingface' | 'hf-mirror'>('hf-mirror');
  const [downloading, setDownloading] = useState(false);
  const [progress, setProgress] = useState<{
    file: string;
    downloadedBytes: number;
    totalBytes: number;
    percent: number;
    phase: string;
  } | null>(null);
  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);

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

  const handleDownload = async () => {
    setDownloading(true);
    setProgress({
      file: 'config.json',
      downloadedBytes: 0,
      totalBytes: status?.expectedSizeBytes ?? 96_267_549,
      percent: 0,
      phase: 'downloading',
    });
    try {
      const next = await downloadSemanticModel(
        downloadSource,
        (event: SemanticModelDownloadEvent) => {
          if (event.type === 'progress') {
            setProgress({
              file: event.file,
              downloadedBytes: event.downloadedBytes,
              totalBytes: event.totalBytes,
              percent: event.percent,
              phase: event.phase,
            });
          } else if (event.type === 'completed') {
            qc.setQueryData(queryKeys.semantic.modelStatus(), event.status);
          }
        },
      );
      qc.setQueryData(queryKeys.semantic.modelStatus(), next);
      if (next.downloaded && next.activeBackend === 'bge-small-zh-v1.5') {
        toast.success('BGE-Small-ZH 本地语义模型下载校验完成并已启用');
      } else {
        toast.info('已取消模型下载');
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '下载本地语义模型失败');
    } finally {
      setDownloading(false);
      setProgress(null);
    }
  };

  const handleAbort = async () => {
    try {
      await abortSemanticModelDownload();
    } catch {
      // ignore cancel errors
    }
  };

  const isBgeActive = status?.activeBackend === 'bge-small-zh-v1.5';
  const downloaded = status?.downloaded ?? false;
  const expectedLabel = formatMb(status?.expectedSizeBytes ?? 96_267_549);

  return (
    <div
      data-testid="local-semantic-model-card"
      className="mt-6 border-t border-gray-200/80 pt-5 dark:border-[#292929]"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <Cpu className="size-4 text-gray-700 dark:text-gray-300" />
            <h3 className="text-sm font-semibold text-gray-900 dark:text-gray-100">
              本地语义检索模型（按需下载 · 纯 Rust 离线推理）
            </h3>
            <span
              data-testid="semantic-backend-badge"
              className={
                isBgeActive
                  ? 'rounded-full bg-emerald-100 px-2 py-0.5 text-[11px] font-semibold text-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300'
                  : 'rounded-full bg-gray-100 px-2 py-0.5 text-[11px] font-medium text-gray-600 dark:bg-[#242424] dark:text-gray-400'
              }
            >
              {isBgeActive ? '当前：BGE-Small-ZH (512 维)' : '当前：轻量哈希 n-gram (256 维)'}
            </span>
          </div>
          <p className="max-w-2xl text-xs leading-5 text-gray-500 dark:text-gray-400">
            不内置进安装包。按需下载{' '}
            <code className="rounded bg-gray-100 px-1 py-0.5 text-[11px] dark:bg-[#242424]">
              BAAI/bge-small-zh-v1.5
            </code>{' '}
            （约 {expectedLabel}，带 SHA-256
            校验）后，中文同义改写、公式与中英混合题的语义召回率提升 2–3 倍，并自动配合 AI
            模糊查重过滤易混淆难负样本。
          </p>
        </div>
      </div>

      <div className="mt-3.5 rounded-xl border border-gray-200/80 bg-gray-50/70 p-4 dark:border-[#292929] dark:bg-[#121212]">
        {downloading && progress ? (
          <div className="space-y-2.5" data-testid="semantic-download-progress">
            <div className="flex items-center justify-between gap-2 text-xs">
              <span className="font-medium text-gray-700 dark:text-gray-200">
                {progress.phase === 'loading'
                  ? '正在校验并加载模型到内存…'
                  : progress.phase === 'verifying'
                    ? `正在校验 SHA-256：${progress.file}`
                    : `正在下载 ${progress.file}（${formatMb(progress.downloadedBytes)} / ${formatMb(progress.totalBytes)}）`}
              </span>
              <span className="tabular-nums font-semibold text-gray-800 dark:text-gray-100">
                {progress.percent}%
              </span>
            </div>
            <div className="h-2 w-full overflow-hidden rounded-full bg-gray-200 dark:bg-[#262626]">
              <div
                className="h-full rounded-full bg-emerald-500 transition-[width] duration-200"
                style={{ width: `${Math.max(4, progress.percent)}%` }}
              />
            </div>
            <div className="flex justify-end">
              <ActionButton
                size="sm"
                variant="secondary"
                icon={X}
                onClick={() => void handleAbort()}
              >
                取消下载
              </ActionButton>
            </div>
          </div>
        ) : downloaded ? (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-xs text-gray-600 dark:text-gray-300">
              <CheckCircle2 className="size-4 shrink-0 text-emerald-500" />
              <span>
                已缓存本地权重（
                <strong className="tabular-nums">{formatMb(status?.diskSizeBytes ?? 0)}</strong>
                ），支持完全离线推理与两阶段混合查重。
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <ActionButton
                size="sm"
                variant={isBgeActive ? 'secondary' : 'primary'}
                loading={switchMutation.isPending}
                onClick={() => switchMutation.mutate(isBgeActive ? 'ngram' : 'bge-small-zh-v1.5')}
              >
                {isBgeActive ? '切回轻量 n-gram（省内存）' : '启用 BGE-Small-ZH 模型'}
              </ActionButton>
              <ActionButton
                size="sm"
                variant="secondary"
                icon={Trash2}
                loading={deleteMutation.isPending}
                onClick={() => setConfirmDeleteOpen(true)}
              >
                删除权重
              </ActionButton>
            </div>
          </div>
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5 text-xs text-gray-600 dark:text-gray-400">
              <HardDrive className="size-4 shrink-0 text-gray-400" />
              <span>下载源：</span>
              <div className="w-44">
                <SelectInput
                  value={downloadSource}
                  onChange={(e) => setDownloadSource(e.target.value as 'huggingface' | 'hf-mirror')}
                  aria-label="语义模型下载源"
                >
                  <option value="hf-mirror">HF-Mirror 国内镜像</option>
                  <option value="huggingface">HuggingFace 官方源</option>
                </SelectInput>
              </div>
            </div>
            <ActionButton
              size="sm"
              icon={Download}
              disabled={isLoading || downloading}
              onClick={() => void handleDownload()}
            >
              按需下载并启用（{expectedLabel}）
            </ActionButton>
          </div>
        )}
      </div>

      <ConfirmDialog
        open={confirmDeleteOpen}
        onClose={() => setConfirmDeleteOpen(false)}
        onConfirm={() => {
          setConfirmDeleteOpen(false);
          deleteMutation.mutate();
        }}
        title="删除本地语义模型"
        message="删除后将释放约 92 MB 磁盘空间，并自动切回零体积轻量哈希 n-gram 检索引擎，题库数据不受影响。"
        confirmText="确认删除"
        type="warning"
      />
    </div>
  );
}

export default LocalSemanticModelCard;
