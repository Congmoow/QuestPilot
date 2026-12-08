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

  test('AI / JSON / TOML 三个模式均显示选择文件按钮且可加载解析文件', async ({ page }) => {
    await page.goto('/#/ai-import');

    // AI 智能解析模式显示选择文件按钮
    const selectBtn = page.getByRole('button', { name: '选择文件' });
    await expect(selectBtn).toBeVisible({ timeout: 5000 });

    // 切换至 JSON 批量导入模式并选择 JSON 文件
    await page.getByRole('button', { name: 'JSON 批量导入' }).click();
    await expect(selectBtn).toBeVisible();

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

    // 切换至 TOML 批量导入模式并选择 TOML 文件
    await page.getByRole('button', { name: 'TOML 批量导入' }).click();
    await expect(selectBtn).toBeVisible();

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
  });
});
