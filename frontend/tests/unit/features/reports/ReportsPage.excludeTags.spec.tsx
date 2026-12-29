import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { ReportsPage } from '../../../../src/features/reports/pages/ReportsPage';
import api from '../../../../src/services/api';

vi.mock('../../../../src/services/api', () => ({ default: { get: vi.fn() } }));
// jsdom has no canvas.
vi.mock('react-chartjs-2', () => ({
  Line: () => <canvas />,
  Bar: () => <canvas />,
  Doughnut: () => <canvas />,
}));

const tag = { id: 't1', name: 'bought-in-2026', colorCode: '#FB8C00' };
const income = {
  totalIncome: 0,
  totalExpenses: 0,
  netSavings: 0,
  savingsRate: 0,
  incomeByMonth: [],
};

describe('excluding a tag from the reports', () => {
  it('asks every report to leave the tag out, also after switching reports', async () => {
    vi.mocked(api.get).mockImplementation(async (url: string) => ({
      data: url.startsWith('/tags')
        ? [tag]
        : url === '/reports/spending-over-time'
          ? { data: [] }
          : url === '/reports/income-vs-expense'
            ? income
            : url === '/reports/budgets/total'
              ? { totalBudget: 0 }
              : url === '/reports/budgets/expenses'
                ? { budgetedExpenses: 0 }
                : [],
    }));
    const lastParams = (url: string) =>
      vi
        .mocked(api.get)
        .mock.calls.filter(([called]) => called === url)
        .at(-1)?.[1]?.params;
    const user = userEvent.setup();
    render(
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <ReportsPage />
      </QueryClientProvider>,
    );

    await user.click(await screen.findByRole('combobox', { name: 'Exclude tags' }));
    await user.click(await screen.findByRole('option', { name: /bought-in-2026/ }));
    await vi.waitFor(() =>
      expect(lastParams('/reports/spending-over-time')).toMatchObject({ excludeTagIds: 't1' }),
    );

    const open = (report: string) => user.selectOptions(screen.getByLabelText('Report'), report);
    await open('category-budget');
    await vi.waitFor(() =>
      expect(lastParams('/reports/budgets/categories')).toMatchObject({ excludeTagIds: 't1' }),
    );
    await open('income-vs-expense');
    await vi.waitFor(() => {
      expect(lastParams('/reports/income-vs-expense')).toMatchObject({ excludeTagIds: 't1' });
      expect(lastParams('/reports/budgets/expenses')).toMatchObject({ excludeTagIds: 't1' });
    });
  });
});
