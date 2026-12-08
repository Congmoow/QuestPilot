import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import api from '../../../api';
import type {
  LegacyDatabaseCandidate,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
} from '../../../api';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const useMigration = () => {
  const [migrationStatus, setMigrationStatus] = useState<LegacyDatabaseStatus | null>(null);
  const [loadingMigrationStatus, setLoadingMigrationStatus] = useState(true);
  const [replacingLegacyPath, setReplacingLegacyPath] = useState<string | null>(null);
  const [migrationResult, setMigrationResult] = useState<LegacyDatabaseReplaceResult | null>(null);
  const [migrationError, setMigrationError] = useState('');

  const loadMigrationStatus = useCallback(async () => {
    setLoadingMigrationStatus(true);
    setMigrationError('');
    try {
      const status = await api.migration.getLegacyStatus();
      setMigrationStatus(status);
    } catch (error) {
      setMigrationError(errorMessage(error, '读取旧库迁移状态失败'));
    } finally {
      setLoadingMigrationStatus(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    void api.migration
      .getLegacyStatus()
      .then((status) => {
        if (!cancelled) setMigrationStatus(status);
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
    legacyCandidatesWithData,
    needsExplicitReset,
    loadMigrationStatus,
    handleBackupAndReplace,
  };
};
