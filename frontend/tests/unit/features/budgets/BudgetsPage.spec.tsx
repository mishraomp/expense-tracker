import { findRole, getRole, queryRole } from '../../../astryx';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import BudgetsPage from '../../../../src/features/budgets/pages/BudgetsPage';
import api from '../../../../src/services/api';

vi.mock('../../../../src/services/api', () => ({
  default: { get: vi.fn(), put: vi.fn(), patch: vi.fn() },
}));

type Params = { startDate?: string; endDate?: string };

const categories = [
  { id: 'c1', name: 'Groceries', colorCode: '#00ff00' },
  { id: 'c2', name: 'Vacation', colorCode: null },
  { id: 'c3', name: 'Transportation', colorCode: null },
];

const budgetRow = (id: string, amount: string, start: string, end: string) => ({
  category_id: id,
  budget_amount: amount,
  period_start: `${start}T00:00:00.000Z`,
  period_end: `${end}T00:00:00.000Z`,
});

const categoryBudgets = [
  budgetRow('c1', '15000.00', '2026-01-01', '2026-12-31'),
  budgetRow('c1', '800.00', '2026-03-01', '2026-03-31'),
  budgetRow('c2', '3000.00', '2026-06-01', '2026-08-15'),
];

const spendingByRange: Record<string, [string, string][]> = {
  '2026-01-01|2026-12-31': [
    ['c1', '1200.00'],
    ['c2', '3400.00'],
    ['c3', '950.00'],
  ],
  '2026-03-01|2026-03-31': [['c1', '900.00']],
  '2026-06-01|2026-08-15': [['c2', '100.00']],
};

let subcategoryBudgets: object[];
let subcategorySpending: object[];

const answer = async (url: string, config?: { params?: Params }) => {
  const { startDate, endDate } = config?.params ?? {};
  const data: Record<string, () => object[]> = {
    '/tags': () => [{ id: 't1', name: 'bought-in-2026', colorCode: '#FB8C00' }],
    '/categories': () => categories,
    '/subcategories': () => [{ id: 's1', name: 'Produce', categoryId: 'c1' }],
    '/reports/budgets/categories': () => categoryBudgets,
    '/reports/budgets/subcategories': () => subcategoryBudgets,
    '/reports/spending-by-category': () =>
      (spendingByRange[`${startDate}|${endDate}`] ?? []).map(([categoryId, amount]) => ({
        categoryId,
        amount,
      })),
    '/reports/spending-by-subcategory': () =>
      startDate === '2026-01-01' && endDate === '2026-12-31' ? subcategorySpending : [],
  };
  return { data: data[url]() };
};

const never = () => new Promise<never>(() => {});

/** Answers every request as usual, except those that `match` picks. */
const answerExcept = (
  match: (url: string, params: Params) => boolean,
  other: () => Promise<never>,
) =>
  vi
    .mocked(api.get)
    .mockImplementation((url, config) =>
      match(url, config?.params ?? {}) ? other() : answer(url, config),
    );

const isSpending = (url: string) => url.startsWith('/reports/spending-by');

const newClient = (staleTime = 0) =>
  new QueryClient({ defaultOptions: { queries: { retry: false, staleTime } } });

const renderPage = (client = newClient()) => {
  render(
    <QueryClientProvider client={client}>
      <BudgetsPage />
    </QueryClientProvider>,
  );
  return client;
};

const fail = () => Promise.reject(new Error('boom'));

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 5, 15));
  subcategoryBudgets = [];
  subcategorySpending = [];
  vi.mocked(api.get).mockImplementation(answer);
  vi.mocked(api.put).mockReset().mockResolvedValue({ data: {} });
  vi.mocked(api.patch).mockReset().mockResolvedValue({ data: {} });
  vi.stubGlobal(
    'confirm',
    vi.fn(() => true),
  );
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

