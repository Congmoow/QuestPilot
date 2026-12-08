import { beforeEach, describe, expect, it, vi } from 'vitest';

const invokeMock = vi.fn();
const listenMock = vi.fn();

class MockChannel<T = unknown> {
  onmessage: ((message: T) => void) | null = null;
}

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
  Channel: MockChannel,
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: listenMock,
}));

describe('tauri-specta 驱动的 API 门面', () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listenMock.mockReset();
  });

  it('创建题库时通过生成绑定调用 question_bank_create', async () => {
    const { createQuestionBank } = await import('../../../src/api');
    const mockBank = {
      id: 1,
      name: '题库',
      description: null,
      createdAt: '2024-01-01T00:00:00Z',
      updatedAt: '2024-01-01T00:00:00Z',
      questionCount: 0,
    };
    invokeMock.mockResolvedValueOnce(mockBank);

    await expect(createQuestionBank({ name: '题库' })).resolves.toEqual(mockBank);

    expect(invokeMock).toHaveBeenCalledWith(
      'question_bank_create',
      { data: { name: '题库' } },
      undefined,
    );
  });

  it('创建题目时从 payload 中拆出 bankId', async () => {
    const { createQuestion } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({ id: 10, bankId: 2 });

    await createQuestion({
      bankId: 2,
      type: 'single',
      content: '题干',
      answer: 'A',
      options: [{ id: 'A', text: '选项' }],
    });

    expect(invokeMock).toHaveBeenCalledWith(
      'question_create',
      {
        bankId: 2,
        data: {
          type: 'single',
          content: '题干',
          answer: 'A',
          options: [{ id: 'A', text: '选项' }],
        },
      },
      undefined,
    );
  });

  it('CSV 文件选择结果保持前端契约', async () => {
    const { selectCsvFile } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce('D:\\data\\questions.csv');

    await expect(selectCsvFile()).resolves.toEqual({
      success: true,
      canceled: false,
      filePath: 'D:\\data\\questions.csv',
    });
  });

  it('CSV 解析直接返回类型化解析结果', async () => {
    const { parseCsvFile } = await import('../../../src/api');
    const parseResult = {
      valid: [{ type: 'boolean', content: '题干', answer: '正确' }],
      errors: [],
      totalRows: 1,
    };
    invokeMock.mockResolvedValueOnce(parseResult);

    await expect(parseCsvFile('D:\\data\\questions.csv')).resolves.toEqual(parseResult);

    expect(invokeMock).toHaveBeenCalledWith(
      'csv_parse_file',
      { filePath: 'D:\\data\\questions.csv' },
      undefined,
    );
  });

  it('保存 API 配置时只传递配置字段', async () => {
    const { setApiConfig } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({ success: true });

    await setApiConfig({
      apiKey: 'sk-test',
      apiUrl: 'https://api.example.com',
      modelId: 'model-a',
      provider: 'custom',
    });

    expect(invokeMock).toHaveBeenCalledWith(
      'settings_set_api_config',
      {
        config: {
          apiKey: 'sk-test',
          apiUrl: 'https://api.example.com',
          modelId: 'model-a',
          provider: 'custom',
        },
      },
      undefined,
    );
  });

  it('读取 API 配置时保留脱敏预览字段', async () => {
    const { getApiConfig } = await import('../../../src/api');
    const config = {
      apiKey: '',
      apiKeyPreview: 'sk-...abcd',
      hasApiKey: true,
      apiUrl: 'https://api.example.com',
      modelId: 'model-a',
      provider: 'custom',
    };
    invokeMock.mockResolvedValueOnce(config);

    await expect(getApiConfig()).resolves.toEqual(config);

    expect(invokeMock).toHaveBeenCalledWith('settings_get_api_config', undefined, undefined);
  });

  it('测试 API 连接支持无参兼容与传入临时表单配置', async () => {
    const { testApiConnection } = await import('../../../src/api');
    invokeMock.mockResolvedValue({ success: true, message: 'OK' });

    await testApiConnection();
    expect(invokeMock).toHaveBeenLastCalledWith(
      'settings_test_api_connection',
      { config: null },
      undefined,
    );

    await testApiConnection({
      apiKey: 'temp-key',
      apiUrl: 'https://api.example.com',
      modelId: 'gpt-4o',
      provider: 'openai',
    });
    expect(invokeMock).toHaveBeenLastCalledWith(
      'settings_test_api_connection',
      {
        config: {
          apiKey: 'temp-key',
          apiUrl: 'https://api.example.com',
          modelId: 'gpt-4o',
          provider: 'openai',
        },
      },
      undefined,
    );
  });

  it('AI 问答传递消息与 promptId', async () => {
    const { chatWithAI } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({ success: true, content: '回答' });

    await chatWithAI([{ role: 'user', content: '问题' }], 7);

    expect(invokeMock).toHaveBeenCalledWith(
      'ai_chat',
      {
        messages: [{ role: 'user', content: '问题' }],
        promptId: 7,
      },
      undefined,
    );
  });

  it('迁移状态查询映射到 Tauri command', async () => {
    const { getLegacyDatabaseStatus } = await import('../../../src/api');
    const status = {
      targetPath: 'D:\\data\\questpilot.db',
      targetExists: true,
      targetHasUserData: true,
      candidates: [],
      recommendedAction: 'requires_explicit_reset',
    };
    invokeMock.mockResolvedValueOnce(status);

    await expect(getLegacyDatabaseStatus()).resolves.toEqual(status);

    expect(invokeMock).toHaveBeenCalledWith('migration_get_legacy_status', undefined, undefined);
  });

  it('AI 解析返回 questions 数组时 schema 校验通过', async () => {
    const { parseQuestionsWithAI } = await import('../../../src/api');
    const validResult = {
      questions: [
        { type: 'single', content: '题干', answer: 'A', options: [{ id: 'A', text: '选项' }] },
      ],
    };
    invokeMock.mockResolvedValueOnce(validResult);

    const result = await parseQuestionsWithAI('题目文本');
    expect(result.questions).toHaveLength(1);
  });

  it('AI 解析返回无效数据时 strictValidate 抛出中文错误', async () => {
    const { parseQuestionsWithAI } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({ questions: 'not-an-array' });

    await expect(parseQuestionsWithAI('题目文本')).rejects.toThrow('AI 解析题目');
  });

  it('备份替换旧库时传递固定确认短语', async () => {
    const { backupAndReplaceFromLegacy } = await import('../../../src/api');
    const result = {
      success: true,
      backupPath: 'D:\\backup\\questpilot.db',
      sourcePath: 'D:\\legacy\\questpilot.db',
      targetPath: 'D:\\data\\questpilot.db',
    };
    invokeMock.mockResolvedValueOnce(result);

    await expect(backupAndReplaceFromLegacy('D:\\legacy\\questpilot.db')).resolves.toEqual(result);

    expect(invokeMock).toHaveBeenCalledWith(
      'migration_backup_and_replace_from_legacy',
      {
        legacyPath: 'D:\\legacy\\questpilot.db',
        confirmation: 'BACKUP_AND_REPLACE',
      },
      undefined,
    );
  });

  it('实时变更流通过 Tauri Channel 订阅并回调批次数据', async () => {
    const { subscribeDbChanges } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce(null);
    const received: unknown[] = [];

    const channel = await subscribeDbChanges((batch) => received.push(batch), 42);

    expect(invokeMock).toHaveBeenCalledWith(
      'db_subscribe_changes',
      { sinceSeq: 42, onChange: channel },
      undefined,
    );

    const mockBatch = {
      latestSeq: 43,
      events: [{ seq: 43, tableName: 'banks', pk: 1, op: 'insert', createdAt: '2026-01-01' }],
    };
    channel.onmessage?.(mockBatch);
    expect(received).toEqual([mockBatch]);
  });

  it('DbChangedEvent 订阅通过生成事件注册监听并透传 payload', async () => {
    const { listenDbChangedEvent } = await import('../../../src/api');
    const unlisten = vi.fn();
    listenMock.mockImplementationOnce(async (_name, cb) => {
      cb({
        payload: {
          latestSeq: 9,
          events: [
            { seq: 9, tableName: 'questions', pk: 5, op: 'update', createdAt: '2026-01-01' },
          ],
        },
      });
      return unlisten;
    });

    const received: unknown[] = [];
    const dispose = await listenDbChangedEvent((batch) => received.push(batch));

    expect(listenMock).toHaveBeenCalledWith('db-changed-event', expect.any(Function));
    expect(received).toHaveLength(1);
    expect(dispose).toBe(unlisten);
  });
});
