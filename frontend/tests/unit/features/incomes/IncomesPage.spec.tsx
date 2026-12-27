import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { IncomesPage } from '@/features/incomes/pages/IncomesPage';

const remove = vi.fn();
vi.mock('@/features/incomes/hooks/useIncomes', () => ({
  useIncomes: () => ({
    data: [
      { id: '1', amount: 1234.5, date: '2026-12-01', source: 'salary', frequency: 'biweekly' },
    ],
    isLoading: false,
    error: null,
  }),
  useCreateIncome: () => ({ mutateAsync: vi.fn() }),
  useUpdateIncome: () => ({ mutateAsync: vi.fn() }),
  useDeleteIncome: () => ({ mutate: remove }),
}));
vi.mock('@/features/attachments/UploadWidget', () => ({ default: () => null }));

describe('IncomesPage', () => {
  it('lists incomes and opens the add dialog', async () => {
    render(<IncomesPage />);
    expect(screen.getAllByText('$1,234.50').length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole('button', { name: 'Add Income' }));
    expect(screen.getByRole('dialog', { name: /Add New Income/ })).toBeInTheDocument();
  });

  it('asks before deleting', async () => {
    render(<IncomesPage />);
    await userEvent.click(screen.getByRole('button', { name: 'Delete' }));
    const dialog = screen.getByRole('alertdialog');
    expect(remove).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Delete' }));
    expect(remove).toHaveBeenCalledWith('1');
  });
});
