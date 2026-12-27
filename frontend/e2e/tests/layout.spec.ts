import { test, expect } from '@playwright/test';
import { signIn } from './helpers/auth';

const pages = ['/', '/incomes', '/reports', '/budgets', '/categories', '/tags', '/import'];

test.describe('Layout and theme', () => {
  test.beforeEach(async ({ page }) => {
    await signIn(page);
  });

  test('no page scrolls sideways', async ({ page }) => {
    for (const path of pages) {
      await page.goto(path);
      await page.waitForLoadState('networkidle');
      const extra = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(extra, path).toBeLessThanOrEqual(0);
    }
  });

  test('the dark mode choice is kept after a reload', async ({ page, isMobile }) => {
    if (isMobile) await page.getByRole('button', { name: /navigation|menu/i }).click();
    const toggle = page.getByRole('switch', { name: 'Dark mode' });
    await expect(toggle).not.toBeChecked();
    await toggle.click();
    await expect(toggle).toBeChecked();

    await page.reload();
    if (isMobile) await page.getByRole('button', { name: /navigation|menu/i }).click();
    await expect(toggle).toBeChecked();
  });
});
