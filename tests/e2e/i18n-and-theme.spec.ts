import { expect, test } from '@playwright/test';
import { injectTauriSmokeHarness, readTauriInvocations } from './helpers/tauri-mock';

const MOCK_BANKS = [
  {
    id: 1,
    name: '虚拟化压测题库',
    description: '用于验证 TanStack Virtual 题目列表渲染',
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
    questionCount: 25,
  },
];

const MOCK_QUESTIONS = Array.from({ length: 25 }, (_, index) => ({
  id: index + 1,
  bankId: 1,
  type: 'single',
  content: `虚拟列表验证题目 #${index + 1}：什么是 Rust 所有权？`,
  options: [
    { id: 'A', text: '编译期内存安全机制' },
    { id: 'B', text: '运行时垃圾回收' },
  ],
  answer: 'A',
  analysis: '所有权在编译期确保内存安全，无 GC 停顿。',
  tags: null,
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
}));

test.describe('M4 双语切换、主题切换与虚拟列表验证', () => {
  test('设置页外观可实时切换中英文并持久化到 Tauri IPC', async ({ page }) => {
    await injectTauriSmokeHarness(page);

    await page.goto('/#/settings?tab=appearance');

    // 默认应为简体中文
    const mainSidebar = page.locator('aside').first();
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN');
    await expect(mainSidebar.getByText('首页', { exact: true })).toBeVisible();
    await expect(page.locator('button[title="最小化"]')).toBeVisible();

    // 切换到 English
    await page.getByRole('button', { name: 'English', exact: true }).click();

    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(mainSidebar.getByText('Dashboard', { exact: true })).toBeVisible();
    await expect(mainSidebar.getByText('Question Bank', { exact: true })).toBeVisible();
    await expect(mainSidebar.getByText('Practice', { exact: true })).toBeVisible();
    await expect(mainSidebar.getByText('Wrong Book', { exact: true })).toBeVisible();
    await expect(
      page.getByRole('dialog').getByRole('button', { name: 'Wrong Book' }),
    ).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Appearance', exact: true })).toBeVisible();
    await expect(page.getByText('Color Theme', { exact: true })).toBeVisible();
    await expect(page.locator('button[title="Minimize"]')).toBeVisible();
    await expect(page.locator('button[title="Maximize"]')).toBeVisible();
    await expect(page.locator('button[title="Close"]')).toBeVisible();

    await expect(await readTauriInvocations(page, 'settings_set_locale')).toContainEqual(
      expect.objectContaining({
        command: 'settings_set_locale',
        args: { locale: 'en' },
      }),
    );

    // 切回简体中文
    await page.getByRole('button', { name: '简体中文', exact: true }).click();

    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN');
    await expect(mainSidebar.getByText('首页', { exact: true })).toBeVisible();
    await expect(page.locator('button[title="最小化"]')).toBeVisible();
    await expect(await readTauriInvocations(page, 'settings_set_locale')).toContainEqual(
      expect.objectContaining({
        command: 'settings_set_locale',
        args: { locale: 'zh-CN' },
      }),
    );
  });

  test('设置页外观切换深色与浅色主题会更新 html.dark 并持久化', async ({ page }) => {
    await injectTauriSmokeHarness(page);

    await page.goto('/#/settings?tab=appearance');

    await page.getByRole('button', { name: '深色', exact: true }).click();
    await expect(page.locator('html')).toHaveClass(/\bdark\b/);
    await expect(await readTauriInvocations(page, 'settings_set_theme')).toContainEqual(
      expect.objectContaining({
        command: 'settings_set_theme',
        args: { theme: 'dark' },
      }),
    );

    await page.getByRole('button', { name: '浅色', exact: true }).click();
    await expect(page.locator('html')).not.toHaveClass(/\bdark\b/);
    await expect(await readTauriInvocations(page, 'settings_set_theme')).toContainEqual(
      expect.objectContaining({
        command: 'settings_set_theme',
        args: { theme: 'light' },
      }),
    );
  });

  test('题库预览使用虚拟列表渲染大批量题目且 URL 查询参数生效', async ({ page }) => {
    await injectTauriSmokeHarness(page, {
      question_bank_get_all: MOCK_BANKS,
      question_get_by_bank_id: {
        data: MOCK_QUESTIONS,
        total: MOCK_QUESTIONS.length,
        page: 1,
        pageSize: 25,
        totalPages: 1,
      },
    });

    await page.goto('/#/question-preview?bankId=1&page=1');

    // 首屏虚拟化项立即可见，无运行时错误
    await expect(page.getByText('虚拟列表验证题目 #1：什么是 Rust 所有权？')).toBeVisible({
      timeout: 5000,
    });
    await expect(page.locator('body')).not.toContainText('Error');

    // 确认已虚拟化：首屏仅渲染可见区及 overscan 的少量题目，而非一次性全量 25 题
    const initialArticleCount = await page.locator('article').count();
    expect(initialArticleCount).toBeGreaterThan(0);
    expect(initialArticleCount).toBeLessThan(25);

    // 滚动主容器到底部后，尾部虚拟化项可见
    const mainScroller = page.locator('[data-scroll-container="main"]');
    await mainScroller.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    await expect(page.getByText('虚拟列表验证题目 #25：什么是 Rust 所有权？')).toBeVisible({
      timeout: 5000,
    });
  });
});
