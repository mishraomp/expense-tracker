import { Page, expect } from '@playwright/test';

export async function signIn(page: Page) {
  const username = process.env.E2E_USERNAME;
  const password = process.env.E2E_PASSWORD;
  if (!username || !password) {
    throw new Error('Set E2E_USERNAME and E2E_PASSWORD to a test user. See frontend/README.md');
  }

  await page.goto('/');
  await page.getByLabel('Email').fill(username);
  await page.getByLabel('Password').fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();

  // The index route shows the expenses page
  await expect(page.getByRole('heading', { name: 'Expenses', exact: true })).toBeVisible({
    timeout: 30000,
  });
}
