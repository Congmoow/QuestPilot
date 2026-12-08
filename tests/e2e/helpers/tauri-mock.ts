import type { Page } from '@playwright/test';

export interface TauriInvocation {
  command: string;
  args: Record<string, unknown>;
}

/**
 * 默认 Tauri command 返回值 —— 覆盖应用启动所需的全部命令。
 * 每个测试可通过 overrides 参数覆盖特定命令的返回。
 */
const DEFAULT_HANDLERS: Record<string, unknown> = {
  question_bank_get_all: [],
  question_get_by_bank_id: { data: [], total: 0, page: 1, pageSize: 20, totalPages: 0 },
  question_list_trash: [],
  question_restore: 0,
  db_health_status: {
    ok: true,
    integrityMessages: ['ok'],
    migratedFromV1: false,
    backupPath: null,
  },
  db_create_snapshot: {
    success: true,
    path: 'D:\\release-smoke\\backups\\snapshot-mock.db',
  },
  stats_get_dashboard: {
    totalQuestions: 0,
    todayQuestions: 0,
    weekQuestions: 0,
    typeDistribution: [],
  },
  stats_get_operation_logs: [],
  stats_get_type_distribution: [],
  practice_get_all_stats: [],
  settings_get_api_config: {
    apiKey: '',
    apiKeyPreview: '',
    hasApiKey: false,
    apiUrl: 'https://api.openai.com/v1',
    modelId: 'gpt-4o',
    provider: 'openai',
  },
  settings_get_theme: 'system',
  settings_get_locale: 'zh-CN',
  settings_get_wrong_book_threshold: 3,
  prompt_get_all: [],
  chat_history_get_all: [],
  draft_load: null,
  'plugin:window|is_maximized': false,
  'plugin:window|minimize': null,
  'plugin:window|toggle_maximize': null,
  'plugin:window|maximize': null,
  'plugin:window|unmaximize': null,
  'plugin:window|close': null,
  'plugin:event|listen': 1,
  'plugin:event|unlisten': null,
  wrong_book_get_counts_by_bank: [],
  wrong_book_get_items: { data: [], total: 0, page: 1, pageSize: 20, totalPages: 0 },
};

const SMOKE_HANDLERS: Record<string, unknown> = {
  migration_get_legacy_status: {
    targetPath: 'D:\\release-smoke\\questpilot.db',
    targetExists: true,
    targetHasUserData: false,
    candidates: [],
    recommendedAction: 'none',
  },
};

/**
 * 向页面注入 Tauri IPC mock，拦截所有 invoke 调用。
 * Tauri v2 在 webview 中注入 window.__TAURI_INTERNALS__；
 * 在普通浏览器（vite preview）中不存在，需要手动注入。
 */
export async function injectTauriMock(
  page: Page,
  overrides: Record<string, unknown> = {},
): Promise<void> {
  const handlers = { ...DEFAULT_HANDLERS, ...overrides };

  await page.addInitScript((mockHandlers: Record<string, unknown>) => {
    // Tauri v2 invoke 通过 window.__TAURI_INTERNALS__.invoke 调度
    // 此 mock 使 invoke 直接从本地 Map 返回数据，不经过 IPC
    (window as unknown as Record<string, unknown>)['__TAURI_INTERNALS__'] = {
      invoke: (cmd: string) => Promise.resolve(mockHandlers[cmd] ?? null),
      transformCallback: () => 1,
      unregisterCallback: () => {},
      metadata: {
        currentWindow: { label: 'main' },
        currentWebview: { windowLabel: 'main', label: 'main' },
      },
    };
  }, handlers);
}

/**
 * 发布 smoke 专用 harness：在普通浏览器里模拟 Tauri invoke，
 * 同时记录命令调用，便于断言真实页面是否触发了发布闸门关心的 IPC。
 */
export async function injectTauriSmokeHarness(
  page: Page,
  overrides: Record<string, unknown> = {},
): Promise<void> {
  const handlers = { ...DEFAULT_HANDLERS, ...SMOKE_HANDLERS, ...overrides };

  await page.addInitScript((mockHandlers: Record<string, unknown>) => {
    const calls: TauriInvocation[] = [];
    const smokeState = {
      calls,
      maximized: Boolean(mockHandlers['plugin:window|is_maximized']),
    };

    const browserWindow = window as unknown as Record<string, unknown>;
    browserWindow['__TAURI_RELEASE_SMOKE__'] = smokeState;
    browserWindow['__TAURI_INTERNALS__'] = {
      invoke: (cmd: string, args: Record<string, unknown> = {}) => {
        calls.push({ command: cmd, args });

        if (cmd === 'plugin:window|toggle_maximize') {
          smokeState.maximized = !smokeState.maximized;
          return Promise.resolve(null);
        }

        if (cmd === 'plugin:window|maximize') {
          smokeState.maximized = true;
          return Promise.resolve(null);
        }

        if (cmd === 'plugin:window|unmaximize') {
          smokeState.maximized = false;
          return Promise.resolve(null);
        }

        if (cmd === 'plugin:window|is_maximized') {
          return Promise.resolve(smokeState.maximized);
        }

        return Promise.resolve(mockHandlers[cmd] ?? null);
      },
      transformCallback: () => 1,
      unregisterCallback: () => {},
      metadata: {
        currentWindow: { label: 'main' },
        currentWebview: { windowLabel: 'main', label: 'main' },
      },
    };
  }, handlers);
}

export async function readTauriInvocations(
  page: Page,
  command?: string,
): Promise<TauriInvocation[]> {
  return page.evaluate((commandName) => {
    const smokeState = (window as unknown as Record<string, { calls?: TauriInvocation[] }>)[
      '__TAURI_RELEASE_SMOKE__'
    ];
    const calls = smokeState?.calls ?? [];
    return commandName ? calls.filter((call) => call.command === commandName) : calls;
  }, command);
}
