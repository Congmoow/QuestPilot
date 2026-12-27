import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';
import { injectTauriSmokeHarness, readTauriInvocations } from './helpers/tauri-mock';

const MOCK_BANK = {
  id: 1,
  name: '计算机网络精选题库',
  description: 'M6-M8 端到端验证题库',
  createdAt: '2026-12-01 00:00:00',
  updatedAt: '2026-12-08 00:00:00',
  questionCount: 2,
};

const MOCK_QUESTIONS = [
  {
    id: 101,
    bankId: 1,
    type: 'single',
    content: 'TCP 三次握手建立连接时，客户端首先发送什么报文？',
    options: [
      { id: 'A', text: 'SYN' },
      { id: 'B', text: 'FIN' },
    ],
    answer: 'A',
    analysis: '客户端首先发送 SYN 同步报文段。',
    createdAt: '2026-12-01 00:00:00',
    updatedAt: '2026-12-01 00:00:00',
  },
  {
    id: 102,
    bankId: 1,
    type: 'single',
    content: 'TCP 三次握手连接建立过程中客户端最先发送的报文是？',
    options: [
      { id: 'A', text: 'SYN' },
      { id: 'B', text: 'FIN' },
    ],
    answer: 'A',
    analysis: null,
    createdAt: '2026-12-02 00:00:00',
    updatedAt: '2026-12-02 00:00:00',
  },
];

