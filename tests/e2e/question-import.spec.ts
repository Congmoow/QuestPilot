import { test, expect } from '@playwright/test';
import { injectTauriMock } from './helpers/tauri-mock';

test.describe('题目导入 — 统一文件选择与解析', () => {
  test.beforeEach(async ({ page }) => {
    await injectTauriMock(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: 'sk-t••••cdef',
        hasApiKey: true,
        apiUrl: 'https://api.openai.com/v1',
        modelId: 'gpt-4o-mini',
        provider: 'openai',
      },
      question_bank_get_all: [
        {
          id: 1,
          name: '算法复习题库',
          description: '',
          questionCount: 0,
          createdAt: '2026-01-01',
          updatedAt: '2026-01-01',
        },
      ],
    });
  });

  test('AI 智能解析统一入口直接识别并本地解析 JSON 与 TOML 文件', async ({ page }) => {
    await page.goto('/#/ai-import');

    // 页面不再保留独立的 JSON / TOML 批量导入页签
    await expect(page.getByRole('button', { name: 'JSON 批量导入' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'TOML 批量导入' })).toHaveCount(0);

    // 在 AI 智能解析中直接选择 JSON 文件，自动本地解析
    const selectBtn = page.getByRole('button', { name: '选择文件' });
    await expect(selectBtn).toBeVisible({ timeout: 5000 });

    const jsonChooserPromise = page.waitForEvent('filechooser');
    await selectBtn.click();
    const jsonChooser = await jsonChooserPromise;
    await jsonChooser.setFiles({
      name: 'sample.json',
      mimeType: 'application/json',
      buffer: Buffer.from(
        JSON.stringify([
          {
            题型: '判断题',
            题目: '二分查找要求数组有序。',
            答案: '正确',
          },
        ]),
        'utf-8',
      ),
    });

    await expect(page.getByText('sample.json')).toBeVisible({ timeout: 5000 });
    await expect(page.getByText('二分查找要求数组有序。', { exact: true })).toBeVisible({
      timeout: 5000,
    });
    await expect(page.getByRole('button', { name: '本地解析 JSON' })).toBeVisible();

    // 在同一入口继续选择 TOML 文件，自动本地解析替换
    const tomlChooserPromise = page.waitForEvent('filechooser');
    await selectBtn.click();
    const tomlChooser = await tomlChooserPromise;
    await tomlChooser.setFiles({
      name: 'sample.toml',
      mimeType: 'text/plain',
      buffer: Buffer.from(
        `[[questions]]\ntype = "判断题"\ncontent = "栈遵循后进先出原则。"\nanswer = "正确"\n`,
        'utf-8',
      ),
    });

    await expect(page.getByText('sample.toml')).toBeVisible({ timeout: 5000 });
    await expect(page.getByText('栈遵循后进先出原则。', { exact: true })).toBeVisible({
      timeout: 5000,
    });
    await expect(page.getByRole('button', { name: '本地解析 TOML' })).toBeVisible();
  });

  test('未配置 API Key 时仍可在统一入口直接本地解析粘贴的 JSON 题目', async ({ page }) => {
    await injectTauriMock(page, {
      settings_get_api_config: {
        apiKey: '',
        apiKeyPreview: '',
        hasApiKey: false,
        apiUrl: '',
        modelId: '',
        provider: 'openai',
      },
    });
    await page.goto('/#/ai-import');

    await expect(page.getByText('未配置 API Key（AI 识别暂不可用）')).toBeVisible();
    await page.locator('textarea').fill(
      JSON.stringify([
        {
          题型: '判断题',
          题目: '无 API Key 时也能本地解析 JSON。',
          答案: '正确',
        },
      ]),
    );

    const parseJsonBtn = page.getByRole('button', { name: '本地解析 JSON' });
    await expect(parseJsonBtn).toBeEnabled();
    await parseJsonBtn.click();
    await expect(page.getByText('无 API Key 时也能本地解析 JSON。', { exact: true })).toBeVisible();
  });
});
