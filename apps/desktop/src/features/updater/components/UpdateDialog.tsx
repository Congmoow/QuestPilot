import { AlertCircle, ArrowUp, CheckCircle2, ExternalLink, Loader2, RefreshCw } from 'lucide-react';
import Dialog from '../../../components/Dialog';
import { ActionButton } from '../../../components/ui';
import type { UpdateCheckResult, UpdateDownloadProgress } from '../../../api';

type UpdateDialogProps = {
  open: boolean;
  onClose: () => void;
  updateInfo: UpdateCheckResult | null;
  installing: boolean;
  progress: UpdateDownloadProgress | null;
  installError: string | null;
  onStartUpdate: () => Promise<void> | void;
  onOpenReleasePage: () => Promise<void> | void;
};

function formatMb(bytes?: number | null): string | null {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes <= 0) return null;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatDate(raw?: string | null): string | null {
  if (!raw) return null;
  const d = new Date(raw);
  if (Number.isNaN(d.getTime())) return null;
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

export function UpdateDialog({
  open,
  onClose,
  updateInfo,
  installing,
  progress,
  installError,
  onStartUpdate,
  onOpenReleasePage,
}: UpdateDialogProps) {
  if (!updateInfo) return null;

  const sizeLabel = formatMb(updateInfo.assetSize);
  const dateLabel = formatDate(updateInfo.publishedAt);
  const downloadedLabel = formatMb(progress?.downloadedBytes);
  const totalLabel = formatMb(progress?.totalBytes ?? updateInfo.assetSize);
  const percent = progress?.percent ?? null;
  const isCompleted = progress?.stage === 'completed';

  return (
    <Dialog
      open={open}
      onClose={() => {
        if (!installing) onClose();
      }}
      title="发现可用更新"
      size="md"
    >
      <div className="space-y-4">
        {/* 版本对比头 */}
        <div className="flex items-center gap-3.5 rounded-2xl border border-emerald-200/80 bg-emerald-50/55 p-4 dark:border-emerald-900/50 dark:bg-emerald-950/25">
          <div className="inline-flex size-10 shrink-0 items-center justify-center rounded-full bg-emerald-500 text-white shadow-xs">
            <ArrowUp size={20} strokeWidth={2.5} />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-sm font-semibold text-gray-900 dark:text-gray-100">
                {updateInfo.releaseName || `QuestPilot v${updateInfo.latestVersion}`}
              </h3>
              <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-[11px] font-semibold tabular-nums text-emerald-700 dark:bg-emerald-900/60 dark:text-emerald-300">
                v{updateInfo.currentVersion} → v{updateInfo.latestVersion}
              </span>
            </div>
            <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">
              {[
                dateLabel ? `发布于 ${dateLabel}` : null,
                sizeLabel ? `安装包约 ${sizeLabel}` : null,
                updateInfo.assetName,
              ]
                .filter(Boolean)
                .join(' · ') || '官方 GitHub Release 更新包'}
            </p>
          </div>
        </div>

        {/* 更新说明 */}
        <div className="rounded-xl border border-gray-200/90 bg-gray-50/60 p-3.5 dark:border-[#2a2a2a] dark:bg-[#141414]">
          <p className="mb-1.5 text-xs font-semibold text-gray-700 dark:text-gray-300">更新内容</p>
          <div className="max-h-44 overflow-y-auto whitespace-pre-wrap text-xs leading-6 text-gray-600 dark:text-gray-300">
            {updateInfo.releaseNotes ||
              '本次版本包含功能升级与问题修复，点击下方按钮即可直接下载并启动升级安装程序，保留全部本地题库与刷题记录。'}
          </div>
        </div>

        {/* 实时下载与安装进度 */}
        {progress && (
          <div
            data-testid="update-progress-box"
            className="space-y-2 rounded-xl border border-gray-200/90 bg-white p-3.5 dark:border-[#2c2c2c] dark:bg-[#1a1a1a]"
          >
            <div className="flex items-center justify-between gap-2 text-xs">
              <span className="inline-flex items-center gap-1.5 font-medium text-gray-800 dark:text-gray-100">
                {isCompleted ? (
                  <CheckCircle2 size={14} className="text-emerald-500" />
                ) : (
                  <Loader2 size={14} className="animate-spin text-emerald-500" />
                )}
                {progress.message}
              </span>
              <span className="tabular-nums text-gray-500 dark:text-gray-400">
                {percent !== null ? `${percent}%` : ''}
                {downloadedLabel && totalLabel ? ` (${downloadedLabel} / ${totalLabel})` : ''}
              </span>
            </div>
            <div className="h-2 overflow-hidden rounded-full bg-gray-100 dark:bg-[#2a2a2a]">
              <div
                className="h-full rounded-full bg-emerald-500 transition-all duration-150"
                style={{ width: `${percent ?? (isCompleted ? 100 : 18)}%` }}
              />
            </div>
          </div>
        )}

        {/* 下载失败提示 */}
        {installError && (
          <div className="flex items-start gap-2 rounded-xl border border-red-200 bg-red-50/70 px-3.5 py-2.5 text-xs text-red-700 dark:border-red-900/50 dark:bg-red-950/30 dark:text-red-300">
            <AlertCircle size={14} className="mt-0.5 shrink-0" />
            <span className="leading-5">{installError}</span>
          </div>
        )}

        {/* 底部操作栏 */}
        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
          <button
            type="button"
            onClick={() => void onOpenReleasePage()}
            className="inline-flex items-center gap-1 text-xs font-medium text-gray-500 transition-colors hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
          >
            <ExternalLink size={12} />
            查看发布页
          </button>

          <div className="flex items-center gap-2.5">
            <ActionButton variant="secondary" size="sm" onClick={onClose} disabled={installing}>
              稍后更新
            </ActionButton>
            <ActionButton
              variant="success"
              size="sm"
              icon={installError ? RefreshCw : ArrowUp}
              onClick={() => void onStartUpdate()}
              loading={installing}
              disabled={installing}
            >
              {installing
                ? '正在更新...'
                : installError
                  ? '重试下载更新'
                  : updateInfo.canDirectInstall
                    ? '立即下载并更新'
                    : '前往下载安装包'}
            </ActionButton>
          </div>
        </div>
      </div>
    </Dialog>
  );
}

export default UpdateDialog;