describe('BudgetsPage', () => {
  it('shows each budget against spending in its own dates', async () => {
    renderPage();

    expect(await screen.findByText('Spent $4,600.00 of $18,000.00')).toBeInTheDocument();
    expect(screen.getByText('$1,200.00 / $15,000.00')).toBeInTheDocument();
    expect(screen.getByText('$900.00 / $800.00')).toBeInTheDocument();
    expect(screen.getByText('over $100.00')).toBeInTheDocument();
    expect(screen.getByText('$100.00 / $3,000.00')).toBeInTheDocument();
    expect(screen.getByText('not set, spent $950.00')).toBeInTheDocument();
    expect(screen.getByRole('progressbar', { name: 'Groceries March 2026' })).toHaveAttribute(
      'aria-valuenow',
      '100',
    );
  });

  it('leaves an excluded tag out of the spending, not out of the budgets', async () => {
    const user = userEvent.setup();
    renderPage();
    const paramsFor = (path: string) =>
      vi
        .mocked(api.get)
        .mock.calls.filter(([url]) => url === path)
        .map(([, config]) => config?.params);

    await user.click(await screen.findByRole('combobox', { name: 'Exclude tags' }));
    await user.click(await screen.findByRole('option', { name: /bought-in-2026/ }));

    await vi.waitFor(() =>
      expect(paramsFor('/reports/spending-by-category').at(-1)).toMatchObject({
        excludeTagIds: 't1',
      }),
    );
    expect(paramsFor('/reports/spending-by-subcategory').at(-1)).toMatchObject({
      excludeTagIds: 't1',
    });
    paramsFor('/reports/budgets/categories').forEach((params) =>
      expect(params).not.toHaveProperty('excludeTagIds'),
    );
  });

  it('keeps subcategories collapsed until asked', async () => {
    const user = userEvent.setup();
    renderPage();
    const toggle = await screen.findByRole('button', { name: 'Show Groceries subcategories' });

    expect(screen.queryByText('Produce')).toBeNull();
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await user.click(toggle);

    expect(screen.getByText('Produce')).toBeInTheDocument();
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
  });

  it('shows the total from subcategories instead of "not set"', async () => {
    subcategoryBudgets = [
      { ...budgetRow('c1', '500.00', '2026-01-01', '2026-12-31'), subcategory_id: 's1' },
    ];
    vi.mocked(api.get).mockImplementation(async (url, config) =>
      url === '/reports/budgets/categories' ? { data: [] } : answer(url, config),
    );
    renderPage();

    expect(await screen.findByText('Year 2026 (from subcategories)')).toBeInTheDocument();
    expect(screen.getByText('$1,200.00 / $500.00')).toBeInTheDocument();
    expect(screen.queryByText('not set, spent $1,200.00')).toBeNull();
  });

  it('handles a zero budget and a budget outside the year', async () => {
    subcategoryBudgets = [
      { ...budgetRow('c1', '0.00', '2026-01-01', '2026-12-31'), subcategory_id: 's1' },
    ];
    subcategorySpending = [{ subcategoryId: 's1', amount: '25.00' }];
    vi.mocked(api.get).mockImplementation(async (url, config) =>
      url === '/reports/budgets/categories'
        ? { data: [...categoryBudgets, budgetRow('c3', '500.00', '1970-01-01', '9999-12-31')] }
        : answer(url, config),
    );
    const user = userEvent.setup();
    renderPage();

    expect(await screen.findByText('Spent $4,600.00 of $18,000.00')).toBeInTheDocument();
    expect(screen.getByText('All time')).toBeInTheDocument();
    expect(screen.getByText('not counted in total')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Show Groceries subcategories' }));

    expect(screen.getByText('$25.00 / $0.00')).toBeInTheDocument();
    expect(screen.getByText('over $25.00')).toBeInTheDocument();
    expect(
      screen.getByRole('progressbar', { name: 'Produce (Groceries) Year 2026' }),
    ).toHaveAttribute('aria-valuenow', '100');
  });

  it('shows no figures when a request fails', async () => {
    answerExcept(isSpending, fail);
    renderPage();

    expect(await findRole('alert')).toHaveTextContent('Failed to load budgets');
    expect(screen.queryByText(/\$0\.00/)).toBeNull();
    expect(screen.queryByText(/\$/)).toBeNull();
  });

  it('shows no figures while spending loads', async () => {
    answerExcept(isSpending, never);
    renderPage();
    await vi.waitFor(() =>
      expect(api.get).toHaveBeenCalledWith('/reports/spending-by-category', expect.anything()),
    );

    expect(getRole('status')).toBeInTheDocument();
    expect(screen.queryByText(/Spent \$/)).toBeNull();
  });

  it('keeps the rows when a refetch fails', async () => {
    const user = userEvent.setup();
    const client = renderPage();
    await user.click(await screen.findByRole('button', { name: 'Show Groceries subcategories' }));

    answerExcept(isSpending, fail);
    await act(() => client.invalidateQueries());

    expect(await findRole('alert')).toHaveTextContent('Failed to load budgets');
    expect(screen.getByText('Groceries')).toBeInTheDocument();
    expect(screen.getByText('Produce')).toBeInTheDocument();
    expect(screen.queryByText(/\$/)).toBeNull();
    expect(screen.queryByText('loading')).toBeNull();
    expect(screen.getAllByText('unavailable').length).toBeGreaterThan(0);
  });

  it('says "unavailable" when the budgets of another year fail', async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByText('Spent $4,600.00 of $18,000.00');

    answerExcept((url, params) => url.startsWith('/reports/budgets') && !!params.startDate, fail);
    await user.selectOptions(screen.getByLabelText('Year'), '2025');

    expect(await findRole('alert')).toBeInTheDocument();
    expect(screen.getByText('Groceries')).toBeInTheDocument();
    expect(screen.queryByText('loading')).toBeNull();
    expect(screen.queryByText(/\$/)).toBeNull();
    expect(screen.getAllByText('unavailable').length).toBeGreaterThan(0);
  });

  it('keeps the rows while another year loads', async () => {
    answerExcept((url, params) => !!params.startDate?.startsWith('2025'), never);
    const user = userEvent.setup();
    renderPage();
    await screen.findByText('Spent $4,600.00 of $18,000.00');

    await user.selectOptions(screen.getByLabelText('Year'), '2025');

    expect(screen.getByText('Groceries')).toBeInTheDocument();
    expect(queryRole('status')).toBeNull();
    expect(screen.queryByText(/not set/)).toBeNull();
    expect(screen.queryByText(/\$/)).toBeNull();
    expect(screen.getAllByText('loading').length).toBeGreaterThan(0);
  });
});

