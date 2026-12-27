import { Page, expect } from '@playwright/test';

/** Every expense needs a category, a subcategory, a description and a tag. */
export const E2E_TAG = 'e2e';
export const E2E_SUBCATEGORY = 'E2E Subcategory';

export interface ExpenseFixture {
  amount: string;
  description: string;
}

let expenseCounter = 0;

/** The API refuses two expenses with the same date, amount and description. */
export function generateTestExpense(): ExpenseFixture {
  const stamp = `${Date.now()}_${++expenseCounter}`;
  const cents = String(expenseCounter % 100).padStart(2, '0');
  return { amount: `${(Date.now() % 900) + 1}.${cents}`, description: `E2E Test ${stamp}` };
}

/** Today in local time, which is what the date filter of the page uses. */
function today(): string {
  return new Date().toLocaleDateString('en-CA');
}

/** Makes sure the signed-in test user has the tag and subcategory the tests pick. */
export async function ensureClassification(page: Page): Promise<string> {
  const headers = { Origin: new URL(page.url()).origin };
  const read = async (url: string) => {
    const response = await page.request.get(url, { headers });
    expect(response.ok(), `GET ${url}`).toBeTruthy();
    const body = await response.json();
    return (Array.isArray(body) ? body : body.data) as { id: string; name: string }[];
  };
  const create = async (url: string, data: object) => {
    const response = await page.request.post(url, { headers, data });
    expect(response.ok(), `POST ${url}: ${await response.text()}`).toBeTruthy();
  };

  const [category] = await read('/api/v1/categories');
  const subcategories = await read(`/api/v1/subcategories?categoryId=${category.id}`);
  if (!subcategories.some((s) => s.name === E2E_SUBCATEGORY)) {
    await create('/api/v1/subcategories', { categoryId: category.id, name: E2E_SUBCATEGORY });
  }
  const tags = await read('/api/v1/tags');
  if (!tags.some((t) => t.name === E2E_TAG)) {
    await create('/api/v1/tags', { name: E2E_TAG });
  }
  return category.name;
}

export function expenseRow(page: Page, description: string) {
  return page.locator('tbody tr', { hasText: description });
}

export async function createExpense(
  page: Page,
  expense: ExpenseFixture = generateTestExpense(),
): Promise<ExpenseFixture> {
  const category = await ensureClassification(page);
  await page.reload();
  await page.getByRole('button', { name: 'Add Expense' }).first().click();

  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Expense amount').fill(expense.amount);
  await dialog.getByLabel('Expense date').fill(today());
  await dialog.getByLabel('Expense category').selectOption({ label: category });
  await dialog.getByLabel('Subcategory *').selectOption({ label: E2E_SUBCATEGORY });
  await dialog.getByLabel('Expense description').fill(expense.description);
  await dialog.getByRole('combobox').filter({ hasText: 'Add tags...' }).click();
  await dialog.getByRole('option', { name: E2E_TAG, exact: true }).click();
  await dialog.getByRole('button', { name: 'Add Expense', exact: true }).click();

  await expect(dialog).toBeHidden();
  await expect(expenseRow(page, expense.description)).toBeVisible();
  return expense;
}

export async function openExpense(page: Page, description: string) {
  await expenseRow(page, description).locator('td').first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByLabel('Expense amount')).toBeVisible();
  return dialog;
}

export async function editExpense(
  page: Page,
  currentDescription: string,
  newData: ExpenseFixture,
): Promise<ExpenseFixture> {
  const dialog = await openExpense(page, currentDescription);
  await dialog.getByLabel('Expense amount').fill(newData.amount);
  await dialog.getByLabel('Expense description').fill(newData.description);
  await dialog.getByRole('button', { name: 'Update Expense' }).click();
  await expect(dialog).toBeHidden();
  return newData;
}

export async function deleteExpense(page: Page, description: string): Promise<void> {
  const row = expenseRow(page, description);
  await row.getByRole('button', { name: /delete expense/i }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete Expense' }).click();
  await expect(row).toHaveCount(0);
}

/** Removes what earlier runs left behind, so that new rows stay on the first page. */
export async function cleanupTestExpenses(page: Page): Promise<void> {
  const rows = page.locator('tbody tr', { hasText: 'E2E Test' });
  await page.waitForLoadState('networkidle');
  for (let left = await rows.count(); left > 0; left = await rows.count()) {
    await rows
      .first()
      .getByRole('button', { name: /delete expense/i })
      .click();
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete Expense' }).click();
    await expect(rows).not.toHaveCount(left);
  }
}
