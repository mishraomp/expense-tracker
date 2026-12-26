import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import CategoryList from '../../../src/features/expenses/components/CategoryList';
import EditCategoryModal from '../../../src/features/expenses/components/EditCategoryModal';
import SubcategoryManager from '../../../src/features/expenses/components/SubcategoryManager';
import type { Category } from '../../../src/features/expenses/types/expense.types';

const none = {
  budgetAmount: null,
  budgetPeriod: null,
  budgetStartDate: null,
  budgetEndDate: null,
};
const year2027 = {
  budgetPeriod: 'annual',
  budgetStartDate: '2027-01-01',
  budgetEndDate: '2027-12-31',
};
const home = { id: 'c1', name: 'Home', type: 'custom' };

let category: object;
let moreCategories: object[];
let subcategories: object[];
const useSubcategories = vi.fn<(...args: unknown[]) => object>(() => ({
  data: subcategories,
  isLoading: false,
}));
const updateSubcategory = vi.fn(async () => ({}));
const createSubcategory = vi.fn(async () => ({}));
const deleteSubcategory = vi.fn(async () => ({}));
const updateCategory = vi.fn(async () => ({}));

vi.mock('../../../src/features/expenses/api/subcategoryApi', () => ({
  useSubcategories: (...args: unknown[]) => useSubcategories(...args),
  useUpdateSubcategory: () => ({ mutateAsync: updateSubcategory }),
  useCreateSubcategory: () => ({ mutateAsync: createSubcategory }),
  useDeleteSubcategory: () => ({ mutateAsync: deleteSubcategory }),
}));
vi.mock('../../../src/features/expenses/api/categoryApi', () => ({
  useCategories: () => ({ data: [category, ...moreCategories], isLoading: false }),
  useUpdateCategory: () => ({ mutateAsync: updateCategory }),
  useCreateCategory: () => ({ mutateAsync: vi.fn() }),
  useDeleteCategory: () => ({ mutateAsync: vi.fn() }),
}));
vi.mock('../../../src/features/expenses/components/CreateCategoryModal', () => ({
  default: () => null,
}));

const range = { startDate: '2027-01-01', endDate: '2027-12-31' };
const renderManager = () =>
  render(<SubcategoryManager category={home as unknown as Category} {...range} />);

beforeEach(() => {
  vi.clearAllMocks();
  category = { ...home, ...none };
  moreCategories = [];
  subcategories = [
    { id: 's1', name: 'Mortgage', categoryId: 'c1', ...year2027, budgetAmount: '46800' },
    { id: 's2', name: 'Repairs', categoryId: 'c1', ...year2027, budgetAmount: '200.50' },
    { id: 's3', name: 'Elsewhere', categoryId: 'c9', ...year2027, budgetAmount: '10' },
    { id: 's4', name: 'Unbudgeted', categoryId: 'c1', ...none },
  ];
});
afterEach(() => vi.restoreAllMocks());

describe('CategoryList', () => {
  it('totals the subcategory budgets active in the selected period', async () => {
    const user = userEvent.setup();
    render(<CategoryList />);
    const from = screen.getByLabelText('From:');
    await user.clear(from);
    await user.type(from, '2027-01-01');

    expect(useSubcategories).toHaveBeenLastCalledWith(undefined, '2027-01-01');
    expect(screen.getByText('Subcategory budgets: $47,000.50')).toBeTruthy();
  });

  it('totals the period without counting a category and its subcategories twice', async () => {
    const user = userEvent.setup();
    // Home: own budget is smaller than its subcategories (47,000.50) -> 47,000.50
    category = { ...home, ...year2027, budgetAmount: '1000' };
    moreCategories = [
      // own budget covers its subcategory (10) -> 500
      { id: 'c9', name: 'Car', type: 'custom', ...year2027, budgetAmount: '500' },
      // own budget only -> 25
      { id: 'c3', name: 'Food', type: 'predefined', ...year2027, budgetAmount: '25' },
    ];
    render(<CategoryList />);
    for (const [label, date] of [
      ['To:', '2027-12-31'],
      ['From:', '2027-01-01'],
    ]) {
      await user.clear(screen.getByLabelText(label));
      await user.type(screen.getByLabelText(label), date);
    }

    expect(screen.getByText('Total budgeted: $47,525.50')).toBeTruthy();
    expect(screen.getByText('budgets active on 2027-01-01')).toBeTruthy();
  });
});

