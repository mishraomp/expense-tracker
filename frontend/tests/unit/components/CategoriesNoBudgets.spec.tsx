import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ComponentType } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import CategoryList from '../../../src/features/expenses/components/CategoryList';
import EditCategoryModal from '../../../src/features/expenses/components/EditCategoryModal';
import SubcategoryManager from '../../../src/features/expenses/components/SubcategoryManager';
import type { Category } from '../../../src/features/expenses/types/expense.types';

const year2027 = {
  budgetPeriod: 'annual',
  budgetStartDate: '2027-01-01',
  budgetEndDate: '2027-12-31',
};
const home = { id: 'c1', name: 'Home', type: 'custom' };

let category: object;
let subcategories: object[];
const updateSubcategory = vi.fn(async () => ({}));
const deleteSubcategory = vi.fn(async () => ({}));
const updateCategory = vi.fn(async () => ({}));

vi.mock('../../../src/features/expenses/api/subcategoryApi', () => ({
  useSubcategories: () => ({ data: subcategories, isLoading: false }),
  useUpdateSubcategory: () => ({ mutateAsync: updateSubcategory }),
  useCreateSubcategory: () => ({ mutateAsync: vi.fn() }),
  useDeleteSubcategory: () => ({ mutateAsync: deleteSubcategory }),
}));
vi.mock('../../../src/features/expenses/api/categoryApi', () => ({
  useCategories: () => ({ data: [category], isLoading: false }),
  useUpdateCategory: () => ({ mutateAsync: updateCategory }),
  useCreateCategory: () => ({ mutateAsync: vi.fn() }),
  useDeleteCategory: () => ({ mutateAsync: vi.fn() }),
}));
vi.mock('../../../src/features/expenses/components/CreateCategoryModal', () => ({
  default: () => null,
}));

const renderManager = () => render(<SubcategoryManager category={home as unknown as Category} />);

const renderEditModal = async () => {
  render(<EditCategoryModal isOpen categoryId="c1" onClose={() => {}} />);
  await screen.findByDisplayValue('Home');
};

const expectNoBudgetFields = () => {
  expect(screen.queryAllByLabelText(/budget/i)).toHaveLength(0);
  expect(screen.queryAllByPlaceholderText(/budget/i)).toHaveLength(0);
};

beforeEach(() => {
  vi.clearAllMocks();
  category = { ...home, ...year2027, budgetAmount: '500' };
  subcategories = [
    { id: 's1', name: 'Mortgage', categoryId: 'c1', ...year2027, budgetAmount: '46800' },
  ];
});
afterEach(() => vi.restoreAllMocks());

describe('Categories without budgets', () => {
  it('shows no budget controls', async () => {
    const user = userEvent.setup();
    render(<CategoryList />);
    await user.click(screen.getByRole('button', { name: '+' }));

    expect(screen.queryByLabelText('From:')).toBeNull();
    expect(screen.queryAllByText(/budget/i)).toHaveLength(0);
  });

  it('has no budget fields in any editor', async () => {
    const user = userEvent.setup();
    const { default: CreateCategoryModal } = await vi.importActual<{
      default: ComponentType<{ isOpen: boolean; onClose: () => void }>;
    }>('../../../src/features/expenses/components/CreateCategoryModal');

    const create = render(<CreateCategoryModal isOpen onClose={() => {}} />);
    expectNoBudgetFields();
    create.unmount();

    const edit = render(<EditCategoryModal isOpen categoryId="c1" onClose={() => {}} />);
    await screen.findByDisplayValue('Home');
    expectNoBudgetFields();
    edit.unmount();

    renderManager();
    await user.click(screen.getByRole('button', { name: '+ Add Subcategory' }));
    await user.click(screen.getByRole('button', { name: 'Rename' }));
    expectNoBudgetFields();
  });

  it('saves a category without touching budgets', async () => {
    const user = userEvent.setup();
    await renderEditModal();
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(updateCategory).toHaveBeenCalledWith({ id: 'c1', data: { name: 'Home' } });
  });

  it('renames a subcategory without touching budgets', async () => {
    const user = userEvent.setup();
    renderManager();
    await user.click(screen.getByRole('button', { name: 'Rename' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(updateSubcategory).toHaveBeenCalledWith({ id: 's1', data: { name: 'Mortgage' } });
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

  it('warns that deleting a subcategory deletes its budgets', async () => {
    const user = userEvent.setup();
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    renderManager();
    await user.click(screen.getByRole('button', { name: 'Delete' }));

    expect(confirm).toHaveBeenCalledWith(
      'Delete subcategory "Mortgage"? This also deletes its budgets for every year.',
    );
  });

  it('warns that deleting a category hides its budgets', async () => {
    const user = userEvent.setup();
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    render(<CategoryList />);
    await user.click(screen.getByRole('button', { name: 'Delete' }));

    expect(confirm).toHaveBeenCalledWith(
      'Delete category "Home"? Its budgets will no longer be shown.',
    );
  });
});
