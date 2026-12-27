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

  it('IPC 返回结构不符合 schema 时拒绝继续透传未知数据', async () => {
    const { getDashboardStats } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({ totalQuestions: 'not-a-number' });

    await expect(getDashboardStats()).rejects.toThrow('getDashboardStats');
  });

  it('兼容浏览器模拟与旧版题目中的缺省选项和解析字段', async () => {
    const { getQuestionById } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({
      id: 7,
      bankId: 2,
      type: 'short',
      content: '旧版题目',
      answer: '答案',
      createdAt: '2024-01-01T00:00:00Z',
      updatedAt: '2024-01-01T00:00:00Z',
    });

    await expect(getQuestionById(7)).resolves.toMatchObject({ options: null, analysis: null });
  });

  it('兼容历史草稿的 null 可选字段和缺省保存时间', async () => {
    const { loadDraft } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({
      type: 'single',
      content: '草稿题干',
      options: null,
      answer: null,
      answers: null,
      fillAnswers: null,
      analysis: null,
    });

    await expect(loadDraft()).resolves.toMatchObject({
      type: 'single',
      content: '草稿题干',
      savedAt: '',
    });
  });

  it('接受导入错误中的旧版 null 行号和字段值', async () => {
    const { parseCsvFile } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({
      valid: [],
      errors: [{ row: null, index: null, field: null, message: '无法解析' }],
      totalRows: 1,
    });

    await expect(parseCsvFile('D:\\data\\legacy.csv')).resolves.toMatchObject({
      errors: [{ message: '无法解析' }],
    });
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
    invokeMock.mockResolvedValueOnce({
      id: 10,
      bankId: 2,
      type: 'single',
      content: '题干',
      options: [{ id: 'A', text: '选项' }],
      answer: 'A',
      analysis: null,
      createdAt: '2024-01-01T00:00:00Z',
      updatedAt: '2024-01-01T00:00:00Z',
    });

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

  it('多套 API 配置方案支持列表、保存、一键切换与删除命令映射', async () => {
    const { listApiProfiles, saveApiProfile, activateApiProfile, deleteApiProfile } =
      await import('../../../src/api');

    const mockProfile = {
      id: 'profile-1',
      name: 'DeepSeek 对话',
      provider: 'deepseek',
      apiUrl: 'https://api.deepseek.com',
      modelId: 'deepseek-chat',
      apiKeyPreview: 'sk-1••••9999',
      hasApiKey: true,
      isActive: true,
      updatedAt: '1700000000000',
    };

    invokeMock.mockResolvedValueOnce([mockProfile]);
    await expect(listApiProfiles()).resolves.toEqual([mockProfile]);
    expect(invokeMock).toHaveBeenLastCalledWith('settings_list_api_profiles', undefined, undefined);

    const saveInput = {
      id: null,
      name: 'GPT-4o 识图',
      provider: 'openai',
      apiUrl: 'https://api.openai.com',
      modelId: 'gpt-4o',
      apiKey: 'sk-vision-key',
      activate: true,
    };
    invokeMock.mockResolvedValueOnce({ ...mockProfile, id: 'profile-2', name: 'GPT-4o 识图' });
    await saveApiProfile(saveInput);
    expect(invokeMock).toHaveBeenLastCalledWith(
      'settings_save_api_profile',
      { input: saveInput },
      undefined,
    );

    invokeMock.mockResolvedValueOnce({
      apiKey: '',
      apiKeyPreview: 'sk-1••••9999',
      hasApiKey: true,
      apiUrl: 'https://api.deepseek.com',
      modelId: 'deepseek-chat',
      provider: 'deepseek',
    });
    await activateApiProfile('profile-1');
    expect(invokeMock).toHaveBeenLastCalledWith(
      'settings_activate_api_profile',
      { profileId: 'profile-1' },
      undefined,
    );

    invokeMock.mockResolvedValueOnce([]);
    await deleteApiProfile('profile-1');
    expect(invokeMock).toHaveBeenLastCalledWith(
      'settings_delete_api_profile',
      { profileId: 'profile-1' },
      undefined,
    );
  });

  it('AI 问答传递消息、promptId 与学习上下文选项', async () => {
    const { chatWithAI } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({ success: true, content: '回答' });

    await chatWithAI([{ role: 'user', content: '问题' }], 7, {
      enabled: true,
      bankId: 3,
      includeMatchedQuestions: true,
    });

    expect(invokeMock).toHaveBeenCalledWith(
      'ai_chat',
      {
        messages: [{ role: 'user', content: '问题' }],
        promptId: 7,
        contextOptions: {
          enabled: true,
          bankId: 3,
          includeMatchedQuestions: true,
        },
      },
      undefined,
    );
  });

  it('AI 图片 OCR 解析传递多图载荷与补充说明', async () => {
    const { parseQuestionsFromImagesWithAI } = await import('../../../src/api');
    invokeMock.mockResolvedValueOnce({
      questions: [
        {
          type: 'single',
          content: '图片识别出的题目',
          options: [{ id: 'A', text: '选项A' }],
          answer: 'A',
          analysis: '',
        },
      ],
      chunkErrors: [],
      chunks: { total: 1, success: 1 },
    });

    const res = await parseQuestionsFromImagesWithAI(
      [{ mimeType: 'image/png', data: 'data:image/png;base64,AAAA', name: 'shot.png' }],
      '只提取选择题',
    );

    expect(res.questions).toHaveLength(1);
    expect(invokeMock).toHaveBeenCalledWith(
      'ai_parse_questions_from_images',
      {
        images: [{ mimeType: 'image/png', data: 'data:image/png;base64,AAAA', name: 'shot.png' }],
        extraText: '只提取选择题',
      },
      undefined,
    );
  });

  it('AI 判卷调用 ai_grade_answer 并返回结构化评分结果', async () => {
    const { gradeAnswerWithAI } = await import('../../../src/api');
    const mockGrade = {
      isCorrect: true,
      score: 95,
      feedback: '语义等价，忽略标点差异。',
      blankResults: [true],
      matchedPoints: ['核心要点'],
      missingPoints: [],
    };
    invokeMock.mockResolvedValueOnce(mockGrade);

    const payload = {
      questionType: 'fill',
      questionContent: 'TCP 中文全称是 ___',
      referenceAnswer: '传输控制协议',
      userAnswer: '传输控制协议。',
      userBlanks: ['传输控制协议。'],
      referenceBlanks: ['传输控制协议'],
      analysis: null,
    };

    await expect(gradeAnswerWithAI(payload)).resolves.toEqual(mockGrade);
    expect(invokeMock).toHaveBeenCalledWith('ai_grade_answer', { input: payload }, undefined);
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
      chunkErrors: [],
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

  it('应用更新检查与流式下载通过 Tauri Channel 传递实时进度', async () => {
    const { checkAppUpdate, downloadAndInstallAppUpdate } = await import('../../../src/api');
    const mockCheck = {
      hasUpdate: true,
      currentVersion: '2.0.0-alpha.1',
      latestVersion: '2.0.1',
      releaseName: 'QuestPilot v2.0.1',
      releaseNotes: '修复与优化',
      publishedAt: '2026-12-13T12:00:00Z',
      htmlUrl: 'https://github.com/Congmoow/QuestPilot/releases/tag/v2.0.1',
      assetName: 'QuestPilot_2.0.1_x64-setup.exe',
      assetUrl:
        'https://github.com/Congmoow/QuestPilot/releases/download/v2.0.1/QuestPilot_2.0.1_x64-setup.exe',
      assetSize: 102400,
      canDirectInstall: true,
    };
    invokeMock.mockResolvedValueOnce(mockCheck);
    await expect(checkAppUpdate()).resolves.toEqual(mockCheck);
    expect(invokeMock).toHaveBeenLastCalledWith('app_check_update', undefined, undefined);

    const progressEvents: unknown[] = [];
    invokeMock.mockImplementationOnce(async (_cmd, args) => {
      const ch = (args as { onProgress: { onmessage?: (msg: unknown) => void } }).onProgress;
      ch.onmessage?.({
        stage: 'downloading',
        downloadedBytes: 51200,
        totalBytes: 102400,
        percent: 50,
        message: '正在下载...',
      });
      return {
        launched: true,
        willExit: true,
        installerPath: 'C:\\temp\\setup.exe',
        message: '安装程序已启动',
      };
    });

    const installRes = await downloadAndInstallAppUpdate(
      mockCheck.assetUrl,
      mockCheck.assetName,
      mockCheck.latestVersion,
      (p) => progressEvents.push(p),
    );
    expect(installRes.launched).toBe(true);
    expect(progressEvents).toHaveLength(1);
  });

  it('文档提取接口正确调用 document_extract_bytes 与 document_extract_file', async () => {
    const { extractDocumentBytes, extractDocumentFile } = await import('../../../src/api');
    const mockExtracted = {
      format: 'pdf',
      text: '### 第 1 页\n\n1. HTTP 默认端口是 80',
      summary: '1 页',
      pageCount: 1,
      sheetCount: null,
      images: [],
      warnings: [],
    };

    invokeMock.mockResolvedValueOnce(mockExtracted);
    await expect(extractDocumentBytes('exam.pdf', 'JVBERi0xLjQK')).resolves.toEqual(mockExtracted);
    expect(invokeMock).toHaveBeenLastCalledWith(
      'document_extract_bytes',
      { fileName: 'exam.pdf', dataBase64: 'JVBERi0xLjQK' },
      undefined,
    );

    invokeMock.mockResolvedValueOnce(mockExtracted);
    await expect(extractDocumentFile('D:\\docs\\exam.pdf')).resolves.toEqual(mockExtracted);
    expect(invokeMock).toHaveBeenLastCalledWith(
      'document_extract_file',
      { filePath: 'D:\\docs\\exam.pdf' },
      undefined,
    );
  });
});