describe('SubcategoryManager budgets', () => {
  const edit = async (user: ReturnType<typeof userEvent.setup>, row: number) => {
    await user.click(screen.getAllByRole('button', { name: 'Rename' })[row]);
    return screen.getByPlaceholderText('Budget');
  };

  it('asks for the budgets of the selected period', () => {
    renderManager();
    expect(useSubcategories).toHaveBeenCalledWith('c1', '2027-01-01');
  });

  it('clears only the budget that was on screen', async () => {
    const user = userEvent.setup();
    renderManager();
    await user.clear(await edit(user, 0));
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(updateSubcategory).toHaveBeenCalledWith({
      id: 's1',
      data: {
        name: 'Mortgage',
        budgetAmount: null,
        budgetStartDate: '2027-01-01',
        budgetEndDate: '2027-12-31',
      },
    });
  });

  it('leaves budgets alone when there was none to begin with', async () => {
    const user = userEvent.setup();
    renderManager();
    await edit(user, 3);
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(updateSubcategory).toHaveBeenCalledWith({ id: 's4', data: { name: 'Unbudgeted' } });
  });

  it('saves a new budget into the selected period', async () => {
    const user = userEvent.setup();
    renderManager();
    await user.type(await edit(user, 3), '90');
    await user.click(screen.getByRole('button', { name: 'Save' }));

    await user.click(screen.getByRole('button', { name: '+ Add Subcategory' }));
    await user.type(screen.getByPlaceholderText('Subcategory name'), 'Strata');
    await user.type(screen.getByPlaceholderText('Budget (optional)'), '50');
    await user.click(screen.getByRole('button', { name: 'Add' }));

    const period = { budgetStartDate: '2027-01-01', budgetEndDate: '2027-12-31' };
    expect(updateSubcategory).toHaveBeenCalledWith({
      id: 's4',
      data: expect.objectContaining({ budgetAmount: '90', ...period }),
    });
    expect(createSubcategory).toHaveBeenCalledWith(
      expect.objectContaining({ name: 'Strata', budgetAmount: '50', ...period }),
    );
  });

  it('shows why a subcategory could not be deleted', async () => {
    const user = userEvent.setup();
    vi.spyOn(window, 'confirm').mockReturnValue(true);
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => {});
    deleteSubcategory.mockRejectedValueOnce({
      response: { data: { message: 'This subcategory is used by 2 expenses' } },
    });
    renderManager();
    await user.click(screen.getAllByRole('button', { name: 'Delete' })[0]);

    await vi.waitFor(() =>
      expect(alert).toHaveBeenCalledWith('This subcategory is used by 2 expenses'),
    );
  });
});

describe('EditCategoryModal budgets', () => {
  const save = async () => {
    const user = userEvent.setup();
    render(<EditCategoryModal isOpen categoryId="c1" onClose={() => {}} {...range} />);
    await vi.waitFor(() => expect(screen.getByDisplayValue('Home')).toBeTruthy());
    const amount = screen.queryByDisplayValue('500');
    if (amount) await user.clear(amount);
    await user.click(screen.getByRole('button', { name: /save/i }));
  };

  it('clears only the budget that was on screen', async () => {
    category = { ...home, ...year2027, budgetAmount: '500' };
    await save();
    expect(updateCategory).toHaveBeenCalledWith({
      id: 'c1',
      data: expect.objectContaining({
        budgetAmount: null,
        budgetStartDate: '2027-01-01',
        budgetEndDate: '2027-12-31',
      }),
    });
  });

  it('leaves budgets alone when there was none to begin with', async () => {
    await save();
    expect(updateCategory).toHaveBeenCalledWith({ id: 'c1', data: { name: 'Home' } });
  });
});
