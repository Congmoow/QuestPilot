import { Channel } from '@tauri-apps/api/core';
import { commands, events, type DbChangedBatch } from '@questpilot/bindings';
import { getDesktopRuntime } from '../../lib/desktopRuntime';
import { DashboardStatsSchema, safeValidate } from '../schemas';
import type {
  ChangeEvent,
  DailyActivityPoint,
  DashboardStats,
  DbHealthStatus,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
  McpServerStatus,
  OperationLog,
  PtaProblemSetSummary,
  SemanticModelDownloadEvent,
  SemanticModelStatus,
  SnapshotResult,
  SuccessResult,
  UpdateCheckResult,
  UpdateDownloadProgress,
  UpdateInstallResult,
  WebCollectorEvent,
  WebCollectorExtractPayload,
  WebCollectorNavAction,
  WebCollectorStatus,
} from '../types';

export const getDashboardStats = async (): Promise<DashboardStats> => {
  const raw = await commands.statsGetDashboard();
  return safeValidate(DashboardStatsSchema, raw, 'getDashboardStats');
};

export const getOperationLogs = async (limit = 10): Promise<OperationLog[]> => {
  return commands.statsGetOperationLogs(limit);
};

export const getTypeDistribution = async (
  bankId: number | null = null,
): Promise<Array<{ type: string; count: number }>> => {
  return commands.statsGetTypeDistribution(bankId);
};

export const getActivityHeatmap = async (days = 90): Promise<DailyActivityPoint[]> => {
  return commands.statsGetActivityHeatmap(days);
};

export const getDbHealthStatus = async (): Promise<DbHealthStatus> => {
  return commands.dbHealthStatus();
};

export const listDbChangesSince = async (
  sinceSeq: number,
  limit?: number | null,
): Promise<ChangeEvent[]> => {
  return commands.dbListChangesSince(sinceSeq, limit ?? null);
};

export const subscribeDbChanges = async (
  onBatch: (batch: DbChangedBatch) => void,
  sinceSeq?: number | null,
): Promise<Channel<DbChangedBatch>> => {
  const channel = new Channel<DbChangedBatch>();
  channel.onmessage = onBatch;
  await commands.dbSubscribeChanges(sinceSeq ?? null, channel);
  return channel;
};

export const listenDbChangedEvent = async (
  handler: (batch: DbChangedBatch) => void,
): Promise<() => void> => {
  return events.dbChangedEvent.listen((event) => handler(event.payload));
};

export const createDbSnapshot = async (targetPath: string): Promise<SnapshotResult> => {
  return commands.dbCreateSnapshot(targetPath);
};

export const getLegacyDatabaseStatus = async (): Promise<LegacyDatabaseStatus> => {
  return commands.migrationGetLegacyStatus();
};

export const getRuntimeName = (): 'tauri' => getDesktopRuntime();

export const backupAndReplaceFromLegacy = async (
  legacyPath: string,
): Promise<LegacyDatabaseReplaceResult> => {
  return commands.migrationBackupAndReplaceFromLegacy(legacyPath, 'BACKUP_AND_REPLACE');
};

export const getSemanticModelStatus = async (): Promise<SemanticModelStatus> => {
  return commands.semanticModelGetStatus();
};

export const downloadSemanticModel = async (
  source: 'huggingface' | 'hf-mirror' | null,
  onEvent?: (event: SemanticModelDownloadEvent) => void,
): Promise<SemanticModelStatus> => {
  const channel = new Channel<SemanticModelDownloadEvent>();
  channel.onmessage = (event) => {
    onEvent?.(event);
  };
  return commands.semanticModelDownload(source, channel);
};

export const abortSemanticModelDownload = async (): Promise<boolean> => {
  return commands.semanticModelAbortDownload();
};

export const setSemanticModelBackend = async (
  backend: 'ngram' | 'bge-small-zh-v1.5',
): Promise<SemanticModelStatus> => {
  return commands.semanticModelSetBackend(backend);
};

export const deleteSemanticModel = async (): Promise<SemanticModelStatus> => {
  return commands.semanticModelDelete();
};

export const getMcpStatus = async (): Promise<McpServerStatus> => {
  return commands.mcpGetStatus();
};

export const startMcpServer = async (port?: number | null): Promise<McpServerStatus> => {
  return commands.mcpStart(port ?? null);
};

export const stopMcpServer = async (): Promise<McpServerStatus> => {
  return commands.mcpStop();
};

export const rotateMcpToken = async (): Promise<McpServerStatus> => {
  return commands.mcpRotateToken();
};

export const checkAppUpdate = async (): Promise<UpdateCheckResult> => {
  return commands.appCheckUpdate();
};

export const downloadAndInstallAppUpdate = async (
  assetUrl: string,
  assetName: string,
  version: string,
  onProgress?: (progress: UpdateDownloadProgress) => void,
): Promise<UpdateInstallResult> => {
  const channel = new Channel<UpdateDownloadProgress>();
  channel.onmessage = (progress) => {
    onProgress?.(progress);
  };
  return commands.appDownloadAndInstallUpdate(assetUrl, assetName, version, channel);
};

export const openAppReleasePage = async (url: string): Promise<void> => {
  await commands.appOpenReleasePage(url);
};

export const openWebCollector = async (url?: string | null): Promise<WebCollectorStatus> => {
  return commands.webCollectorOpen(url ?? null);
};

export const navigateWebCollector = async (url: string): Promise<WebCollectorStatus> => {
  return commands.webCollectorNavigate(url);
};

export const runWebCollectorNavAction = async (
  action: WebCollectorNavAction,
): Promise<WebCollectorStatus> => {
  return commands.webCollectorNavAction(action);
};

export const extractWebCollector = async (): Promise<WebCollectorExtractPayload> => {
  return commands.webCollectorExtract();
};

export const listWebCollectorPtaProblemSets = async (): Promise<PtaProblemSetSummary[]> => {
  return commands.webCollectorListPtaProblemSets();
};

export const clearWebCollectorSession = async (): Promise<SuccessResult> => {
  return commands.webCollectorClearSession();
};

export const closeWebCollector = async (): Promise<SuccessResult> => {
  return commands.webCollectorClose();
};

export const subscribeWebCollectorEvent = async (
  handler: (event: WebCollectorEvent) => void,
): Promise<() => void> => {
  return events.webCollectorEvent.listen((event) => handler(event.payload));
};