test.describe('M6-M8 智能学习、排版导出与本地 MCP 生态', () => {
  test('看板展示 Apache ECharts 6 FSRS 14天预测、90天学习热力图与 BKT 掌握度', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      stats_get_dashboard: {
        totalQuestions: 2,
        todayQuestions: 2,
        weekQuestions: 2,
        typeDistribution: [{ type: 'single', count: 2 }],
      },
      stats_get_type_distribution: [{ type: 'single', count: 2 }],
      knowledge_point_get_mastery: [
        {
          kpId: 1,
          bankId: 1,
          name: '传输层协议',
          pMastered: 0.82,
          evidenceCount: 5,
          questionCount: 2,
          updatedAt: '2026-12-08 00:00:00',
        },
        {
          kpId: 2,
          bankId: 1,
          name: '路由算法',
          pMastered: 0.45,
          evidenceCount: 3,
          questionCount: 1,
          updatedAt: '2026-12-08 00:00:00',
        },
        {
          kpId: 3,
          bankId: 1,
          name: '拥塞控制',
          pMastered: 0.61,
          evidenceCount: 4,
          questionCount: 1,
          updatedAt: '2026-12-08 00:00:00',
        },
      ],
    });

    await page.goto('/#/dashboard');
    await expect(page.getByText('FSRS 未来 14 天复习预测')).toBeVisible({ timeout: 8000 });
    await expect(page.getByText('近 90 天学习热力图')).toBeVisible();
    await expect(page.getByText('各题库题量与正确率对比')).toBeVisible();
    await expect(page.getByText('知识点掌握度（BKT 模型）')).toBeVisible();
    await expect(page.getByText('题库快览')).toHaveCount(0);

    // 看板顶部不再保留冗余「操作日志」按钮；独立操作日志页面通过左侧导航进入并展示日志时间线
    await expect(page.getByRole('button', { name: '操作日志' })).toHaveCount(0);
    await page.getByRole('link', { name: '操作日志' }).click();
    await expect(page.getByRole('heading', { name: '操作日志', exact: true })).toBeVisible({
      timeout: 5000,
    });
  });

  test('题库详情支持本地语义查重与离线组卷排版实时预览', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      question_bank_get_by_id: MOCK_BANK,
      question_get_by_bank_id: {
        data: MOCK_QUESTIONS,
        total: 2,
        page: 1,
        pageSize: 20,
        totalPages: 1,
      },
      question_find_semantic_duplicates: {
        groups: [
          {
            keepId: 101,
            duplicateIds: [102],
            sampleContent: MOCK_QUESTIONS[0].content,
            avgSimilarity: 0.89,
            count: 2,
          },
        ],
        totalDuplicateCount: 1,
        threshold: 0.72,
      },
    });

    await page.goto('/#/question-preview?bankId=1');
    await expect(page.getByText('计算机网络精选题库')).toBeVisible({ timeout: 8000 });

    // 1. 本地语义查重（同时验证弹窗打开后右上角叉号不会自动聚焦滞留“关闭弹窗”注释）
    await page.getByRole('button', { name: '查重去重' }).click();
    await expect(page.getByRole('heading', { name: '批量查重去重' })).toBeVisible({
      timeout: 5000,
    });
    await page.waitForTimeout(320);
    await expect(page.getByRole('tooltip')).toHaveCount(0);
    const activeAriaLabel = await page.evaluate(() =>
      document.activeElement?.getAttribute('aria-label'),
    );
    expect(activeAriaLabel).not.toBe('关闭弹窗');

    await page.getByRole('button', { name: /本地语义查重/ }).click();
    await expect(page.getByText(/本地 n-gram 相似度 89%/)).toBeVisible({ timeout: 5000 });
    await page.keyboard.press('Escape');
    await page.waitForTimeout(320);
    await expect(page.getByRole('tooltip')).toHaveCount(0);

    // 2. 离线组卷排版预览（Typst 源码切换）
    await page.getByRole('button', { name: /组卷排版/ }).click();
    await page.getByRole('button', { name: '实时预览' }).click();
    await expect(page.getByText(/排版预览（共 1 题）/)).toBeVisible({ timeout: 5000 });
    await page.getByRole('button', { name: 'Typst 源码' }).click();
    await expect(page.getByText(/QuestPilot v3 Offline Typeset Engine/)).toBeVisible();
  });

  test('查重失败时隐藏后端细节，重试成功后清除错误状态', async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 720 });
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      question_bank_get_by_id: MOCK_BANK,
      question_get_by_bank_id: {
        data: MOCK_QUESTIONS,
        total: 2,
        page: 1,
        pageSize: 20,
        totalPages: 1,
      },
      question_find_duplicates: { groups: [], totalDuplicateCount: 0 },
    });
    await page.goto('/#/question-preview?bankId=1');
    await expect(page.getByText(MOCK_BANK.name)).toBeVisible();
    await page.evaluate(() => {
      const ipc = (
        window as unknown as {
          __TAURI_INTERNALS__: {
            invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      const invoke = ipc.invoke;
      let firstAttempt = true;
      ipc.invoke = (cmd, args) => {
        if (cmd === 'question_find_duplicates' && firstAttempt) {
          firstAttempt = false;
          return Promise.reject({
            code: 'DATABASE_ERROR',
            kind: 'Database',
            message: 'private-database-detail',
            details: { path: 'private-database-path' },
          });
        }
        return invoke(cmd, args);
      };
    });
    await page.getByRole('button', { name: '查重去重' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: /精确查重/ }).click();
    const failure = dialog.getByText('本地数据库读写失败，请稍后重试。');
    await expect(failure).toBeVisible();
    await expect(page.locator('body')).not.toContainText('private-database-');
    await dialog.getByRole('button', { name: '重试' }).click();
    await dialog.getByRole('button', { name: /精确查重/ }).click();
    await expect(dialog.getByText('未发现重复题目')).toBeVisible();
    await expect(failure).toHaveCount(0);
    await expect(dialog.getByRole('button', { name: '关闭', exact: true })).toBeInViewport();
    expect(
      (await readTauriInvocations(page)).some((call) => call.command === 'question_delete'),
    ).toBe(false);
  });

  test('错题本支持 FSRS-5 间隔记忆复习与四档评分', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      review_get_due_queue: [
        {
          question: MOCK_QUESTIONS[0],
          reviewState: {
            questionId: 101,
            stability: 1.5,
            difficulty: 5.2,
            lapses: 1,
            reps: 2,
            consecutiveCorrect: 0,
            state: 'relearning',
            dueAt: '2026-12-08 00:00:00',
            lastReviewAt: '2026-12-07 00:00:00',
          },
          retrievability: 0.78,
        },
      ],
    });

    await page.goto('/#/wrong-book');
    await page.getByRole('button', { name: 'FSRS 间隔复习' }).click();
    await expect(page.getByText(/TCP 三次握手建立连接时/)).toBeVisible({ timeout: 5000 });
    await page.getByRole('button', { name: '显示答案与解析' }).click();
    await page.getByRole('button', { name: /良好/ }).click();

    await expect(page.getByText(/本轮已完成 1 题间隔复习/)).toBeVisible({ timeout: 5000 });
    const ratingCalls = await readTauriInvocations(page, 'review_submit_rating');
    expect(ratingCalls.length).toBe(1);
  });

  test('设置页支持本地 MCP 服务启停、Token 轮换与 FSRS 参数一键优化', async ({ page }) => {
    await injectTauriSmokeHarness(page);

    await page.goto('/#/settings?tab=mcp');
    await expect(page.getByText('127.0.0.1 本地只读 MCP 服务')).toBeVisible({ timeout: 8000 });

    // 验证弹窗在入场动画中段与结束后始终严格居中，避免 Tailwind v4 translate 双重偏移至左上角
    const dialogMetrics = await page.evaluate(() => {
      const dialog = document.querySelector('[role="dialog"]') as HTMLElement | null;
      if (!dialog) return null;
      // 重播一次 dialog-in 并暂停在 40ms 处测量真实几何中心
      dialog.style.animation = 'dialog-in 0.16s cubic-bezier(0.16, 1, 0.3, 1) paused';
      dialog.style.animationDelay = '-40ms';
      const midRect = dialog.getBoundingClientRect();
      dialog.style.animation = '';
      dialog.style.animationDelay = '';
      const endRect = dialog.getBoundingClientRect();
      return {
        midDx: Math.abs(midRect.left + midRect.width / 2 - window.innerWidth / 2),
        midDy: Math.abs(midRect.top + midRect.height / 2 - window.innerHeight / 2),
        endDx: Math.abs(endRect.left + endRect.width / 2 - window.innerWidth / 2),
        endDy: Math.abs(endRect.top + endRect.height / 2 - window.innerHeight / 2),
      };
    });
    expect(dialogMetrics).not.toBeNull();
    expect(dialogMetrics!.midDx).toBeLessThanOrEqual(2);
    expect(dialogMetrics!.midDy).toBeLessThanOrEqual(2);
    expect(dialogMetrics!.endDx).toBeLessThanOrEqual(2);
    expect(dialogMetrics!.endDy).toBeLessThanOrEqual(2);

    await page.getByRole('button', { name: '开启本地 MCP' }).click();
    await expect(page.getByText('运行中')).toBeVisible({ timeout: 5000 });

    await page.getByRole('button', { name: '轮换密钥' }).click();
    const rotateCalls = await readTauriInvocations(page, 'mcp_rotate_token');
    expect(rotateCalls.length).toBe(1);

    // 切到错题本标签执行 FSRS-5 参数优化
    await page.getByRole('button', { name: '错题本' }).click();
    await page.getByRole('button', { name: '一键优化 FSRS 参数' }).click();
    await expect(page.getByText(/已完成本地拟合/)).toBeVisible({ timeout: 5000 });
  });

  test('AI 问答原生默认具备题库与学情感知，输入框保持极简无多余上下文控件', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-t••••est',
        hasApiKey: true,
        apiUrl: 'https://api.example.com',
        modelId: 'gpt-4o-mini',
        provider: 'openai',
      },
      chat_history_save: {
        id: 1,
        title: '学情诊断',
        messages: [],
        promptId: null,
        createdAt: '2026-12-13 14:40:00',
        updatedAt: '2026-12-13 14:40:00',
      },
      chat_history_update: null,
      ai_chat: {
        success: true,
        message: '结合你的计算机网络精选题库，当前重点薄弱项为 TCP 三次握手 [题目#101]。',
        content: '结合你的计算机网络精选题库，当前重点薄弱项为 TCP 三次握手 [题目#101]。',
      },
    });

    await page.goto('/#/ai-chat');
    await expect(page.getByRole('button', { name: /学情诊断/ })).toBeVisible({ timeout: 8000 });
    await expect(page.getByRole('button', { name: '题库与学情' })).toHaveCount(0);
    await expect(page.getByLabel('限定提问范围题库')).toHaveCount(0);

    // 直接自然语言提问即自动启用完整学情与题库上下文，后端自动识别提及题库
    await page.getByPlaceholder(/可直接问学情/).fill('帮我分析计算机网络精选题库的错题和做题情况');
    await page.getByRole('button', { name: '发送问题' }).click();
    await expect(page.getByText(/当前重点薄弱项为 TCP 三次握手/)).toBeVisible({ timeout: 5000 });

    const chatCalls = await readTauriInvocations(page, 'ai_chat');
    expect(chatCalls.length).toBe(1);
    expect((chatCalls[0].args as Record<string, unknown>).contextOptions).toEqual({
      enabled: true,
      bankId: null,
      includeMatchedQuestions: true,
    });
  });

  test('题目导入选择文件后，在输入区以桌面图标样式展示文件图标与名称并支持切换查看原文', async ({
    page,
  }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: '',
        hasApiKey: false,
        apiUrl: '',
        modelId: '',
        provider: 'openai',
      },
      get_file_icon:
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO7Z0sQAAAAASUVORK5CYII=',
    });

    await page.goto('/#/ai-import');
    await expect(page.getByRole('heading', { name: '题目导入' })).toBeVisible({ timeout: 8000 });

    const sampleJson = JSON.stringify([
      {
        题型: '单选题',
        题目: 'HTTP 默认端口号是多少？',
        选项: ['A. 80', 'B. 443'],
        答案: 'A',
      },
    ]);
    await page.locator('input[type="file"]:not([multiple])').setInputFiles({
      name: 'network-sample.json',
      mimeType: 'application/json',
      buffer: Buffer.from(sampleJson, 'utf8'),
    });

    // 输入区以桌面样式展示文件图标与文件名，且右侧自动解析出题目
    const tile = page.getByTestId('desktop-file-tile');
    await expect(tile).toBeVisible({ timeout: 5000 });
    await expect(tile).toContainText('network-sample.json');
    await expect(tile.locator('img')).toBeVisible();
    await expect(page.getByText('HTTP 默认端口号是多少？')).toBeVisible({ timeout: 5000 });
    await expect(page.locator('textarea')).toHaveCount(0);

    // 可按需切换查看原文与返回文件视图
    await page.getByRole('button', { name: '查看原文' }).click();
    await expect(page.locator('textarea')).toBeVisible();
    await page.getByRole('button', { name: '文件视图' }).click();
    await expect(tile).toBeVisible();
  });

  test('题目导入 AI 智能解析支持上传图片并在输入区展示缩略图，触发 OCR 识别解析出题目', async ({
    page,
  }) => {
    const tinyPng = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO7Z0sQAAAAASUVORK5CYII=',
      'base64',
    );
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-v••••ion',
        hasApiKey: true,
        apiUrl: 'https://api.example.com',
        modelId: 'gpt-4o',
        provider: 'openai',
      },
      ai_parse_questions: {
        questions: [
          {
            type: 'short',
            content: '请简述 B+ 树相比 B 树在数据库索引中的主要优势。',
            answer: '非叶子节点不存数据记录，扇出更大、树高更矮，且叶子节点链表便于范围查询。',
            analysis: '由 test.md 文件结合用户要求提取。',
          },
        ],
        chunkErrors: [],
        chunks: { total: 1, success: 1 },
      },
      ai_parse_questions_from_images: {
        questions: [
          {
            type: 'single',
            content: '以下哪项是数据库事务 ACID 中的隔离性英文缩写？',
            options: [
              { id: 'A', text: 'Isolation' },
              { id: 'B', text: 'Atomicity' },
            ],
            answer: 'A',
            analysis: 'ACID 中 I 代表 Isolation（隔离性）。',
          },
        ],
        chunkErrors: [],
        chunks: { total: 1, success: 1 },
      },
    });

    await page.goto('/#/ai-import');
    await expect(page.getByRole('button', { name: '上传图片' })).toBeVisible({ timeout: 8000 });

    // 先验证选择 .md 文件：顶部展示紧凑文件卡片，下方可直接输入解析要求并携带文件内容一并解析
    await page.locator('input[type="file"]:not([multiple])').setInputFiles({
      name: 'test.md',
      mimeType: 'text/markdown',
      buffer: Buffer.from('# 简答题\n1. 请简述 B+ 树相比 B 树在数据库索引中的主要优势。\n', 'utf8'),
    });

    const mdTile = page.getByTestId('desktop-file-tile');
    await expect(mdTile).toBeVisible({ timeout: 5000 });
    await expect(mdTile).toContainText('test.md');
    const mdBox = await mdTile.boundingBox();
    expect(mdBox?.width ?? 999).toBeLessThan(150);

    const reqBox = page.getByPlaceholder(/输入针对该文件的解析要求/);
    await expect(reqBox).toBeVisible();
    await reqBox.fill('只提取简答题并补全详细解析');
    await page.getByRole('button', { name: 'AI 智能解析', exact: true }).last().click();

    await expect(page.getByText(/B\+ 树相比 B 树/)).toBeVisible({ timeout: 5000 });
    const textCalls = await readTauriInvocations(page, 'ai_parse_questions');
    expect(textCalls.length).toBe(1);
    const sentText = String((textCalls[0].args as { content?: string }).content ?? '');
    expect(sentText).toContain('只提取简答题并补全详细解析');
    expect(sentText).toContain('B+ 树相比 B 树');

    // 移除文件后验证上传图片缩略图与 OCR 识别流程
    await page.getByRole('button', { name: '移除文件 test.md' }).click();
    await expect(mdTile).toHaveCount(0);

    // 上传图片文件，验证输入区内展示图片缩略图与文件名
    await page.locator('input[type="file"][multiple]').setInputFiles({
      name: 'exam-shot.png',
      mimeType: 'image/png',
      buffer: tinyPng,
    });

    const thumb = page.getByTestId('ocr-image-thumb');
    await expect(thumb).toBeVisible({ timeout: 5000 });
    await expect(thumb).toContainText('exam-shot.png');
    await expect(thumb.locator('img')).toBeVisible();

    // 填写补充说明并点击 OCR 识别并解析
    await page.getByPlaceholder(/输入 OCR 解析要求/).fill('请保留选项字母');
    await page.getByRole('button', { name: /OCR 识别并解析 \(1 张图\)/ }).click();

    await expect(page.getByText(/数据库事务 ACID 中的隔离性/)).toBeVisible({ timeout: 5000 });
    const ocrCalls = await readTauriInvocations(page, 'ai_parse_questions_from_images');
    expect(ocrCalls.length).toBe(1);
    const args = ocrCalls[0].args as { images: Array<{ name: string }>; extraText: string };
    expect(args.images).toHaveLength(1);
    expect(args.images[0].name).toBe('exam-shot.png');
    expect(args.extraText).toBe('请保留选项字母');

    // 移除图片缩略图后恢复纯文本输入区
    await page.getByRole('button', { name: '移除图片 exam-shot.png' }).click();
    await expect(thumb).toHaveCount(0);
  });

  test('练题时填空题支持空格标点本地容错与 AI 语义判卷，简答题自动 AI 判分点评并计入正确率', async ({
    page,
  }) => {
    const practiceQuestions = [
      {
        id: 201,
        bankId: 1,
        type: 'fill',
        content: 'HTTP 默认端口是 ___',
        options: null,
        answer: '80',
        analysis: 'HTTP 协议默认使用 80 端口。',
        createdAt: '2026-12-01 00:00:00',
        updatedAt: '2026-12-01 00:00:00',
      },
      {
        id: 202,
        bankId: 1,
        type: 'fill',
        content: 'TCP 的中文全称是 ___',
        options: null,
        answer: '传输控制协议',
        analysis: 'Transmission Control Protocol。',
        createdAt: '2026-12-01 00:00:00',
        updatedAt: '2026-12-01 00:00:00',
      },
      {
        id: 203,
        bankId: 1,
        type: 'short',
        content: '简述 TCP 三次握手过程。',
        options: null,
        answer: '客户端发 SYN，服务端回复 SYN-ACK，客户端再发 ACK 确认建立连接。',
        analysis: '确保双方收发能力正常。',
        createdAt: '2026-12-01 00:00:00',
        updatedAt: '2026-12-01 00:00:00',
      },
    ];

    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [{ ...MOCK_BANK, questionCount: 3 }],
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-g••••de',
        hasApiKey: true,
        apiUrl: 'https://api.example.com',
        modelId: 'gpt-4o-mini',
        provider: 'openai',
      },
      question_get_random: practiceQuestions,
      ai_grade_answer: {
        isCorrect: true,
        score: 95,
        feedback: '语义与参考答案核心要点一致，忽略标点与表述细节差异。',
        blankResults: [true],
        matchedPoints: ['SYN 请求', 'SYN-ACK 确认', 'ACK 建连'],
        missingPoints: [],
      },
      practice_finish_session: { success: true },
    });

    await page.goto('/#/practice');

    // 确认练习配置栏出现 AI 判卷滑动开关（默认开启），并支持切换开关状态
    const aiToggle = page.getByTestId('ai-grading-toggle');
    await expect(aiToggle).toBeVisible({ timeout: 8000 });
    await expect(aiToggle).toHaveAttribute('role', 'switch');
    await expect(aiToggle).toHaveAttribute('aria-checked', 'true');
    await aiToggle.click();
    await expect(aiToggle).toHaveAttribute('aria-checked', 'false');
    await aiToggle.click();
    await expect(aiToggle).toHaveAttribute('aria-checked', 'true');

    await page.getByRole('button', { name: '开始练习' }).first().click();

    // 进入答题页后顶部栏保持简洁，不再重复渲染 AI 判卷开关
    await expect(page.getByTestId('ai-grading-toggle')).toHaveCount(0);

    // 第 1 题（填空）：故意多打空格和中文句号 -> 本地容错直接判对，不触发 AI 调用
    await page.getByPlaceholder('请输入第 1 空答案...').fill('  80。 ');
    await page.getByRole('button', { name: '确认答案' }).click();
    await expect(page.getByText('回答正确')).toBeVisible({ timeout: 5000 });
    expect((await readTauriInvocations(page, 'ai_grade_answer')).length).toBe(0);

    // 第 2 题（填空）：填写同义简称 -> 自动触发 AI 语义判卷并判定正确
    await page.getByRole('button', { name: '下一题' }).click();
    await page.getByPlaceholder('请输入第 1 空答案...').fill('TCP协议');
    await page.getByRole('button', { name: '确认答案' }).click();

    const fillAiCard = page.getByTestId('ai-grade-result');
    await expect(fillAiCard).toBeVisible({ timeout: 5000 });
    await expect(fillAiCard).toContainText('95 / 100 分');
    await expect(page.getByText('回答正确')).toBeVisible();
    expect((await readTauriInvocations(page, 'ai_grade_answer')).length).toBe(1);

    // 第 3 题（简答）：填写作答要点 -> 按钮显示「提交并 AI 判卷」，自动评分并采纳掌握结果
    await page.getByRole('button', { name: '下一题' }).click();
    await page
      .getByPlaceholder(/请写出你的回答要点/)
      .fill('客户端发 SYN，服务端回 SYN-ACK，客户端最后发 ACK。');
    await page.getByRole('button', { name: '提交并 AI 判卷' }).click();

    const shortAiCard = page.getByTestId('ai-grade-result');
    await expect(shortAiCard).toBeVisible({ timeout: 5000 });
    await expect(shortAiCard).toContainText('SYN-ACK 确认');
    await expect(page.getByText('已标记为掌握')).toBeVisible();
    expect((await readTauriInvocations(page, 'ai_grade_answer')).length).toBe(2);

    // 结算：3 题全对（100%），正确同步至练习记录与错题本
    await page.getByRole('button', { name: '查看结果' }).click();
    await expect(page.getByText('100%')).toBeVisible({ timeout: 5000 });

    const finishCalls = await readTauriInvocations(page, 'practice_finish_session');
    expect(finishCalls.length).toBe(1);
    const input = (
      finishCalls[0].args as {
        input?: { mode?: string; results?: Array<{ isCorrect?: boolean }> };
      }
    ).input;
    expect(input?.mode).toBe('practice');
    expect(input?.results).toHaveLength(3);
    expect(input?.results?.every((item) => item.isCorrect === true)).toBe(true);
  });

  test('设置页 AI API 配置支持保存多套方案、一键切换、新建与删除', async ({ page }) => {
    const initialProfiles = [
      {
        id: 'profile-ds',
        name: 'DeepSeek 对话',
        provider: 'deepseek',
        apiUrl: 'https://api.deepseek.com',
        modelId: 'deepseek-chat',
        apiKeyPreview: 'sk-d••••1111',
        hasApiKey: true,
        isActive: true,
        updatedAt: '1700000000001',
      },
      {
        id: 'profile-gpt4o',
        name: 'GPT-4o 识图',
        provider: 'openai',
        apiUrl: 'https://api.openai.com',
        modelId: 'gpt-4o',
        apiKeyPreview: 'sk-o••••2222',
        hasApiKey: true,
        isActive: false,
        updatedAt: '1700000000002',
      },
    ];

    await injectTauriSmokeHarness(page, {
      settings_list_api_profiles: initialProfiles,
      settings_activate_api_profile: {
        apiKey: '',
        apiKeyPreview: 'sk-o••••2222',
        hasApiKey: true,
        apiUrl: 'https://api.openai.com',
        modelId: 'gpt-4o',
        provider: 'openai',
      },
      settings_save_api_profile: {
        id: 'profile-claude',
        name: 'Claude 精析',
        provider: 'anthropic',
        apiUrl: 'https://api.anthropic.com',
        modelId: 'claude-3-5-sonnet-20241022',
        apiKeyPreview: 'sk-a••••3333',
        hasApiKey: true,
        isActive: true,
        updatedAt: '1700000000003',
      },
      settings_delete_api_profile: [initialProfiles[0]],
    });

    await page.goto('/#/settings?tab=api');
    const cards = page.getByTestId('api-profile-card');
    await expect(cards).toHaveCount(2, { timeout: 8000 });
    await expect(cards.nth(0)).toContainText('DeepSeek 对话');
    await expect(cards.nth(0)).toContainText('当前使用');
    await expect(cards.nth(1)).toContainText('GPT-4o 识图');

    // 点击第二套方案一键切换
    await cards.nth(1).click();
    const activateCalls = await readTauriInvocations(page, 'settings_activate_api_profile');
    expect(activateCalls.length).toBe(1);
    expect(activateCalls[0].args).toEqual({ profileId: 'profile-gpt4o' });

    // 点击新建配置并保存一套新方案
    await page.getByRole('button', { name: '新建配置' }).click();
    await page.getByPlaceholder(/例如：DeepSeek 刷题/).fill('Claude 精析');
    await page.getByRole('combobox').filter({ hasText: 'OpenAI' }).click();
    await page.getByRole('menuitem', { name: 'Claude (Anthropic)' }).click();
    await page.getByPlaceholder(/输入 Anthropic API Key/).fill('sk-ant-demo-3333');
    await page.getByRole('button', { name: '保存并启用' }).click();

    const saveProfileCalls = await readTauriInvocations(page, 'settings_save_api_profile');
    expect(saveProfileCalls.length).toBe(1);
    expect(saveProfileCalls[0].args).toMatchObject({
      input: {
        id: null,
        name: 'Claude 精析',
        provider: 'anthropic',
        apiKey: 'sk-ant-demo-3333',
        activate: true,
      },
    });

    // 删除方案走二次确认弹窗
    await page.getByRole('button', { name: '删除配置 GPT-4o 识图' }).click();
    await page.getByRole('button', { name: '确认删除' }).click();
    const deleteCalls = await readTauriInvocations(page, 'settings_delete_api_profile');
    expect(deleteCalls.length).toBe(1);
    expect(deleteCalls[0].args).toEqual({ profileId: 'profile-gpt4o' });
  });

  test('AI 对话输入框通过 + 号菜单选择上传图片和文件，预览附件并随消息发送', async ({ page }) => {
    const tinyPng = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO7Z0sQAAAAASUVORK5CYII=',
      'base64',
    );
    await injectTauriSmokeHarness(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-c••••at',
        hasApiKey: true,
        apiUrl: 'https://api.example.com',
        modelId: 'gpt-4o',
        provider: 'openai',
      },
      get_file_icon:
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO7Z0sQAAAAASUVORK5CYII=',
      chat_history_save: {
        id: 21,
        title: '结合图片和笔记讲解死锁',
        messages: [],
        promptId: null,
        createdAt: '2026-12-13 19:15:00',
        updatedAt: '2026-12-13 19:15:00',
      },
      ai_chat: {
        success: true,
        message: '已读取你上传的流程图和 os-summary.md 笔记，死锁需要满足四个必要条件。',
        content: '已读取你上传的流程图和 os-summary.md 笔记，死锁需要满足四个必要条件。',
      },
    });

    await page.goto('/#/ai-chat');
    const attachTrigger = page.getByTestId('chat-attach-trigger');
    await expect(attachTrigger).toBeVisible({ timeout: 8000 });

    // 点击 + 号弹出菜单，展示「上传图片」与「上传文件」两个入口
    await attachTrigger.click();
    await expect(page.getByRole('menuitem', { name: /上传图片/ })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: /上传文件/ })).toBeVisible();
    await page.keyboard.press('Escape');

    // 选择上传图片与文本文件，输入区顶部预览缩略图与桌面文件卡片
    await page.getByTestId('chat-image-input').setInputFiles({
      name: 'note-diagram.png',
      mimeType: 'image/png',
      buffer: tinyPng,
    });
    await page.getByTestId('chat-file-input').setInputFiles({
      name: 'os-summary.md',
      mimeType: 'text/markdown',
      buffer: Buffer.from('# 死锁四条件\n互斥、占有并等待、不可剥夺、循环等待', 'utf8'),
    });

    await expect(page.getByTestId('chat-composer-image')).toHaveCount(1);
    const fileChip = page.getByTestId('chat-composer-file');
    await expect(fileChip).toHaveCount(1);
    await expect(fileChip).toContainText('os-summary.md');

    // 发送后校验 ai_chat 收到图片与文件附件载荷，且回复正常渲染
    await page.getByPlaceholder(/可直接问学情/).fill('结合图片和笔记讲解死锁');
    await page.getByRole('button', { name: '发送问题' }).click();
    await expect(page.getByText(/死锁需要满足四个必要条件/)).toBeVisible({ timeout: 5000 });

    const chatCalls = await readTauriInvocations(page, 'ai_chat');
    expect(chatCalls.length).toBe(1);
    const sentMessages = (
      chatCalls[0].args as {
        messages: Array<{
          content: string;
          images?: Array<{ name?: string }>;
          files?: Array<{ name: string; content: string }>;
        }>;
      }
    ).messages;
    expect(sentMessages[0].content).toBe('结合图片和笔记讲解死锁');
    expect(sentMessages[0].images?.[0]?.name).toBe('note-diagram.png');
    expect(sentMessages[0].files?.[0]?.name).toBe('os-summary.md');
    expect(sentMessages[0].files?.[0]?.content).toContain('循环等待');
  });

  test('检测到可用更新时在左侧菜单栏上方展示向上绿色箭头更新按钮，点击可直接触发下载安装', async ({
    page,
  }) => {
    const mockAssetUrl =
      'https://github.com/Congmoow/QuestPilot/releases/download/v2.0.1/QuestPilot_2.0.1_x64-setup.exe';
    await injectTauriSmokeHarness(page, {
      app_check_update: {
        hasUpdate: true,
        currentVersion: '2.0.0-alpha.1',
        latestVersion: '2.0.1',
        releaseName: 'QuestPilot v2.0.1',
        releaseNotes: '- 新增 AI 语义判卷与多套 API 配置切换\n- 支持应用内直接下载更新',
        publishedAt: '2026-12-13T12:00:00Z',
        htmlUrl: 'https://github.com/Congmoow/QuestPilot/releases/tag/v2.0.1',
        assetName: 'QuestPilot_2.0.1_x64-setup.exe',
        assetUrl: mockAssetUrl,
        assetSize: 12 * 1024 * 1024,
        canDirectInstall: true,
      },
      app_download_and_install_update: {
        launched: true,
        willExit: true,
        installerPath: 'C:\\Users\\demo\\AppData\\Local\\QuestPilot\\updates\\setup.exe',
        message: '安装程序已启动，软件即将自动退出以完成更新',
      },
    });

    await page.goto('/#/dashboard');
    const updateBtn = page.getByTestId('sidebar-update-button');
    await expect(updateBtn).toBeVisible({ timeout: 8000 });
    await expect(updateBtn).toContainText('更新');

    // 点击左侧上方绿色向上箭头更新按钮弹出升级详情，点击「立即下载并更新」触发直接下载安装命令
    await updateBtn.click();
    await expect(page.getByText('发现可用更新')).toBeVisible({ timeout: 5000 });
    await expect(page.getByText('v2.0.0-alpha.1 → v2.0.1')).toBeVisible();
    await expect(page.getByText(/支持应用内直接下载更新/)).toBeVisible();

    await page.getByRole('button', { name: '立即下载并更新' }).click();
    const downloadCalls = await readTauriInvocations(page, 'app_download_and_install_update');
    expect(downloadCalls.length).toBe(1);
    expect(downloadCalls[0].args).toMatchObject({
      assetUrl: mockAssetUrl,
      assetName: 'QuestPilot_2.0.1_x64-setup.exe',
      version: '2.0.1',
    });
  });

  test('题目导入 AI 智能解析支持上传 Word / PDF / Excel 及扫描件 PDF 自动转图片 OCR', async ({
    page,
  }) => {
    const tinyPngDataUrl =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO7Z0sQAAAAASUVORK5CYII=';

    await injectTauriSmokeHarness(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-d••••oc',
        hasApiKey: true,
        apiUrl: 'https://api.example.com',
        modelId: 'gpt-4o',
        provider: 'openai',
      },
      question_bank_get_all: [
        {
          id: 1,
          name: '计算机综合题库',
          description: '',
          questionCount: 0,
          createdAt: '2026-12-13',
          updatedAt: '2026-12-13',
        },
      ],
      document_extract_bytes: {
        format: 'docx',
        text: '# 操作系统期中题库\n\n1. 进程调度的基本单位是？\nA. 进程\nB. 线程\n答案：B',
        summary: '4 段 · 1 个表格',
        pageCount: null,
        sheetCount: null,
        images: [],
        warnings: [],
      },
      ai_parse_questions: {
        questions: [
          {
            type: 'single',
            content: '进程调度的基本单位是？',
            options: [
              { id: 'A', text: '进程' },
              { id: 'B', text: '线程' },
            ],
            answer: 'B',
            analysis: '现代操作系统中线程是调度的基本单位',
          },
        ],
        chunkErrors: [],
        chunks: { total: 1, success: 1 },
      },
    });

    await page.goto('/#/ai-import');
    const selectBtn = page.getByRole('button', { name: '选择文件' });
    await expect(selectBtn).toBeVisible({ timeout: 8000 });

    // 1. 上传 Word (.docx) 文档，校验通过 document_extract_bytes 提取并展示桌面图标与摘要
    const docxChooserPromise = page.waitForEvent('filechooser');
    await selectBtn.click();
    const docxChooser = await docxChooserPromise;
    await docxChooser.setFiles({
      name: 'midterm.docx',
      mimeType: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      buffer: Buffer.from('PK\x03\x04mock-docx-bytes'),
    });

    const fileTile = page.getByTestId('desktop-file-tile');
    await expect(fileTile).toBeVisible({ timeout: 5000 });
    await expect(fileTile).toContainText('midterm.docx');
    await expect(fileTile).toContainText('4 段 · 1 个表格');

    const extractCalls = await readTauriInvocations(page, 'document_extract_bytes');
    expect(extractCalls.length).toBe(1);
    expect(extractCalls[0].args).toMatchObject({ fileName: 'midterm.docx' });

    // 点击「AI 智能解析」验证提取文本被正确传入 ai_parse_questions 并展示解析题目
    await page.getByRole('button', { name: 'AI 智能解析' }).last().click();
    await expect(page.getByText('进程调度的基本单位是？')).toBeVisible({ timeout: 5000 });

    // 2. 切换 mock 为扫描件 PDF（仅返回内嵌图片），上传后自动切换为 OCR 识别模式
    await page.evaluate((imgUrl) => {
      const w = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
        };
      };
      const origInvoke = w.__TAURI_INTERNALS__.invoke;
      w.__TAURI_INTERNALS__.invoke = (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'document_extract_bytes') {
          return Promise.resolve({
            format: 'pdf',
            text: '',
            summary: '1 页 · 扫描件（提取 1 张图）',
            pageCount: 1,
            sheetCount: null,
            images: [
              {
                name: 'PDF-第1页-图1.png',
                mimeType: 'image/png',
                dataUrl: imgUrl,
                width: 800,
                height: 1200,
              },
            ],
            warnings: [
              '检测到该 PDF 为扫描件或纯图文档，已自动提取 1 张页面图片供多模态 AI / OCR 识别',
            ],
          });
        }
        return origInvoke(cmd, args);
      };
    }, tinyPngDataUrl);

    const pdfChooserPromise = page.waitForEvent('filechooser');
    await selectBtn.click();
    const pdfChooser = await pdfChooserPromise;
    await pdfChooser.setFiles({
      name: 'scanned-paper.pdf',
      mimeType: 'application/pdf',
      buffer: Buffer.from('%PDF-1.4 mock-scan'),
    });

    await expect(page.getByTestId('desktop-file-tile')).toContainText('scanned-paper.pdf');
    await expect(page.getByTestId('ocr-image-thumb')).toHaveCount(1);
    await expect(page.getByRole('button', { name: /OCR 识别并解析 \(1 张图\)/ })).toBeVisible();
  });

  test('AI 对话通过 + 号菜单上传 Word / PDF / Excel 文档并附带解析文本发送', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-d••••oc',
        hasApiKey: true,
        apiUrl: 'https://api.example.com',
        modelId: 'gpt-4o',
        provider: 'openai',
      },
      document_extract_bytes: {
        format: 'xlsx',
        text: '## 工作表：复习计划（共 2 行）\n\n| 科目 | 重点 |\n| --- | --- |\n| 计网 | TCP 拥塞控制 |',
        summary: '1 个工作表 · 2 行',
        pageCount: null,
        sheetCount: 1,
        images: [],
        warnings: [],
      },
      chat_history_save: {
        id: 22,
        title: '帮我根据表格制定复习节奏',
        messages: [],
        promptId: null,
        createdAt: '2026-12-13 20:30:00',
        updatedAt: '2026-12-13 20:30:00',
      },
      ai_chat: {
        success: true,
        message: '已读取你的 Excel 复习计划表，建议优先攻克 TCP 拥塞控制。',
        content: '已读取你的 Excel 复习计划表，建议优先攻克 TCP 拥塞控制。',
      },
    });

    await page.goto('/#/ai-chat');
    const attachTrigger = page.getByTestId('chat-attach-trigger');
    await expect(attachTrigger).toBeVisible({ timeout: 8000 });

    // 验证 + 菜单明确展示 Word / PDF / Excel 支持文案
    await attachTrigger.click();
    await expect(page.getByRole('menuitem', { name: /Word \/ PDF \/ Excel/ })).toBeVisible();
    await page.keyboard.press('Escape');

    // 上传 Excel 文件，验证自动调用 document_extract_bytes 并显示摘要卡片
    await page.getByTestId('chat-file-input').setInputFiles({
      name: 'study-plan.xlsx',
      mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
      buffer: Buffer.from('PK\x03\x04mock-xlsx-bytes'),
    });

    const fileChip = page.getByTestId('chat-composer-file');
    await expect(fileChip).toHaveCount(1);
    await expect(fileChip).toContainText('study-plan.xlsx');
    await expect(fileChip).toContainText('1 个工作表 · 2 行');

    await page.getByPlaceholder(/可直接问学情/).fill('帮我根据表格制定复习节奏');
    await page.getByRole('button', { name: '发送问题' }).click();
    await expect(page.getByText(/建议优先攻克 TCP 拥塞控制/)).toBeVisible({ timeout: 5000 });

    const extractCalls = await readTauriInvocations(page, 'document_extract_bytes');
    expect(extractCalls.length).toBe(1);
    expect(extractCalls[0].args).toMatchObject({ fileName: 'study-plan.xlsx' });

    const chatCalls = await readTauriInvocations(page, 'ai_chat');
    expect(chatCalls.length).toBe(1);
    const sentMessages = (
      chatCalls[0].args as {
        messages: Array<{ files?: Array<{ name: string; content: string }> }>;
      }
    ).messages;
    expect(sentMessages[0].files?.[0]?.name).toBe('study-plan.xlsx');
    expect(sentMessages[0].files?.[0]?.content).toContain('TCP 拥塞控制');
  });

  test('AI 对话通过 Rust 密钥流式代理 + Vercel AI SDK 逐字流式输出（含思考过程与停止按钮）', async ({
    page,
  }) => {
    await injectTauriSmokeHarness(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-s••••am',
        hasApiKey: true,
        apiUrl: 'https://api.deepseek.com',
        modelId: 'deepseek-reasoner',
        provider: 'deepseek',
      },
      ai_prepare_chat_context: {
        provider: 'openai',
        apiUrl: 'https://api.deepseek.com',
        modelId: 'deepseek-reasoner',
        systemPrompt: '你是 QuestPilot 学习助手',
        contextSummary: {
          enabled: true,
          bankCount: 1,
          totalQuestions: 20,
          wrongCount: 3,
          dueReviewCount: 2,
          matchedQuestionCount: 1,
          focusedBankName: null,
        },
      },
      chat_history_save: {
        id: 31,
        title: '流式讲解 TCP 三次握手',
        messages: [],
        promptId: null,
        createdAt: '2026-12-13 21:20:00',
        updatedAt: '2026-12-13 21:20:00',
      },
    });

    await page.goto('/#/ai-chat');
    await expect(page.getByPlaceholder(/可直接问学情/)).toBeVisible({ timeout: 8000 });

    // 拦截 ai_proxy_stream，经真实 Tauri Channel 分片回传 OpenAI SSE 流
    await page.evaluate(() => {
      const w = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
        };
        __TAURI_RELEASE_SMOKE__: {
          emitChannel: (token: unknown, message: unknown) => void;
        };
      };
      const origInvoke = w.__TAURI_INTERNALS__.invoke;
      const toB64 = (text: string) => {
        const bytes = new TextEncoder().encode(text);
        let bin = '';
        for (const b of bytes) bin += String.fromCharCode(b);
        return btoa(bin);
      };

      w.__TAURI_INTERNALS__.invoke = (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'ai_proxy_stream') {
          void origInvoke(cmd, args);
          const token = args?.onEvent;
          const emit = (msg: unknown) => w.__TAURI_RELEASE_SMOKE__.emitChannel(token, msg);
          return new Promise<null>((resolve) => {
            emit({
              type: 'response',
              status: 200,
              headers: { 'content-type': 'text/event-stream' },
            });
            setTimeout(() => {
              emit({
                type: 'chunk',
                data: toB64(
                  `data: ${JSON.stringify({
                    id: 'stream-chat-1',
                    object: 'chat.completion.chunk',
                    choices: [
                      { index: 0, delta: { reasoning_content: '梳理 SYN / ACK 序列号同步' } },
                    ],
                  })}\n\n`,
                ),
              });
            }, 30);
            setTimeout(() => {
              emit({
                type: 'chunk',
                data: toB64(
                  `data: ${JSON.stringify({
                    id: 'stream-chat-1',
                    object: 'chat.completion.chunk',
                    choices: [{ index: 0, delta: { content: 'TCP 三次握手确保' } }],
                  })}\n\n`,
                ),
              });
            }, 90);
            setTimeout(() => {
              emit({
                type: 'chunk',
                data: toB64(
                  `data: ${JSON.stringify({
                    id: 'stream-chat-1',
                    object: 'chat.completion.chunk',
                    choices: [
                      {
                        index: 0,
                        delta: { content: '双方收发能力均正常。' },
                        finish_reason: 'stop',
                      },
                    ],
                  })}\n\n`,
                ),
              });
              emit({ type: 'chunk', data: toB64('data: [DONE]\n\n') });
              emit({ type: 'end' });
              resolve(null);
            }, 180);
          });
        }
        return origInvoke(cmd, args);
      };
    });

    await page.getByPlaceholder(/可直接问学情/).fill('流式讲解 TCP 三次握手');
    await page.getByRole('button', { name: '发送问题' }).click();

    await expect(page.getByText('TCP 三次握手确保双方收发能力均正常。')).toBeVisible({
      timeout: 8000,
    });

    const proxyCalls = await readTauriInvocations(page, 'ai_proxy_stream');
    expect(proxyCalls.length).toBe(1);
    const req = (
      proxyCalls[0].args as { request: { url: string; headers: Record<string, string> } }
    ).request;
    expect(req.url).toBe('https://api.deepseek.com/v1/chat/completions');
    expect(JSON.stringify(req.headers)).toContain('qp-proxy-managed');
  });

  test('题目导入通过 Vercel AI SDK Output.array + elementStream 逐题流式上屏', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-s••••am',
        hasApiKey: true,
        apiUrl: 'https://api.openai.com/v1',
        modelId: 'gpt-4o-mini',
        provider: 'openai',
      },
      question_bank_get_all: [
        {
          id: 1,
          name: '流式导题库',
          description: '',
          questionCount: 0,
          createdAt: '2026-12-13',
          updatedAt: '2026-12-13',
        },
      ],
      ai_get_runtime_target: {
        provider: 'openai',
        apiUrl: 'https://api.openai.com/v1',
        modelId: 'gpt-4o-mini',
      },
    });

    await page.goto('/#/ai-import');
    await expect(page.getByRole('button', { name: 'AI 智能解析' }).last()).toBeVisible({
      timeout: 8000,
    });

    await page.evaluate(() => {
      const w = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
        };
        __TAURI_RELEASE_SMOKE__: {
          emitChannel: (token: unknown, message: unknown) => void;
        };
      };
      const origInvoke = w.__TAURI_INTERNALS__.invoke;
      const toB64 = (text: string) => {
        const bytes = new TextEncoder().encode(text);
        let bin = '';
        for (const b of bytes) bin += String.fromCharCode(b);
        return btoa(bin);
      };

      w.__TAURI_INTERNALS__.invoke = (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'ai_proxy_stream') {
          void origInvoke(cmd, args);
          const token = args?.onEvent;
          const emit = (msg: unknown) => w.__TAURI_RELEASE_SMOKE__.emitChannel(token, msg);
          const q1 =
            '{"elements":[{"type":"single","content":"流式第1题：HTTPS 默认端口是？","options":[{"id":"A","text":"80"},{"id":"B","text":"443"}],"answer":"B","analysis":"HTTPS 默认 443"},';
          const q2 =
            '{"type":"boolean","content":"流式第2题：UDP 是无连接协议。","answer":"正确","analysis":"UDP 无需握手"}]}';
          return new Promise<null>((resolve) => {
            emit({
              type: 'response',
              status: 200,
              headers: { 'content-type': 'text/event-stream' },
            });
            setTimeout(() => {
              emit({
                type: 'chunk',
                data: toB64(
                  `data: ${JSON.stringify({
                    id: 'stream-imp-1',
                    object: 'chat.completion.chunk',
                    choices: [{ index: 0, delta: { content: q1 } }],
                  })}\n\n`,
                ),
              });
            }, 30);
            setTimeout(() => {
              emit({
                type: 'chunk',
                data: toB64(
                  `data: ${JSON.stringify({
                    id: 'stream-imp-1',
                    object: 'chat.completion.chunk',
                    choices: [{ index: 0, delta: { content: q2 }, finish_reason: 'stop' }],
                  })}\n\n`,
                ),
              });
              emit({ type: 'chunk', data: toB64('data: [DONE]\n\n') });
              emit({ type: 'end' });
              resolve(null);
            }, 120);
          });
        }
        return origInvoke(cmd, args);
      };
    });

    await page
      .locator('textarea')
      .first()
      .fill('1. HTTPS 默认端口是？A.80 B.443 答案：B\n2. UDP 是无连接协议。答案：正确');
    await page.getByRole('button', { name: 'AI 智能解析' }).last().click();

    await expect(page.getByText('流式第1题：HTTPS 默认端口是？')).toBeVisible({ timeout: 8000 });
    await expect(page.getByText('流式第2题：UDP 是无连接协议。')).toBeVisible({ timeout: 8000 });
    await expect(page.getByRole('button', { name: '导入到题库 (2 道)' })).toBeVisible();

    const proxyCalls = await readTauriInvocations(page, 'ai_proxy_stream');
    expect(proxyCalls.length).toBe(1);
  });

  test('设置页支持按需下载 BGE-Small-ZH 本地语义模型（带进度与热切换/删除）', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
    });

    await page.goto('/#/');
    await page.evaluate(() => {
      const w = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
        };
        __TAURI_RELEASE_SMOKE__: { emitChannel: (token: unknown, msg: unknown) => void };
      };
      const origInvoke = w.__TAURI_INTERNALS__.invoke;
      let state = {
        activeBackend: 'ngram',
        modelId: 'qp-local-ngram-v2',
        dimension: 256,
        downloaded: false,
        loaded: false,
        diskSizeBytes: 0,
        expectedSizeBytes: 96267549,
        modelDir: 'C:\\Users\\demo\\models\\bge-small-zh-v1.5',
      };
      let downloadInvokeCount = 0;
      w.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'semantic_model_get_status') return state;
        if (cmd === 'semantic_model_download') {
          downloadInvokeCount += 1;
          (w as unknown as Record<string, unknown>).__semanticDownloadCount = downloadInvokeCount;
          const token = args?.onEvent;
          const emit = (msg: unknown) => w.__TAURI_RELEASE_SMOKE__.emitChannel(token, msg);
          return new Promise((resolve) => {
            emit({
              type: 'progress',
              file: 'model.safetensors',
              downloadedBytes: 48_000_000,
              totalBytes: 96_267_549,
              percent: 50,
              phase: 'downloading',
            });
            (w as unknown as Record<string, unknown>).__completeSemanticDownload = () => {
              state = {
                ...state,
                activeBackend: 'bge-small-zh-v1.5',
                modelId: 'local-bert:BAAI/bge-small-zh-v1.5',
                dimension: 512,
                downloaded: true,
                loaded: true,
                diskSizeBytes: 96_267_549,
              };
              emit({ type: 'completed', status: state });
              resolve(state);
            };
          });
        }
        if (cmd === 'semantic_model_set_backend') {
          const next = String(args?.backend ?? 'ngram');
          state =
            next === 'bge-small-zh-v1.5'
              ? {
                  ...state,
                  activeBackend: 'bge-small-zh-v1.5',
                  modelId: 'local-bert:BAAI/bge-small-zh-v1.5',
                  dimension: 512,
                  loaded: true,
                }
              : {
                  ...state,
                  activeBackend: 'ngram',
                  modelId: 'qp-local-ngram-v2',
                  dimension: 256,
                  loaded: false,
                };
          return state;
        }
        if (cmd === 'semantic_model_delete') {
          state = {
            ...state,
            activeBackend: 'ngram',
            modelId: 'qp-local-ngram-v2',
            dimension: 256,
            downloaded: false,
            loaded: false,
            diskSizeBytes: 0,
          };
          return state;
        }
        return origInvoke(cmd, args);
      };
    });

    await page.getByRole('button', { name: '系统设置' }).click();
    await page.getByRole('button', { name: 'AI API' }).click();

    const card = page.getByTestId('local-semantic-model-card');
    await expect(card).toBeVisible({ timeout: 5000 });
    await expect(page.getByTestId('semantic-backend-badge')).toContainText('轻量哈希 n-gram');

    await card.getByRole('button', { name: /按需下载并启用/ }).click();
    await expect(page.getByTestId('semantic-download-progress')).toContainText('50%', {
      timeout: 5000,
    });

    // 切换标签并关闭设置弹窗后重新进入，下载必须仍在后台继续且进度保持可见
    await page.getByRole('button', { name: '外观' }).click();
    await expect(page.getByTestId('local-semantic-model-card')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: '系统设置' }).click();
    await page.getByRole('button', { name: 'AI API' }).click();
    await expect(page.getByTestId('semantic-download-progress')).toContainText('50%', {
      timeout: 5000,
    });
    expect(
      await page.evaluate(
        () => (window as unknown as Record<string, unknown>).__semanticDownloadCount,
      ),
    ).toBe(1);

    // 关闭设置弹窗期间后台完成下载，应全局弹出完成通知且回到设置页已启用
    await page.keyboard.press('Escape');
    await page.evaluate(() => {
      const fn = (window as unknown as Record<string, unknown>).__completeSemanticDownload as
        | (() => void)
        | undefined;
      fn?.();
    });
    await expect(page.getByText('BGE-Small-ZH 本地语义模型下载校验完成并已启用')).toBeVisible({
      timeout: 5000,
    });

    await page.getByRole('button', { name: '系统设置' }).click();
    await page.getByRole('button', { name: 'AI API' }).click();
    await expect(page.getByTestId('semantic-backend-badge')).toContainText(
      'BGE-Small-ZH (512 维)',
      {
        timeout: 5000,
      },
    );

    await card.getByRole('button', { name: /切回轻量 n-gram/ }).click();
    await expect(page.getByTestId('semantic-backend-badge')).toContainText('轻量哈希 n-gram', {
      timeout: 5000,
    });

    await card.getByRole('button', { name: '删除权重' }).click();
    await page.getByRole('button', { name: '确认删除' }).click();
    await expect(card.getByRole('button', { name: /按需下载并启用/ })).toBeVisible({
      timeout: 5000,
    });
  });

  test('AI 对话按需触发本地题库 Tool Calling（检索原题并展示工具调用轨迹）', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-t••••ol',
        hasApiKey: true,
        apiUrl: 'https://api.deepseek.com',
        modelId: 'deepseek-v4-flash',
        provider: 'deepseek',
      },
      ai_prepare_chat_context: {
        provider: 'openai',
        apiUrl: 'https://api.deepseek.com',
        modelId: 'deepseek-v4-flash',
        systemPrompt: '你是 QuestPilot 学习助手，已配备本地只读题库工具',
        contextSummary: {
          enabled: true,
          bankCount: 2,
          totalQuestions: 272,
          wrongCount: 0,
          dueReviewCount: 0,
          matchedQuestionCount: 0,
          focusedBankName: null,
        },
      },
      ai_tool_search_questions: {
        query: '双边滤波',
        engine: 'qp-local-ngram-v2',
        totalReturned: 1,
        items: [
          {
            id: 505,
            bankId: 14,
            bankName: '计算机视觉',
            type: 'single',
            content: '下列哪种滤波器在去噪的同时能较好地保持边缘信息？',
            options: ['A. 均值滤波', 'B. 高斯滤波', 'C. 双边滤波', 'D. 方框滤波'],
            answer: 'C',
            analysis: null,
            hasAnalysis: false,
            similarity: 0.91,
          },
        ],
      },
      chat_history_save: {
        id: 42,
        title: '查双边滤波原题',
        messages: [],
        promptId: null,
        createdAt: '2026-12-14 13:40:00',
        updatedAt: '2026-12-14 13:40:00',
      },
    });

    await page.goto('/#/ai-chat');
    await expect(page.getByPlaceholder(/可直接问学情/)).toBeVisible({ timeout: 8000 });

    await page.evaluate(() => {
      const w = window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
        };
        __TAURI_RELEASE_SMOKE__: {
          emitChannel: (token: unknown, message: unknown) => void;
        };
      };
      const origInvoke = w.__TAURI_INTERNALS__.invoke;
      const toB64 = (text: string) => {
        const bytes = new TextEncoder().encode(text);
        let bin = '';
        for (const b of bytes) bin += String.fromCharCode(b);
        return btoa(bin);
      };
      let proxyRound = 0;

      w.__TAURI_INTERNALS__.invoke = (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === 'ai_proxy_stream') {
          void origInvoke(cmd, args);
          proxyRound += 1;
          const currentRound = proxyRound;
          const token = args?.onEvent;
          const emit = (msg: unknown) => w.__TAURI_RELEASE_SMOKE__.emitChannel(token, msg);

          return new Promise<null>((resolve) => {
            emit({
              type: 'response',
              status: 200,
              headers: { 'content-type': 'text/event-stream' },
            });
            if (currentRound === 1) {
              setTimeout(() => {
                emit({
                  type: 'chunk',
                  data: toB64(
                    `data: ${JSON.stringify({
                      id: 'tool-round-1',
                      object: 'chat.completion.chunk',
                      choices: [
                        {
                          index: 0,
                          delta: {
                            role: 'assistant',
                            tool_calls: [
                              {
                                index: 0,
                                id: 'call_e2e_505',
                                type: 'function',
                                function: {
                                  name: 'search_questions',
                                  arguments: '{"query":"双边滤波"}',
                                },
                              },
                            ],
                          },
                        },
                      ],
                    })}\n\n` +
                      `data: ${JSON.stringify({
                        id: 'tool-round-1',
                        object: 'chat.completion.chunk',
                        choices: [{ index: 0, delta: {}, finish_reason: 'tool_calls' }],
                      })}\n\n` +
                      'data: [DONE]\n\n',
                  ),
                });
                emit({ type: 'end' });
                resolve(null);
              }, 25);
            } else {
              setTimeout(() => {
                emit({
                  type: 'chunk',
                  data: toB64(
                    `data: ${JSON.stringify({
                      id: 'tool-round-2',
                      object: 'chat.completion.chunk',
                      choices: [
                        {
                          index: 0,
                          delta: {
                            role: 'assistant',
                            content:
                              '已查到 [题目#505]：答案是 C（双边滤波），通过空间与像素双权重保边。',
                          },
                          finish_reason: 'stop',
                        },
                      ],
                    })}\n\n` + 'data: [DONE]\n\n',
                  ),
                });
                emit({ type: 'end' });
                resolve(null);
              }, 25);
            }
          });
        }
        return origInvoke(cmd, args);
      };
    });

    await page.getByPlaceholder(/可直接问学情/).fill('题库里有没有关于双边滤波的题？');
    await page.getByPlaceholder(/可直接问学情/).press('Enter');

    await expect(page.getByText(/已查到 \[题目#505\]/)).toBeVisible({ timeout: 8000 });
    const traceSummary = page.getByTestId('chat-tool-traces-done');
    await expect(traceSummary).toContainText('已实时查阅本地题库（1 次调用）');

    const toolCalls = await readTauriInvocations(page, 'ai_tool_search_questions');
    expect(toolCalls).toHaveLength(1);
    expect(toolCalls[0].args).toMatchObject({ query: '双边滤波' });
  });

  test('学习通 DOM 提取脚本在真实 Chromium 中准确提取新旧版作业、嵌套 iframe、图片占位、未公开答案与字体混淆警告', async ({
    page,
  }) => {
    const scriptPath = path.resolve(
      process.cwd(),
      'apps/desktop/src-tauri/src/commands/web_collector_extract.js',
    );
    const extractScript = fs.readFileSync(scriptPath, 'utf8');

    const samplePng =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADklEQVR4nGOoQAIMxHEASVIWgdx3xewAAAAASUVORK5CYII=';
    await page.setContent(`
      <!doctype html>
      <html>
        <head>
          <title>计算机视觉 · 第三章作业详情</title>
          <style>.font-cxsecret { font-family: 'cxsecret'; }</style>
        </head>
        <body>
          <div class="mark_table">
            <div class="questionLi">
              <h3 class="mark_name">1. <span class="colorShallow">(单选题, 2.0分)</span> 如图所示哪种滤波器可保边去噪？<img src="${samplePng}" alt="双边滤波图" /><img class="marking_dui" src="${samplePng}" alt="正确" /></h3>
              <ul class="mark_letter">
                <li>A. 均值滤波</li>
                <li>B. 双边滤波</li>
              </ul>
              <div class="mark_answer">
                <span class="colorGreen">正确答案：B</span>
                <div class="analysis">答案解析：双边滤波结合空间与灰度权重。</div>
              </div>
            </div>
            <div class="questionLi">
              <h3 class="mark_name">2. <span class="colorShallow">(填空题, 4.0分)</span> Canny 包含 ___ 抑制和 ___ 连接。</h3>
              <div class="mark_answer">
                <span class="colorGreen">正确答案：(1) 非极大值\n(2) 双阈值</span>
              </div>
            </div>
            <div class="questionLi">
              <h3 class="mark_name">3. <span class="colorShallow">(单选题, 2.0分)</span> 未公开答案且学生答错的题</h3>
              <ul class="mark_letter">
                <li>A. 错误作答</li>
                <li>B. 真实答案</li>
              </ul>
              <div class="mark_answer">
                <span class="colorDeep">我的答案：A</span>
                <span class="marking_cuo">×</span>
              </div>
            </div>
          </div>
          <iframe id="inner-quiz" srcdoc="
            <div class='questionLi'>
              <h3 class='mark_name'>4. <span class='colorShallow'>(判断题)</span> 霍夫变换可检测直线。</h3>
              <div class='mark_answer'><span class='colorGreen'>正确答案：√</span></div>
            </div>
          "></iframe>
        </body>
      </html>
    `);

    const v2Result = (await page.evaluate(extractScript)) as {
      ok: boolean;
      strategy: string;
      hasFontObfuscation: boolean;
      images: Array<{ index: number; alt: string; inlineDataUrl: string | null }>;
      questions: Array<{
        type: string;
        content: string;
        options: Array<{ id: string; text: string }>;
        answer: string;
        analysis: string;
        answerUncertain: boolean;
        imageCount: number;
      }>;
    };

    expect(v2Result.ok).toBe(true);
    expect(v2Result.strategy).toBe('chaoxing_v2');
    expect(v2Result.hasFontObfuscation).toBe(true);
    expect(v2Result.images).toHaveLength(1);
    expect(v2Result.images[0].alt).toBe('双边滤波图');
    expect(v2Result.questions).toHaveLength(4);
    expect(v2Result.questions[0]).toMatchObject({
      type: 'single',
      answer: 'B',
      analysis: '双边滤波结合空间与灰度权重。',
      answerUncertain: false,
      imageCount: 1,
    });
    expect(v2Result.questions[0].content).toContain('[[QP_IMG:0]]');
    expect(v2Result.questions[1]).toMatchObject({
      type: 'fill',
      answer: '非极大值|双阈值',
      answerUncertain: false,
    });
    expect(v2Result.questions[2]).toMatchObject({
      type: 'single',
      answer: '',
      answerUncertain: true,
    });
    expect(v2Result.questions[3]).toMatchObject({
      type: 'boolean',
      answer: '正确',
    });

    await page.setContent(`
      <!doctype html>
      <html>
        <body>
          <div class="TiMu">
            <div class="Zy_TItle"><div class="clearfix">1. 【单选题】卷积核尺寸越大感受野如何变化？</div></div>
            <ul class="Zy_ulTop">
              <li>A. 变大</li>
              <li>B. 变小</li>
            </ul>
            <div class="Py_answer">正确答案：A</div>
            <div class="Py_tk">解析：大卷积核覆盖更多像素。</div>
          </div>
        </body>
      </html>
    `);

    const v1Result = (await page.evaluate(extractScript)) as {
      ok: boolean;
      strategy: string;
      questions: Array<{ type: string; content: string; answer: string; analysis: string }>;
    };
    expect(v1Result.ok).toBe(true);
    expect(v1Result.strategy).toBe('chaoxing_v1');
    expect(v1Result.questions).toHaveLength(1);
    expect(v1Result.questions[0]).toMatchObject({
      type: 'single',
      content: '卷积核尺寸越大感受野如何变化？',
      answer: 'A',
      analysis: '大卷积核覆盖更多像素。',
    });
  });

  test('题目导入支持「网页采集」打开学习通、预览带图题目、跨作业追加去重并批量入库', async ({
    page,
  }) => {
    const tinyPng =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==';

    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [
        {
          id: 14,
          name: '计算机视觉',
          description: 'CV 作业题库',
          questionCount: 2,
          createdAt: '2026-12-14 00:00:00',
          updatedAt: '2026-12-14 00:00:00',
        },
      ],
      question_create_batch: { success: 3, failed: 0, errors: [] },
    });

    await page.addInitScript((imgDataUrl: string) => {
      const internals = (
        window as unknown as {
          __TAURI_INTERNALS__?: {
            invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      if (!internals) return;
      const origInvoke = internals.invoke;
      let extractRound = 0;
      internals.invoke = async (cmd, args) => {
        if (cmd === 'web_collector_extract') {
          extractRound += 1;
          if (extractRound === 1) {
            return {
              url: 'https://mooc1.chaoxing.com/mooc2/work/view?workId=1',
              title: '计算机视觉 · 作业 1',
              detectedSite: 'chaoxing',
              strategy: 'chaoxing_v2',
              questions: [
                {
                  type: 'single',
                  content: `如图所示滤波器中哪项能保边？\n![滤波图](${imgDataUrl})`,
                  options: [
                    { id: 'A', text: '均值滤波' },
                    { id: 'B', text: '双边滤波' },
                  ],
                  answer: 'B',
                  analysis: '双边滤波保边去噪',
                  answerUncertain: false,
                  imageCount: 1,
                },
                {
                  type: 'boolean',
                  content: '图像直方图不含空间位置信息。',
                  options: [],
                  answer: '正确',
                  analysis: '',
                  answerUncertain: false,
                  imageCount: 0,
                },
              ],
              rawPageText: '1. 哪种滤波器能保边？',
              warnings: [],
              hasFontObfuscation: false,
              crossOriginFrameUrls: [],
              localizedImageCount: 1,
              failedImageCount: 0,
            };
          }
          return {
            url: 'https://mooc1.chaoxing.com/mooc2/work/view?workId=2',
            title: '计算机视觉 · 作业 2',
            detectedSite: 'chaoxing',
            strategy: 'chaoxing_v2',
            questions: [
              {
                type: 'boolean',
                content: '图像直方图不含空间位置信息。',
                options: [],
                answer: '正确',
                analysis: '',
                answerUncertain: false,
                imageCount: 0,
              },
              {
                type: 'single',
                content: 'StereoBM 的 numDisparities 必须为多少的倍数？',
                options: [
                  { id: 'A', text: '8' },
                  { id: 'B', text: '16' },
                ],
                answer: 'B',
                analysis: '',
                answerUncertain: false,
                imageCount: 0,
              },
            ],
            rawPageText: 'StereoBM 题干',
            warnings: [],
            hasFontObfuscation: false,
            crossOriginFrameUrls: [],
            localizedImageCount: 0,
            failedImageCount: 0,
          };
        }
        return origInvoke(cmd, args);
      };
    }, tinyPng);

    await page.goto('/#/ai-import');
    await page.getByRole('button', { name: '网页采集' }).click();
    await expect(page.getByText('学习通 / PTA 网页采集导入')).toBeVisible();
    await expect(page.getByTestId('web-collector-open-pta')).toBeVisible();

    await page.getByTestId('web-collector-open-chaoxing').click();
    await expect(page.getByText('已连接学习通')).toBeVisible();

    await page.getByTestId('web-collector-extract-btn').click();
    await expect(page.getByText('解析结果 (2 道题目)')).toBeVisible();
    await expect(page.getByAltText('滤波图')).toBeVisible();

    await page.getByAltText('滤波图').click();
    await expect(page.getByRole('dialog', { name: '放大查看题目图片' })).toBeVisible();
    await page.getByRole('button', { name: '关闭大图预览' }).click();
    await expect(page.getByRole('dialog', { name: '放大查看题目图片' })).toBeHidden();

    await page.getByTestId('web-collector-append-btn').click();
    await expect(page.getByText('解析结果 (3 道题目)')).toBeVisible();
    await expect(page.getByText(/去重 1 题/)).toBeVisible();

    await page.getByRole('button', { name: /导入到题库 \(3 道\)/ }).click();
    const importCalls = await readTauriInvocations(page, 'question_create_batch');
    expect(importCalls).toHaveLength(1);
    expect(importCalls[0].args.bankId).toBe(14);
    expect((importCalls[0].args.questions as unknown[]).length).toBe(3);
  });

  test('看板 BKT 掌握度支持后台自动归纳、按题库筛选与弹窗内增改及开关控制', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: [MOCK_BANK],
      stats_get_dashboard: {
        totalQuestions: 2,
        todayQuestions: 2,
        weekQuestions: 2,
        typeDistribution: [{ type: 'single', count: 2 }],
      },
      stats_get_type_distribution: [{ type: 'single', count: 2 }],
      knowledge_point_get_bank_overview: {
        bankId: 1,
        totalQuestions: 2,
        linkedQuestions: 2,
        unlinkedQuestions: 0,
        manualPointCount: 1,
        autoAiPointCount: 2,
        autoLocalPointCount: 0,
      },
      knowledge_point_get_mastery: [
        {
          kpId: 1,
          bankId: 1,
          name: '传输层协议',
          source: 'auto_ai',
          pMastered: 0.82,
          evidenceCount: 5,
          questionCount: 2,
          updatedAt: '2026-12-08 00:00:00',
        },
        {
          kpId: 2,
          bankId: 1,
          name: '路由算法',
          source: 'manual',
          pMastered: 0.45,
          evidenceCount: 3,
          questionCount: 1,
          updatedAt: '2026-12-08 00:00:00',
        },
        {
          kpId: 3,
          bankId: 1,
          name: '应用层安全',
          source: 'auto_local',
          pMastered: 0.2,
          evidenceCount: 0,
          questionCount: 1,
          updatedAt: '2026-12-08 00:00:00',
        },
      ],
      knowledge_point_create: {
        id: 4,
        bankId: 1,
        name: '数据链路层',
        parentId: null,
        source: 'manual',
        createdAt: '2026-12-08 00:00:00',
      },
      knowledge_point_rename: {
        id: 1,
        bankId: 1,
        name: 'TCP 与 UDP',
        parentId: null,
        source: 'manual',
        createdAt: '2026-12-08 00:00:00',
      },
      settings_get_auto_knowledge_ai_enabled: true,
      settings_set_auto_knowledge_ai_enabled: false,
    });

    await page.goto('/#/dashboard');
    await expect(page.getByText('知识点掌握度（BKT 模型）')).toBeVisible({ timeout: 8000 });

    const manageBtn = page.getByTestId('bkt-manage-btn');
    await expect(manageBtn).toBeVisible();
    await manageBtn.click();

    await expect(page.getByRole('heading', { name: '调整知识点分类' })).toBeVisible({
      timeout: 5000,
    });
    await expect(page.getByText('AI 自动')).toBeVisible();
    await expect(page.getByText('本地聚类')).toBeVisible();
    await expect(page.getByText('未练习')).toBeVisible();

    // 新增手动知识点
    await page.getByTestId('kp-create-input').fill('数据链路层');
    await page.getByTestId('kp-create-btn').click();
    const createCalls = await readTauriInvocations(page, 'knowledge_point_create');
    expect(createCalls).toHaveLength(1);
    expect(createCalls[0].args).toMatchObject({ bankId: 1, name: '数据链路层' });

    // 内联重命名
    await page.getByRole('button', { name: '重命名 传输层协议' }).click();
    await page.getByTestId('kp-rename-input').fill('TCP 与 UDP');
    await page.getByTestId('kp-rename-confirm').click();
    const renameCalls = await readTauriInvocations(page, 'knowledge_point_rename');
    expect(renameCalls).toHaveLength(1);
    expect(renameCalls[0].args).toMatchObject({ id: 1, name: 'TCP 与 UDP' });

    // 关闭后台 AI 自动归纳开关
    await page.getByTestId('kp-auto-ai-toggle').click();
    const toggleCalls = await readTauriInvocations(page, 'settings_set_auto_knowledge_ai_enabled');
    expect(toggleCalls).toHaveLength(1);
    expect(toggleCalls[0].args).toMatchObject({ enabled: false });
  });
});
