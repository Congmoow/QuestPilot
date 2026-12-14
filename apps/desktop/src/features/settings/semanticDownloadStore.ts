import { useSyncExternalStore } from 'react';
import type { QueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import {
  abortSemanticModelDownload,
  downloadSemanticModel,
  type SemanticModelDownloadEvent,
  type SemanticModelStatus,
} from '../../api';
import { queryKeys } from '../../api/queryKeys';

export type SemanticDownloadSource = 'huggingface' | 'hf-mirror';

export interface SemanticDownloadProgress {
  file: string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  phase: string;
}

export interface SemanticDownloadSnapshot {
  downloading: boolean;
  source: SemanticDownloadSource;
  progress: SemanticDownloadProgress | null;
}

const DEFAULT_EXPECTED_BYTES = 96_267_549;

let snapshot: SemanticDownloadSnapshot = {
  downloading: false,
  source: 'hf-mirror',
  progress: null,
};

let activeDownloadPromise: Promise<SemanticModelStatus | null> | null = null;
const listeners = new Set<() => void>();

function emitChange() {
  for (const listener of listeners) {
    listener();
  }
}

function setSnapshot(updater: (prev: SemanticDownloadSnapshot) => SemanticDownloadSnapshot) {
  snapshot = updater(snapshot);
  emitChange();
}

export function subscribeSemanticDownload(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getSemanticDownloadSnapshot(): SemanticDownloadSnapshot {
  return snapshot;
}

export function setSemanticDownloadSource(source: SemanticDownloadSource): void {
  if (snapshot.source === source) return;
  setSnapshot((prev) => ({ ...prev, source }));
}

/**
 * 启动应用级后台语义模型下载任务。
 * 任务与下载进度挂载在模块单例上，关闭设置弹窗、切换标签页或跳转其他路由均不会中断下载，
 * 重新回到设置页可立即看到实时进度；下载完成后全局弹出提示并刷新模型状态缓存。
 */
export function startSemanticModelDownload(
  queryClient: QueryClient,
  expectedSizeBytes?: number,
): Promise<SemanticModelStatus | null> {
  if (activeDownloadPromise) {
    return activeDownloadPromise;
  }

  const chosenSource = snapshot.source;
  const totalBytes = expectedSizeBytes ?? DEFAULT_EXPECTED_BYTES;

  setSnapshot((prev) => ({
    ...prev,
    downloading: true,
    progress: {
      file: 'config.json',
      downloadedBytes: 0,
      totalBytes,
      percent: 0,
      phase: 'downloading',
    },
  }));

  const run = (async (): Promise<SemanticModelStatus | null> => {
    try {
      const next = await downloadSemanticModel(
        chosenSource,
        (event: SemanticModelDownloadEvent) => {
          if (event.type === 'progress') {
            setSnapshot((prev) => ({
              ...prev,
              downloading: true,
              progress: {
                file: event.file,
                downloadedBytes: event.downloadedBytes,
                totalBytes: event.totalBytes,
                percent: event.percent,
                phase: event.phase,
              },
            }));
          } else if (event.type === 'completed') {
            queryClient.setQueryData(queryKeys.semantic.modelStatus(), event.status);
          }
        },
      );
      queryClient.setQueryData(queryKeys.semantic.modelStatus(), next);
      if (next.downloaded && next.activeBackend === 'bge-small-zh-v1.5') {
        toast.success('BGE-Small-ZH 本地语义模型下载校验完成并已启用');
      } else {
        toast.info('已取消模型下载');
      }
      return next;
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '下载本地语义模型失败');
      return null;
    } finally {
      activeDownloadPromise = null;
      setSnapshot((prev) => ({
        ...prev,
        downloading: false,
        progress: null,
      }));
    }
  })();

  activeDownloadPromise = run;
  return run;
}

export async function cancelSemanticModelDownload(): Promise<void> {
  try {
    await abortSemanticModelDownload();
  } catch {
    // ignore cancel errors
  }
}

export function useSemanticModelDownload(): SemanticDownloadSnapshot {
  return useSyncExternalStore(
    subscribeSemanticDownload,
    getSemanticDownloadSnapshot,
    getSemanticDownloadSnapshot,
  );
}
