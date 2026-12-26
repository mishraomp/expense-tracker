import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ExpenseForm from '../../../src/features/expenses/components/ExpenseForm';
import SubcategorySelector from '../../../src/features/subcategories/components/SubcategorySelector';
import type { Expense } from '../../../src/features/expenses/types/expense.types';

const create = vi.fn(async () => ({ id: 'e1' }));
const update = vi.fn(async () => ({ id: 'e1' }));
let subcategories: { id: string; name: string }[] | undefined;

vi.mock('../../../src/features/expenses/api/expenseApi', () => ({
  useCreateExpense: () => ({ mutateAsync: create }),
  useUpdateExpense: () => ({ mutateAsync: update }),
}));
vi.mock('../../../src/features/expenses/api/categoryApi', () => ({
  useCategories: () => ({ data: [{ id: 'c1', name: 'Food' }], isLoading: false }),
}));
vi.mock('../../../src/features/expenses/api/subcategoryApi', () => ({
  useSubcategories: () => ({ data: subcategories, isLoading: !subcategories }),
}));
vi.mock('../../../src/features/expenses/api/expenseItemApi', () => ({
  useExpenseItems: () => ({ data: undefined }),
}));
vi.mock('../../../src/features/expenses/api/tagApi', () => ({
  useTags: () => ({ data: [{ id: 't1', name: 'Costco' }], isLoading: false }),
  useCreateTag: () => ({ mutateAsync: vi.fn(), isPending: false }),
}));
vi.mock('../../../src/stores/drive', () => ({
  useDriveStore: () => ({ connected: false, checkStatus: async () => {} }),
}));
vi.mock('../../../src/services/api', () => ({ listAttachments: async () => ({ data: [] }) }));
vi.mock('../../../src/features/attachments/UploadWidget', () => ({ default: () => null }));

beforeEach(() => {
  create.mockClear();
  update.mockClear();
  subcategories = [{ id: 's1', name: 'Groceries' }];
});

describe('ExpenseForm required fields', () => {
  it('does not save without a subcategory, description and tag', async () => {
    const user = userEvent.setup();
    render(<ExpenseForm />);

    await user.type(screen.getByLabelText('Expense amount'), '5');
    await user.selectOptions(screen.getByLabelText('Expense category'), 'c1');
    await user.click(screen.getByRole('button', { name: 'Add Expense' }));

    expect(await screen.findByText('Subcategory is required')).toBeTruthy();
    expect(screen.getByText('Description is required')).toBeTruthy();
    expect(screen.getByText('At least one tag is required')).toBeTruthy();
    expect(create).not.toHaveBeenCalled();
  });

  it('saves an existing complete expense', async () => {
    const user = userEvent.setup();
    const expense = {
      id: 'e1',
      amount: 5,
      date: '2026-01-01',
      categoryId: 'c1',
      subcategoryId: 's1',
      description: 'Milk',
      tags: [{ id: 't1', name: 'Costco' }],
    } as unknown as Expense;
    render(<ExpenseForm expense={expense} />);

    await user.click(screen.getByRole('button', { name: 'Update Expense' }));

    await vi.waitFor(() => expect(update).toHaveBeenCalled());
  });
});

describe('SubcategorySelector', () => {
  it('keeps the chosen subcategory while the list is still loading', () => {
    subcategories = undefined;
    const onChange = vi.fn();
    render(<SubcategorySelector categoryId="c1" value="s1" onChange={onChange} />);

    expect(onChange).not.toHaveBeenCalled();
  });
});
