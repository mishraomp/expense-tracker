import { test, expect, type Page } from '@playwright/test';
import { signIn } from './helpers/auth';
import { createExpense, deleteExpense, openExpense } from './helpers/fixtures';

// A real upload needs Google Drive, so these tests stop before a file is stored.
test.describe('Expense attachments', () => {
  let description: string;

  /** The upload widget sits in a section of the edit dialog that starts closed. */
  async function openAttachments(page: Page) {
    const dialog = await openExpense(page, description);
    await dialog.getByRole('button', { name: /^Attachments/ }).click();
    return dialog;
  }

  test.beforeEach(async ({ page }) => {
    await signIn(page);
    ({ description } = await createExpense(page));
  });

  test.afterEach(async ({ page }) => {
    await page.reload();
    await deleteExpense(page, description);
  });

  test('a chosen file is listed and can be removed again', async ({ page }) => {
    const dialog = await openAttachments(page);
    await dialog.getByLabel('File input').setInputFiles({
      name: 'test-receipt.png',
      mimeType: 'image/png',
      buffer: Buffer.from('not a real picture'),
    });

    const chosen = dialog.getByRole('list', { name: 'Selected files' });
    await expect(chosen).toContainText('test-receipt.png');
    await chosen.getByRole('button', { name: 'Remove test-receipt.png' }).click();
    await expect(chosen).toHaveCount(0);
  });

  test('a file type that is not allowed is marked as an error', async ({ page }) => {
    const dialog = await openAttachments(page);
    await dialog.getByLabel('File input').setInputFiles({
      name: 'notes.txt',
      mimeType: 'text/plain',
      buffer: Buffer.from('notes'),
    });

    await expect(dialog.getByRole('list', { name: 'Selected files' })).toContainText(
      'is not allowed',
    );
  });
});
