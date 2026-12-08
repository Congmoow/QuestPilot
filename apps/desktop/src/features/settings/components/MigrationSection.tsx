import { useState } from 'react';
import {
  ChevronDown,
  ChevronUp,
  Copy,
  HardDriveDownload,
  RefreshCw,
  ShieldCheck,
} from 'lucide-react';
import { toast } from 'sonner';
import { DuotoneDatabase } from '../../../components/MinimalIcons';
import {
  ActionButton,
  AlertBanner,
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
  StatusBadge,
  SurfaceCard,
} from '../../../components/ui';
import { useMigration } from '../hooks/useMigration';

const MigrationSection = ({ embedded = false }: { embedded?: boolean }) => {
  const [pendingReplacePath, setPendingReplacePath] = useState<string | null>(null);
  const [manualExpanded, setManualExpanded] = useState(embedded);

  const {
    migrationStatus,
    loadingMigrationStatus,
    replacingLegacyPath,
    migrationResult,
    migrationError,
    dbHealth,
    creatingSnapshot,
    snapshotResult,
    legacyCandidatesWithData,
    needsExplicitReset,
    loadMigrationStatus,
    handleCreateSnapshot,
    handleBackupAndReplace,
  } = useMigration();

  const isExpanded =
    manualExpanded || needsExplicitReset || Boolean(migrationResult) || Boolean(migrationError);

  const handleCopyBackupPath = async (backupPath: string) => {
    try {
      await navigator.clipboard.writeText(backupPath);
      toast.success('已复制备份路径');
    } catch {
      toast.error('复制失败，请手动选中复制');
    }
  };

  const statusBadge = needsExplicitReset ? (
    <StatusBadge variant="warning">检测到旧库冲突</StatusBadge>
  ) : migrationStatus ? (
    <StatusBadge variant="success">
      {migrationStatus.recommendedAction === 'auto_migrate' ? '自动迁移就绪' : '无旧库冲突'}
    </StatusBadge>
  ) : (
    <StatusBadge variant="muted">检测中</StatusBadge>
  );

  const body = (
    <>
      {embedded ? (
        <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
            {statusBadge}
            <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">
              用于从旧版 Electron 数据库迁移历史题库；当新旧库同时存在数据时，可先备份再显式替换。
            </p>
          </div>
          <ActionButton
            variant="secondary"
            size="sm"
            icon={RefreshCw}
            onClick={loadMigrationStatus}
            disabled={loadingMigrationStatus}
            loading={loadingMigrationStatus}
          >
            刷新状态
          </ActionButton>
        </div>
      ) : (
        <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start gap-3">
            <DuotoneDatabase
              size={22}
              className="mt-0.5 shrink-0 text-gray-600 dark:text-gray-400"
            />
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-base font-bold text-gray-900 dark:text-white">
                  Tauri 数据迁移
                </h2>
                {statusBadge}
              </div>
              <p className="mt-1 max-w-4xl text-xs leading-5 text-gray-500 dark:text-gray-400">
                用于从旧版 Electron 数据库迁移历史题库；当新旧库同时存在数据时，可先备份再显式替换。
              </p>
            </div>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <ActionButton
              variant="secondary"
              size="sm"
              icon={RefreshCw}
              onClick={loadMigrationStatus}
              disabled={loadingMigrationStatus}
              loading={loadingMigrationStatus}
            >
              刷新状态
            </ActionButton>
            {!needsExplicitReset && !migrationResult && !migrationError && (
              <ActionButton
                variant="ghost"
                size="sm"
                icon={isExpanded ? ChevronUp : ChevronDown}
                onClick={() => setManualExpanded((prev) => !prev)}
              >
                {isExpanded ? '收起' : '展开详情'}
              </ActionButton>
            )}
          </div>
        </div>
      )}

      {isExpanded && (
        <div className="mt-4 space-y-4">
          {/* 数据库健康状态与一键 WAL 快照备份 */}
          <div className="rounded-2xl border border-gray-200/80 bg-gray-50/70 p-4 dark:border-[#292929] dark:bg-[#1a1a1a]">
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
              <div className="min-w-0 space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <ShieldCheck size={16} className="shrink-0 text-gray-600 dark:text-gray-300" />
                  <span className="text-sm font-semibold text-gray-900 dark:text-gray-100">
                    数据库完整性与快照备份
                  </span>
                  {dbHealth && (
                    <StatusBadge variant={dbHealth.ok ? 'success' : 'danger'}>
                      {dbHealth.ok ? 'PRAGMA quick_check 通过' : '检测到完整性异常'}
                    </StatusBadge>
                  )}
                </div>
                <p className="text-xs text-gray-500 dark:text-gray-400">
                  使用 SQLite 在线 <code>VACUUM INTO</code> 在应用 <code>backups/</code>{' '}
                  目录生成自包含快照，无需关闭应用。
                </p>
              </div>
              <ActionButton
                variant="secondary"
                size="sm"
                icon={HardDriveDownload}
                loading={creatingSnapshot}
                disabled={creatingSnapshot || !migrationStatus?.targetPath}
                onClick={() => void handleCreateSnapshot()}
              >
                立即备份快照
              </ActionButton>
            </div>

            {snapshotResult && (
              <div className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-green-200/80 bg-green-50/70 px-3 py-2 text-xs text-green-900 dark:border-green-900/50 dark:bg-green-950/40 dark:text-green-200">
                <span className="break-all">已生成快照：{snapshotResult.path}</span>
                <button
                  type="button"
                  onClick={() => void handleCopyBackupPath(snapshotResult.path)}
                  className="inline-flex shrink-0 items-center gap-1 rounded-lg bg-green-100 px-2 py-1 font-semibold text-green-800 transition-colors hover:bg-green-200 dark:bg-green-900/50 dark:text-green-200"
                >
                  <Copy size={12} />
                  复制路径
                </button>
              </div>
            )}
          </div>

          {migrationError && (
            <AlertBanner type="danger" title="迁移状态异常">
              {migrationError}
            </AlertBanner>
          )}

          {migrationResult && (
            <AlertBanner type="success" title="已备份并使用旧库替换">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span>
                  当前数据库已替换；备份路径：{migrationResult.backupPath || '无旧库备份'}
                  。请重启应用确认数据。
                </span>
                {migrationResult.backupPath && (
                  <button
                    type="button"
                    onClick={() => handleCopyBackupPath(migrationResult.backupPath!)}
                    className="inline-flex shrink-0 items-center gap-1 rounded-lg bg-green-100 px-2.5 py-1 text-xs font-semibold text-green-800 transition-colors hover:bg-green-200 dark:bg-green-900/50 dark:text-green-200"
                  >
                    <Copy size={12} />
                    复制路径
                  </button>
                )}
              </div>
            </AlertBanner>
          )}

          {migrationStatus ? (
            <>
              {needsExplicitReset ? (
                <AlertBanner type="warning" title="检测到旧库数据">
                  当前 Tauri
                  数据库和旧数据库都包含用户数据，系统不会自动覆盖。请确认后选择一个旧库执行备份替换。
                </AlertBanner>
              ) : (
                <AlertBanner
                  type={migrationStatus.recommendedAction === 'auto_migrate' ? 'info' : 'success'}
                >
                  {migrationStatus.recommendedAction === 'auto_migrate'
                    ? '检测到旧库数据，当前目标库为空或缺失时会自动迁移。'
                    : '未检测到需要人工处置的旧库冲突。'}
                </AlertBanner>
              )}

              <div className="grid gap-3">
                {legacyCandidatesWithData.length === 0 ? (
                  <p className="text-xs text-gray-500 dark:text-gray-400">
                    暂无包含用户数据的旧数据库候选。
                  </p>
                ) : (
                  legacyCandidatesWithData.map((candidate) => {
                    const fileName = candidate.path.split(/[/\\]/).pop() || candidate.path;
                    const isReplacing = replacingLegacyPath === candidate.path;
                    return (
                      <div
                        key={candidate.path}
                        className="rounded-2xl border border-gray-100 bg-gray-50/70 p-4 dark:border-gray-700 dark:bg-gray-800/70"
                      >
                        <div className="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
                          <div className="min-w-0">
                            <p className="text-sm font-bold text-gray-900 dark:text-white">
                              {fileName}
                            </p>
                            <p
                              className="mt-1 truncate text-xs text-gray-500 dark:text-gray-400"
                              title={candidate.path}
                            >
                              {candidate.path}
                            </p>
                            {candidate.inspectError && (
                              <p className="mt-2 text-xs text-danger">{candidate.inspectError}</p>
                            )}
                          </div>
                          <AlertDialog
                            open={pendingReplacePath === candidate.path}
                            onOpenChange={(open) => !open && setPendingReplacePath(null)}
                          >
                            <AlertDialogTrigger asChild>
                              <ActionButton
                                variant="danger"
                                onClick={() => setPendingReplacePath(candidate.path)}
                                disabled={!needsExplicitReset || isReplacing}
                                loading={isReplacing}
                              >
                                备份并使用旧库替换
                              </ActionButton>
                            </AlertDialogTrigger>
                            <AlertDialogContent>
                              <AlertDialogHeader>
                                <AlertDialogTitle>危险操作确认</AlertDialogTitle>
                                <AlertDialogDescription>
                                  将先备份当前 Tauri 数据库，再替换为选中的旧库：
                                  <br />
                                  <code className="mt-2 block break-all rounded-lg bg-gray-100 px-2 py-1 text-xs dark:bg-gray-700">
                                    {candidate.path}
                                  </code>
                                  <br />
                                  替换后建议重启应用继续使用，请确认后再继续。
                                </AlertDialogDescription>
                              </AlertDialogHeader>
                              <AlertDialogFooter>
                                <AlertDialogCancel onClick={() => setPendingReplacePath(null)}>
                                  取消
                                </AlertDialogCancel>
                                <AlertDialogAction
                                  variant="danger"
                                  onClick={() => {
                                    setPendingReplacePath(null);
                                    handleBackupAndReplace(candidate.path);
                                  }}
                                >
                                  确认替换
                                </AlertDialogAction>
                              </AlertDialogFooter>
                            </AlertDialogContent>
                          </AlertDialog>
                        </div>
                      </div>
                    );
                  })
                )}
              </div>
            </>
          ) : (
            <AlertBanner type="info">正在读取旧库迁移状态...</AlertBanner>
          )}
        </div>
      )}
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default MigrationSection;
