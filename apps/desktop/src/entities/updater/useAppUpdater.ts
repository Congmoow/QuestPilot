import { useCallback, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api, { type UpdateCheckResult, type UpdateDownloadProgress } from '../../api';
import { queryKeys } from '../../api/queryKeys';
import { translateAppError } from '../../shared/i18n/locale';

const SIX_HOURS_MS = 6 * 60 * 60 * 1000;

export function useAppUpdater() {
  const qc = useQueryClient();
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<UpdateDownloadProgress | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  const { data: updateInfo = null, isFetching: checking } = useQuery<UpdateCheckResult | null>({
    queryKey: queryKeys.app.updateCheck(),
    queryFn: async () => {
      try {
        return await api.updater.checkUpdate();
      } catch {
        // 启动静默检查遇到离线或 GitHub 限流时不打扰用户
        return null;
      }
    },
    staleTime: SIX_HOURS_MS,
    gcTime: SIX_HOURS_MS,
    retry: false,
    refetchOnWindowFocus: false,
  });

  const checkForUpdate = useCallback(
    async (options?: { silent?: boolean }): Promise<UpdateCheckResult | null> => {
      try {
        const result = await api.updater.checkUpdate();
        qc.setQueryData(queryKeys.app.updateCheck(), result);
        if (!options?.silent) {
          if (result.hasUpdate) {
            toast.success(`发现新版本 v${result.latestVersion}`);
          } else {
            toast.info(`当前已是最新版本（v${result.currentVersion}）`);
          }
        }
        return result;
      } catch (err) {
        if (!options?.silent) {
          toast.error(translateAppError(err, '检查更新失败，请检查网络连接'));
        }
        return null;
      }
    },
    [qc],
  );

  const startUpdate = useCallback(async () => {
    if (!updateInfo || !updateInfo.hasUpdate || installing) return;
    if (!updateInfo.canDirectInstall || !updateInfo.assetUrl || !updateInfo.assetName) {
      try {
        await api.updater.openReleasePage(updateInfo.htmlUrl);
      } catch (err) {
        toast.error(translateAppError(err, '打开发布页面失败'));
      }
      return;
    }

    setInstalling(true);
    setInstallError(null);
    setProgress({
      stage: 'downloading',
      downloadedBytes: 0,
      totalBytes: updateInfo.assetSize ?? null,
      percent: 0,
      message: '正在连接下载服务器...',
    });

    try {
      const outcome = await api.updater.downloadAndInstall(
        updateInfo.assetUrl,
        updateInfo.assetName,
        updateInfo.latestVersion,
        (next) => {
          setProgress(next);
        },
      );
      toast.success(outcome.message || '安装程序已启动');
    } catch (err) {
      const msg = translateAppError(err, '下载或启动安装程序失败');
      setInstallError(msg);
      toast.error(msg);
    } finally {
      setInstalling(false);
    }
  }, [installing, updateInfo]);

  const openReleasePage = useCallback(async () => {
    const url = updateInfo?.htmlUrl || 'https://github.com/Congmoow/QuestPilot/releases';
    try {
      await api.updater.openReleasePage(url);
    } catch (err) {
      toast.error(translateAppError(err, '打开发布页面失败'));
    }
  }, [updateInfo?.htmlUrl]);

  const clearInstallState = useCallback(() => {
    if (installing) return;
    setInstallError(null);
    setProgress(null);
  }, [installing]);

  return {
    updateInfo,
    hasUpdate: Boolean(updateInfo?.hasUpdate),
    checking,
    installing,
    progress,
    installError,
    checkForUpdate,
    startUpdate,
    openReleasePage,
    clearInstallState,
  };
}
