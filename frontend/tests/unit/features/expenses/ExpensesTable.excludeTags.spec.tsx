import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import ExpensesTable from '../../../../src/features/expenses/components/ExpensesTable';
import type { ExpenseListQuery } from '../../../../src/features/expenses/types/expense.types';
import api from '../../../../src/services/api';

vi.mock('../../../../src/services/api', () => ({
  default: { get: vi.fn(), delete: vi.fn() },
}));

const tag = { id: 't1', name: 'bought-in-2026', colorCode: '#FB8C00' };

function Harness() {
  const [filters, setFilters] = useState<ExpenseListQuery>({});
  return <ExpensesTable filters={filters} onFilterChange={setFilters} />;
}

describe('excluding a tag from the expenses list', () => {
  it('asks the API to leave the tag out, until filters are cleared', async () => {
    vi.mocked(api.get).mockImplementation(async (url: string) => ({
      data: url.startsWith('/expenses?')
        ? { data: [], pagination: { total: 0, totalPages: 0 }, summary: { count: 0 } }
        : url.startsWith('/tags')
          ? [tag]
          : [],
    }));
    const listCalls = () =>
      vi
        .mocked(api.get)
        .mock.calls.map(([url]) => url as string)
        .filter((url) => url.startsWith('/expenses?'));
    const user = userEvent.setup();
    render(
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Harness />
      </QueryClientProvider>,
    );

    await user.click((await screen.findAllByRole('combobox', { name: 'Exclude tags' }))[0]);
    await user.click(await screen.findByRole('option', { name: /bought-in-2026/ }));
    await vi.waitFor(() => expect(listCalls().at(-1)).toContain('excludeTagIds=t1'));
    expect(listCalls().at(-1)).not.toMatch(/[?&]tagIds=/);

    await user.click(screen.getAllByRole('button', { name: /^Clear (all )?filters$/ })[0]);
    await vi.waitFor(() => expect(listCalls().at(-1)).not.toContain('excludeTagIds'));
  });
});
