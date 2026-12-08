import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import api from '../../../api';
import type {
  DbHealthStatus,
  LegacyDatabaseCandidate,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
  SnapshotResult,
} from '../../../api';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

const buildSnapshotPath = (dbTargetPath: string): string => {
  const sep = dbTargetPath.includes('\\') ? '\\' : '/';
  const lastSlash = Math.max(dbTargetPath.lastIndexOf('\\'), dbTargetPath.lastIndexOf('/'));
  const baseDir = lastSlash > 0 ? dbTargetPath.slice(0, lastSlash) : dbTargetPath;
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, '0');
  const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
  return `${baseDir}${sep}backups${sep}snapshot-${stamp}.db`;
};

export const useMigration = () => {
  const [migrationStatus, setMigrationStatus] = useState<LegacyDatabaseStatus | null>(null);
  const [loadingMigrationStatus, setLoadingMigrationStatus] = useState(true);
  const [replacingLegacyPath, setReplacingLegacyPath] = useState<string | null>(null);
  const [migrationResult, setMigrationResult] = useState<LegacyDatabaseReplaceResult | null>(null);
  const [migrationError, setMigrationError] = useState('');
  const [dbHealth, setDbHealth] = useState<DbHealthStatus | null>(null);
  const [creatingSnapshot, setCreatingSnapshot] = useState(false);
  const [snapshotResult, setSnapshotResult] = useState<SnapshotResult | null>(null);

  const loadMigrationStatus = useCallback(async () => {
    setLoadingMigrationStatus(true);
    setMigrationError('');
    try {
      const [status, health] = await Promise.all([
        api.migration.getLegacyStatus(),
        api.db.healthStatus().catch(() => null),
      ]);
      setMigrationStatus(status);
      if (health) setDbHealth(health);
    } catch (error) {
      setMigrationError(errorMessage(error, '读取旧库迁移状态失败'));
    } finally {
      setLoadingMigrationStatus(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    void Promise.all([api.migration.getLegacyStatus(), api.db.healthStatus().catch(() => null)])
      .then(([status, health]) => {
        if (!cancelled) {
          setMigrationStatus(status);
          if (health) setDbHealth(health);
        }
      })
      .catch((error) => {
        if (!cancelled) setMigrationError(errorMessage(error, '读取旧库迁移状态失败'));
      })
      .finally(() => {
        if (!cancelled) setLoadingMigrationStatus(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const handleCreateSnapshot = async () => {
    const targetDb = migrationStatus?.targetPath;
    if (!targetDb) {
      toast.error('未获取到数据库目录路径，请先刷新状态');
      return;
    }
    setCreatingSnapshot(true);
    setSnapshotResult(null);
    try {
      const targetPath = buildSnapshotPath(targetDb);
      const result = await api.db.createSnapshot(targetPath);
      setSnapshotResult(result);
      toast.success('已创建一致的 WAL 数据库快照备份');
    } catch (error) {
      const msg = errorMessage(error, '创建数据库快照失败');
      toast.error(msg);
    } finally {
      setCreatingSnapshot(false);
    }
  };

  const handleBackupAndReplace = async (legacyPath: string) => {
    setReplacingLegacyPath(legacyPath);
    setMigrationError('');
    setMigrationResult(null);
    try {
      const result = await api.migration.backupAndReplaceFromLegacy(legacyPath);
      setMigrationResult(result);
      toast.success('已完成备份并使用旧库替换，建议重启应用确认数据');
      await loadMigrationStatus();
    } catch (error) {
      const msg = errorMessage(error, '备份并替换旧库失败');
      setMigrationError(msg);
      toast.error(msg);
    } finally {
      setReplacingLegacyPath(null);
    }
  };

  const legacyCandidatesWithData: LegacyDatabaseCandidate[] = (
    migrationStatus?.candidates || []
  ).filter((c: LegacyDatabaseCandidate) => c.hasUserData);
  const needsExplicitReset = migrationStatus?.recommendedAction === 'requires_explicit_reset';

  return {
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
  };
};
