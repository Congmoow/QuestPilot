import { describe, expect, it } from 'vitest';
import {
  BROWSER_DEV_STORAGE_KEY,
  createBrowserDevBridge,
} from '../../../src/lib/browserDevRuntime';

function createMemoryStorage() {
  const store = new Map<string, string>();
  return {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value);
    },
    removeItem: (key: string) => {
      store.delete(key);
    },
  };
}

describe('browserDevRuntime', () => {
  it('在浏览器预览中衔接已发生的变更与新消息，重置后明确通知全量刷新', async () => {
    const bridge = createBrowserDevBridge(createMemoryStorage());
    const start = bridge.getState().changeSeq;
    await bridge.invoke('question_bank_create', { data: { name: '订阅前' } });
    const received: unknown[] = [];
    await bridge.invoke('db_subscribe_changes', {
      sinceSeq: start,
      onChange: { onmessage: (batch: unknown) => received.push(batch) },
    });
    await bridge.invoke('question_bank_create', { data: { name: '订阅后' } });
    expect(received).toMatchObject([
      { latestSeq: start + 1, events: [{ tableName: 'banks' }] },
      { latestSeq: start + 2, events: [{ tableName: 'banks' }] },
    ]);
    expect(
      await bridge.invoke('db_list_changes_since', { sinceSeq: start, limit: 1 }),
    ).toMatchObject([{ seq: start + 1, tableName: 'banks' }]);
    bridge.reset();
    expect(received[received.length - 1]).toMatchObject({
      latestSeq: start,
      events: [],
      fullRefresh: true,
    });
  });

  it('恢复预览数据时已失去旧会话日志，订阅者应收到刷新通知而非空增量', async () => {
    const storage = createMemoryStorage();
    const first = createBrowserDevBridge(storage);
    const cursor = first.getState().changeSeq;
    await first.invoke('question_bank_create', { data: { name: '已有题库' } });
    const next = createBrowserDevBridge(storage);
    const received: unknown[] = [];
    const id = next.transformCallback((event) => received.push(event));
    await next.invoke('db_subscribe_changes', {
      sinceSeq: cursor,
      onChange: { toJSON: () => `__CHANNEL__:${id}` },
    });
    expect(received).toEqual([
      { index: 0, message: { latestSeq: cursor + 1, events: [], fullRefresh: true } },
    ]);
    next.unregisterCallback(id);
    await next.invoke('question_bank_create', { data: { name: '新题库' } });
    expect(received).toHaveLength(1);
  });

  it('预置示例题库、题目、统计和热力图并支持持久化 CRUD', async () => {
    const storage = createMemoryStorage();
    const bridge = createBrowserDevBridge(storage);

    const banks = (await bridge.invoke('question_bank_get_all')) as Array<{
      id: number;
      name: string;
      questionCount: number;
    }>;
    expect(banks.length).toBeGreaterThanOrEqual(2);
    expect(banks[0].questionCount).toBeGreaterThan(0);

    const createdBank = (await bridge.invoke('question_bank_create', {
      data: { name: '浏览器新建测试库', description: '验证持久化写入' },
    })) as { id: number; name: string };
    expect(createdBank.name).toBe('浏览器新建测试库');

    const createdQ = (await bridge.invoke('question_create', {
      bankId: createdBank.id,
      data: {
        type: 'boolean',
        content: '浏览器预览模式支持直接新建题目。',
        answer: '正确',
        analysis: '数据持久化到 localStorage。',
      },
    })) as { id: number; content: string };

    // 新建实例从同一 storage 恢复，验证持久化生效
    const reloaded = createBrowserDevBridge(storage);
    const page = (await reloaded.invoke('question_get_by_bank_id', {
      bankId: createdBank.id,
      page: 1,
      pageSize: 20,
      questionType: null,
    })) as { data: Array<{ id: number }>; total: number };
    expect(page.total).toBe(1);
    expect(page.data[0].id).toBe(createdQ.id);

    // 软删除与回收站恢复
    await reloaded.invoke('question_delete', { ids: [createdQ.id] });
    const trash = (await reloaded.invoke('question_list_trash', {
      bankId: createdBank.id,
    })) as Array<{ id: number }>;
    expect(trash.map((item) => item.id)).toContain(createdQ.id);

    const restoredCount = (await reloaded.invoke('question_restore', {
      ids: [createdQ.id],
    })) as number;
    expect(restoredCount).toBe(1);
    expect(storage.getItem(BROWSER_DEV_STORAGE_KEY)).toBeTruthy();
  });

  it('支持练习记录、错题本联动、事件广播与重置示例数据', async () => {
    const storage = createMemoryStorage();
    const bridge = createBrowserDevBridge(storage);

    const receivedEvents: unknown[] = [];
    const callbackId = bridge.transformCallback((payload) => {
      receivedEvents.push(payload);
    });
    const eventId = (await bridge.invoke('plugin:event|listen', {
      event: 'db-changed-event',
      handler: callbackId,
    })) as number;

    await bridge.invoke('wrong_book_update_from_practice', {
      results: [{ questionId: 101, bankId: 1, isCorrect: false }],
      threshold: 2,
    });
    expect(receivedEvents.length).toBeGreaterThan(0);

    const wrongItems = (await bridge.invoke('wrong_book_get_items', {
      bankId: 1,
      page: 1,
      pageSize: 20,
    })) as { data: Array<{ questionId: number }> };
    expect(wrongItems.data.some((item) => item.questionId === 101)).toBe(true);

    // 取消监听与重置示例数据
    bridge.unregisterEventListener('db-changed-event', eventId);
    await bridge.invoke('plugin:event|unlisten', { event: 'db-changed-event', eventId });

    await bridge.invoke('settings_set_theme', { theme: 'dark' });
    expect(await bridge.invoke('settings_get_theme')).toBe('dark');

    bridge.reset();
    expect(await bridge.invoke('settings_get_theme')).toBe('system');
  });

  it('支持实时排版预览生成 HTML 与 Typst 源码', async () => {
    const bridge = createBrowserDevBridge(createMemoryStorage());
    const preview = (await bridge.invoke('typeset_preview_bank', {
      options: {
        bankId: 1,
        title: '期中模拟卷',
        subtitle: '浏览器预览',
        template: 'a4Standard',
        answerMode: 'inlineRedAnalysis',
        showSealingLine: true,
        format: 'pdf',
        questionIds: null,
      },
    })) as { htmlDocument: string; typstSource: string; questionCount: number };

    expect(preview.questionCount).toBeGreaterThan(0);
    expect(preview.htmlDocument).toContain('期中模拟卷');
    expect(preview.typstSource).toContain('期中模拟卷');
  });

  it('支持本地题目图片保存模拟与学习通网页采集模拟流', async () => {
    const bridge = createBrowserDevBridge(createMemoryStorage());
    const saved = (await bridge.invoke('media_save_image_base64', {
      base64Data:
        'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==',
    })) as { filename: string; uri: string; mimeType: string };
    expect(saved.uri).toMatch(/^qp-media:\/\/[a-f0-9]{64}\.png$/);
    expect(saved.mimeType).toBe('image/png');

    const opened = (await bridge.invoke('web_collector_open', {
      url: 'https://i.chaoxing.com',
    })) as { open: boolean; detectedSite: string };
    expect(opened.open).toBe(true);
    expect(opened.detectedSite).toBe('chaoxing');

    const extracted = (await bridge.invoke('web_collector_extract', {})) as {
      strategy: string;
      questions: Array<{ content: string }>;
      localizedImageCount: number;
    };
    expect(extracted.strategy).toBe('chaoxing_v2');
    expect(extracted.questions.length).toBeGreaterThanOrEqual(2);
    expect(extracted.questions[0].content).toContain('qp-media://');
    expect(extracted.localizedImageCount).toBe(1);

    const ptaOpened = (await bridge.invoke('web_collector_open', {
      url: 'https://pintia.cn/problem-sets/dashboard',
    })) as { open: boolean; detectedSite: string };
    expect(ptaOpened.open).toBe(true);
    expect(ptaOpened.detectedSite).toBe('pta');

    const ptaSets = (await bridge.invoke('web_collector_list_pta_problem_sets')) as Array<{
      id: string;
      name: string;
    }>;
    expect(ptaSets.length).toBeGreaterThanOrEqual(1);
    expect(ptaSets[0].id).toMatch(/^\d+$/);
  });
});
