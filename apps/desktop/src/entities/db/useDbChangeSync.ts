import { useEffect } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { listenDbChangedEvent, type DbChangedBatch } from '../../api';
import { queryKeys } from '../../api/queryKeys';

const TABLE_TO_QUERY_PREFIXES: Record<string, ReadonlyArray<readonly unknown[]>> = {
  banks: [
    queryKeys.questionBanks.all(),
    queryKeys.dashboard.all(),
    queryKeys.wrongBook.all(),
    queryKeys.review.all(),
    queryKeys.knowledge.all(),
  ],
  questions: [
    queryKeys.questions.all(),
    queryKeys.questionBanks.all(),
    queryKeys.dashboard.all(),
    queryKeys.wrongBook.all(),
    queryKeys.review.all(),
  ],
  practice_sessions: [queryKeys.dashboard.all()],
  review_states: [queryKeys.wrongBook.all(), queryKeys.dashboard.all(), queryKeys.review.all()],
  knowledge_points: [queryKeys.knowledge.all(), queryKeys.dashboard.all()],
  mastery_states: [queryKeys.knowledge.all(), queryKeys.dashboard.all()],
  ai_prompts: [queryKeys.prompts.all()],
  chat_threads: [queryKeys.chatHistory.all()],
  settings: [queryKeys.settings.all()],
};

/**
 * 将 SQLite `change_log` 表名集合映射为去重后的 TanStack Query 失效键前缀。
 */
export function queryKeyPrefixesForTables(
  tables: Iterable<string>,
): ReadonlyArray<readonly unknown[]> {
  const seen = new Set<string>();
  const result: Array<readonly unknown[]> = [];

  for (const table of tables) {
    const prefixes = TABLE_TO_QUERY_PREFIXES[table];
    if (!prefixes) continue;
    for (const prefix of prefixes) {
      const key = prefix.map((part) => String(part ?? '')).join(':');
      if (!seen.has(key)) {
        seen.add(key);
        result.push(prefix);
      }
    }
  }

  return result;
}

/**
 * 判断变更批次是否因 `change_log` 裁剪水位推进而需要全量失效缓存。
 */
export function requiresFullRefresh(batch: DbChangedBatch): boolean {
  return Boolean(batch.fullRefresh);
}

/**
 * 应用根级实时变更流桥接：监听 Rust 端事务提交后推送的 `DbChangedEvent`，
 * 将 50ms 窗口内的变更合并去重并精准失效受影响的 TanStack Query 缓存。
 */
export function useDbChangeSync(): void {
  const queryClient = useQueryClient();

  useEffect(() => {
    if (
      typeof window === 'undefined' ||
      !('__TAURI_INTERNALS__' in window) ||
      !(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__
    ) {
      return;
    }

    let disposed = false;
    let unlisten: (() => void) | null = null;
    let flushTimer: ReturnType<typeof setTimeout> | null = null;
    let pendingFullRefresh = false;
    const pendingTables = new Set<string>();

    const flush = () => {
      flushTimer = null;
      if (pendingFullRefresh) {
        pendingFullRefresh = false;
        pendingTables.clear();
        void queryClient.invalidateQueries();
        return;
      }
      if (pendingTables.size === 0) return;
      const prefixes = queryKeyPrefixesForTables(pendingTables);
      pendingTables.clear();
      for (const queryKey of prefixes) {
        void queryClient.invalidateQueries({ queryKey });
      }
    };

    const handleBatch = (batch: DbChangedBatch) => {
      if (disposed) return;
      if (requiresFullRefresh(batch)) {
        pendingFullRefresh = true;
      } else {
        for (const event of batch.events) {
          pendingTables.add(event.tableName);
        }
      }
      if (!flushTimer && (pendingFullRefresh || pendingTables.size > 0)) {
        flushTimer = setTimeout(flush, 50);
      }
    };

    void listenDbChangedEvent(handleBatch)
      .then((dispose) => {
        if (disposed) {
          dispose();
        } else {
          unlisten = dispose;
        }
      })
      .catch(() => {
        // 非 Tauri 运行时或 mock 未实现事件监听时静默降级为显式 mutation 失效
      });

    return () => {
      disposed = true;
      if (flushTimer) clearTimeout(flushTimer);
      unlisten?.();
    };
  }, [queryClient]);
}
