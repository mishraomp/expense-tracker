import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import ExpensesTable from '../../../../src/features/expenses/components/ExpensesTable';

vi.mock('../../../../src/services/api', () => ({
  default: {
    get: vi.fn(async (url: string) => ({
      data: url.startsWith('/expenses?')
        ? { data: [], pagination: { total: 0, totalPages: 0 }, summary: { count: 0 } }
        : [],
    })),
    delete: vi.fn(),
  },
}));

describe('expenses table layout', () => {
  it('has the same number of cells in the header, filter and empty rows', async () => {
    render(
      <QueryClientProvider client={new QueryClient()}>
        <ExpensesTable />
      </QueryClientProvider>,
    );

    const table = (await screen.findByRole('table')) as HTMLTableElement;
    const [header, filters, empty] = Array.from(table.rows);
    expect(filters.cells).toHaveLength(header.cells.length);
    expect(empty.cells[0].colSpan).toBe(header.cells.length);
  });
});