const openPage = async () => {
  const user = userEvent.setup();
  renderPage();
  await screen.findByText('Spent $4,600.00 of $18,000.00');
  return user;
};

type User = ReturnType<typeof userEvent.setup>;

const press = (user: User, name: string) => user.click(screen.getByRole('button', { name }));

const fill = async (user: User, label: string, value: string) => {
  const field = screen.getByLabelText(label);
  await user.clear(field);
  if (value) await user.type(field, value);
};

const custom = async (user: User, start: string, end: string) => {
  await user.selectOptions(screen.getByLabelText('Period'), 'Custom');
  await fill(user, 'Start date', start);
  await fill(user, 'End date', end);
};

const march = { budgetStartDate: '2026-03-01', budgetEndDate: '2026-03-31' };
const april = { budgetStartDate: '2026-04-01', budgetEndDate: '2026-04-30' };

const moveMarchToApril = async (user: User) => {
  await press(user, 'Edit Groceries March 2026');
  await user.selectOptions(screen.getByLabelText('Month'), 'April');
  await press(user, 'Save');
};

describe('BudgetsPage editing', () => {
  it('saves a yearly edit with both dates', async () => {
    const user = await openPage();
    await press(user, 'Edit Groceries Year 2026');
    expect(screen.getByLabelText('Amount')).toHaveValue('15000.00');
    expect(screen.getByLabelText('Period')).toHaveValue('yearly');
    await fill(user, 'Amount', '16000');
    await press(user, 'Save');

    await vi.waitFor(() => expect(screen.queryByLabelText('Amount')).toBeNull());
    expect(api.put).toHaveBeenCalledTimes(1);
    expect(api.put).toHaveBeenCalledWith('/categories/c1', {
      budgetAmount: '16000',
      budgetStartDate: '2026-01-01',
      budgetEndDate: '2026-12-31',
    });
  });

  it('adds a monthly budget to a subcategory', async () => {
    const user = await openPage();
    await press(user, 'Show Groceries subcategories');
    await press(user, 'Add budget to Produce (Groceries)');
    await user.selectOptions(screen.getByLabelText('Period'), 'Monthly');
    await user.selectOptions(screen.getByLabelText('Month'), 'May');
    await fill(user, 'Amount', '90');
    await press(user, 'Save');

    expect(api.patch).toHaveBeenCalledWith('/subcategories/s1', {
      budgetAmount: '90',
      budgetStartDate: '2026-05-01',
      budgetEndDate: '2026-05-31',
    });
  });

  it('fills the dates when editing a custom budget', async () => {
    const user = await openPage();
    await press(user, 'Edit Vacation Jun 1, 2026 - Aug 15, 2026');

    expect(screen.getByLabelText('Period')).toHaveValue('custom');
    expect(screen.getByLabelText('Start date')).toHaveValue('2026-06-01');
    expect(screen.getByLabelText('End date')).toHaveValue('2026-08-15');
  });

  it('clears only that budget', async () => {
    const user = await openPage();
    await press(user, 'Clear Groceries March 2026');

    expect(confirm).toHaveBeenCalled();
    expect(api.put).toHaveBeenCalledTimes(1);
    expect(api.put).toHaveBeenCalledWith('/categories/c1', { budgetAmount: null, ...march });
  });

  it('clears nothing when not confirmed', async () => {
    vi.mocked(confirm).mockReturnValue(false);
    const user = await openPage();
    await press(user, 'Clear Groceries March 2026');

    expect(api.put).not.toHaveBeenCalled();
  });

  it('shows an alert when a clear fails', async () => {
    vi.mocked(api.put).mockRejectedValue(new Error('no network'));
    const user = await openPage();
    await press(user, 'Clear Groceries March 2026');

    expect(await findRole('alert')).toHaveTextContent('no network');
  });

  it('moves a budget to new dates', async () => {
    const user = await openPage();
    await moveMarchToApril(user);

    await vi.waitFor(() => expect(api.put).toHaveBeenCalledTimes(2));
    expect(vi.mocked(api.put).mock.calls).toEqual([
      ['/categories/c1', { budgetAmount: '800.00', ...april }],
      ['/categories/c1', { budgetAmount: null, ...march }],
    ]);
  });

  it('says when the old budget could not be cleared', async () => {
    vi.mocked(api.put).mockResolvedValueOnce({ data: {} }).mockRejectedValueOnce(new Error('boom'));
    vi.mocked(api.get).mockImplementation(async (url, config) =>
      url === '/reports/budgets/categories' && vi.mocked(api.put).mock.calls.length > 0
        ? { data: [...categoryBudgets, budgetRow('c1', '800.00', '2026-04-01', '2026-04-30')] }
        : answer(url, config),
    );
    const user = await openPage();
    await moveMarchToApril(user);

    // The refetched list shows the new budget, and the message is still there.
    expect(await screen.findByRole('progressbar', { name: 'Groceries April 2026' })).toBeVisible();
    expect(getRole('alert')).toHaveTextContent(
      'New budget saved, but the old one could not be cleared',
    );
    expect(screen.queryByLabelText('Amount')).toBeNull();
    const reportCalls = vi
      .mocked(api.get)
      .mock.calls.filter(([url]) => url === '/reports/budgets/categories');
    expect(reportCalls).toHaveLength(2);
  });

  it('keeps the form open and clears nothing when the save fails', async () => {
    vi.mocked(api.put).mockRejectedValue({ response: { data: { message: 'Server says no' } } });
    const user = await openPage();
    await moveMarchToApril(user);

    expect(await findRole('alert')).toHaveTextContent('Server says no');
    expect(screen.getByLabelText('Amount')).toHaveValue('800.00');
    expect(api.put).toHaveBeenCalledTimes(1);
  });

  it('shows a failed save after its row is collapsed', async () => {
    let reject: (error: Error) => void = () => {};
    vi.mocked(api.patch).mockImplementation(
      () => new Promise<never>((_, rejectRequest) => (reject = rejectRequest)),
    );
    const user = await openPage();
    await press(user, 'Show Groceries subcategories');
    await press(user, 'Add budget to Produce (Groceries)');
    await fill(user, 'Amount', '90');
    await press(user, 'Save');
    await press(user, 'Show Groceries subcategories');
    await act(async () => reject(new Error('no network')));

    expect(await findRole('alert')).toHaveTextContent('Produce (Groceries): no network');
  });

  it.each(['-5', '1e3', '1.234', '', '10000000000'])('refuses the amount "%s"', async (amount) => {
    const user = await openPage();
    await press(user, 'Edit Groceries Year 2026');
    await fill(user, 'Amount', amount);
    await press(user, 'Save');

    expect(getRole('alert')).toHaveTextContent('Enter an amount');
    expect(api.put).not.toHaveBeenCalled();
  });

  it.each([
    ['', '2026-05-31', 'Enter a start and an end date'],
    ['2026-05-31', '2026-05-01', 'The end date is before the start date'],
    ['2027-01-01', '2027-12-31', 'Switch the year to edit that period'],
  ])('refuses custom dates "%s" to "%s"', async (start, end, message) => {
    const user = await openPage();
    await press(user, 'Show Groceries subcategories');
    await press(user, 'Add budget to Produce (Groceries)');
    await fill(user, 'Amount', '10');
    await custom(user, start, end);
    await press(user, 'Save');

    expect(getRole('alert')).toHaveTextContent(message);
    expect(api.patch).not.toHaveBeenCalled();
  });

  it('refuses dates the row already has', async () => {
    const user = await openPage();
    await press(user, 'Add budget to Groceries');
    await user.selectOptions(screen.getByLabelText('Period'), 'Monthly');
    await user.selectOptions(screen.getByLabelText('Month'), 'March');
    await fill(user, 'Amount', '10');
    await press(user, 'Save');

    expect(getRole('alert')).toHaveTextContent('This row already has a budget for these dates');
    expect(api.put).not.toHaveBeenCalled();
  });

  it('cancels with the button or Escape', async () => {
    const user = await openPage();
    await press(user, 'Add budget to Groceries');
    await press(user, 'Cancel');
    expect(screen.queryByLabelText('Amount')).toBeNull();

    await press(user, 'Add budget to Groceries');
    await user.keyboard('{Escape}');
    expect(screen.queryByLabelText('Amount')).toBeNull();
    expect(api.put).not.toHaveBeenCalled();
  });

  it('closes an open form when the year changes', async () => {
    const user = await openPage();
    await press(user, 'Edit Groceries Year 2026');

    await user.selectOptions(screen.getByLabelText('Year'), '2025');
    expect(screen.queryByLabelText('Amount')).toBeNull();

    await user.selectOptions(screen.getByLabelText('Year'), '2026');
    expect(screen.queryByLabelText('Amount')).toBeNull();
  });

  it('allows no change while the budgets of another year load', async () => {
    answerExcept((url, params) => !!params.startDate?.startsWith('2025'), never);
    const user = await openPage();

    await user.selectOptions(screen.getByLabelText('Year'), '2025');

    const buttons = screen.getAllByRole('button', { name: /^(Add budget|Edit|Clear) / });
    expect(buttons.length).toBeGreaterThan(0);
    buttons.forEach((button) => expect(button).toHaveAttribute('aria-disabled', 'true'));
  });

  it('allows no change when the budgets could not be refreshed', async () => {
    const client = renderPage();
    await screen.findByText('Spent $4,600.00 of $18,000.00');

    answerExcept((url) => url.startsWith('/reports/budgets'), fail);
    await act(() => client.invalidateQueries());

    await findRole('alert');
    expect(screen.getByRole('button', { name: 'Add budget to Groceries' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
    expect(screen.getByRole('button', { name: 'Edit Groceries March 2026' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
  });

  it('shows a zero budget with spending as over', async () => {
    vi.mocked(api.get).mockImplementation(async (url, config) =>
      url === '/reports/budgets/categories'
        ? { data: [budgetRow('c2', '0', '2026-06-01', '2026-08-15')] }
        : answer(url, config),
    );
    renderPage();
    const bar = await screen.findByRole('progressbar', { name: /Vacation/ });

    expect(bar).toHaveAttribute('aria-valuenow', '100');
    expect(within(bar.closest('li')!).getByText('over $100.00')).toBeInTheDocument();
  });
});

const marchProduce = {
  ...budgetRow('c1', '50.00', '2026-03-01', '2026-03-31'),
  subcategory_id: 's1',
};

const actionsOf = (name: string) =>
  screen.getAllByRole('button', {
    name: (label) =>
      label === `Add budget to ${name}` ||
      label.startsWith(`Edit ${name} `) ||
      label.startsWith(`Clear ${name} `),
  });

describe('BudgetsPage out-of-date lists and pending saves', () => {
  it.each([0, 60_000])(
    'allows no change until a cached year is fetched again (staleTime %d)',
    async (staleTime) => {
      const user = userEvent.setup();
      renderPage(newClient(staleTime));
      await screen.findByText('Spent $4,600.00 of $18,000.00');
      const add = () => screen.getByRole('button', { name: 'Add budget to Groceries' });
      await user.selectOptions(screen.getByLabelText('Year'), '2025');
      await vi.waitFor(() => expect(add()).not.toHaveAttribute('aria-disabled'));
      await user.selectOptions(screen.getByLabelText('Year'), '2026');
      await vi.waitFor(() => expect(add()).not.toHaveAttribute('aria-disabled'));

      answerExcept((url, params) => !!params.startDate?.startsWith('2025'), never);
      await user.selectOptions(screen.getByLabelText('Year'), '2025');

      actionsOf('Groceries').forEach((button) =>
        expect(button).toHaveAttribute('aria-disabled', 'true'),
      );
    },
  );

  it('allows no change on returning to the tab until the list is fetched again', async () => {
    const client = newClient(60_000);
    renderPage(client);
    await screen.findByText('Spent $4,600.00 of $18,000.00');
    cleanup();

    answerExcept((url) => url.startsWith('/reports/budgets'), never);
    renderPage(client);

    actionsOf('Groceries').forEach((button) =>
      expect(button).toHaveAttribute('aria-disabled', 'true'),
    );
  });

  it('keeps a row locked while its save is pending, however it is reopened', async () => {
    subcategoryBudgets = [marchProduce];
    let finish: () => void = () => {};
    vi.mocked(api.patch).mockImplementationOnce(
      () => new Promise((resolve) => (finish = () => resolve({ data: {} }))),
    );
    const client = newClient();
    const user = userEvent.setup();
    renderPage(client);
    const toggle = () => screen.findByRole('button', { name: 'Show Groceries subcategories' });
    await user.click(await toggle());
    await press(user, 'Edit Produce (Groceries) March 2026');
    await user.selectOptions(screen.getByLabelText('Month'), 'April');
    await press(user, 'Save');

    await user.click(await toggle());
    await user.click(await toggle());
    actionsOf('Produce (Groceries)').forEach((button) =>
      expect(button).toHaveAttribute('aria-disabled', 'true'),
    );

    cleanup();
    renderPage(client);
    await user.click(await toggle());
    await vi.waitFor(() =>
      expect(screen.getByRole('button', { name: 'Add budget to Groceries' })).not.toHaveAttribute(
        'aria-disabled',
      ),
    );
    actionsOf('Produce (Groceries)').forEach((button) =>
      expect(button).toHaveAttribute('aria-disabled', 'true'),
    );

    await act(async () => finish());
    await vi.waitFor(() =>
      actionsOf('Produce (Groceries)').forEach((button) =>
        expect(button).not.toHaveAttribute('aria-disabled'),
      ),
    );
  });

  it('names the category of a subcategory in the clear confirmation', async () => {
    subcategoryBudgets = [marchProduce];
    const user = await openPage();
    await press(user, 'Show Groceries subcategories');
    await press(user, 'Clear Produce (Groceries) March 2026');

    expect(confirm).toHaveBeenCalledWith('Clear the budget for Produce (Groceries) March 2026?');
  });
});
