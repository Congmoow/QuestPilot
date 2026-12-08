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
    await expect(page.getByText('知识点掌握度（BKT 模型）')).toBeVisible();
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

    // 1. 本地语义查重
    await page.getByRole('button', { name: '查重去重' }).click();
    await page.getByRole('button', { name: /本地语义查重/ }).click();
    await expect(page.getByText(/本地语义相似度 89%/)).toBeVisible({ timeout: 5000 });
    await page.keyboard.press('Escape');

    // 2. 离线组卷排版预览（Typst 源码切换）
    await page.getByRole('button', { name: /组卷排版/ }).click();
    await page.getByRole('button', { name: '实时预览' }).click();
    await expect(page.getByText(/排版预览（共 1 题）/)).toBeVisible({ timeout: 5000 });
    await page.getByRole('button', { name: 'Typst 源码' }).click();
    await expect(page.getByText(/QuestPilot v3 Offline Typeset Engine/)).toBeVisible();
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
});
