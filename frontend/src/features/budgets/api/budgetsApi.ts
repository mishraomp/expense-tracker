import {
  keepPreviousData,
  useIsMutating,
  useMutation,
  useQueries,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import { useState } from 'react';
import { useCategories } from '@/features/expenses/api/categoryApi';
import { useSubcategories } from '@/features/expenses/api/subcategoryApi';
import { reportsApi } from '@/features/reports/api/reportsApi';
import api from '@/services/api';
import { sameRange, yearRange, type Range } from '../lib/period';
import {
  buildTree,
  distinctRanges,
  toCents,
  type Budget,
  type BudgetNode,
  type Owner,
} from '../lib/rollup';

export interface Spending {
  category: Map<string, number>;
  subcategory: Map<string, number>;
} // cents by id

interface ReportRow {
  budgetAmount: string | null;
  periodStart: string | null;
  periodEnd: string | null;
}

/** The reports also return owners without a budget, with empty fields. */
const toBudgets = <T extends ReportRow>(rows: T[], ownerId: (row: T) => string): Budget[] =>
  rows.flatMap((row) =>
    row.budgetAmount !== null && row.periodStart && row.periodEnd
      ? [
          {
            ownerId: ownerId(row),
            amount: row.budgetAmount,
            start: row.periodStart,
            end: row.periodEnd,
          },
        ]
      : [],
  );

async function fetchSpending({ start, end }: Range, excludeTagIds?: string): Promise<Spending> {
  const query = { startDate: start, endDate: end, excludeTagIds };
  const [categories, subcategories] = await Promise.all([
    reportsApi.getSpendingByCategory(query),
    reportsApi.getSpendingBySubcategory(query),
  ]);
  return {
    category: new Map(categories.map((row) => [row.categoryId, toCents(row.amount)])),
    subcategory: new Map(subcategories.map((row) => [row.subcategoryId, toCents(row.amount)])),
  };
}

/** An old budget list would let a save overwrite a budget that it does not show. */
const alwaysRefetch = { staleTime: 0, refetchOnMount: 'always' as const };

export function useBudgetsData(
  year: number,
  excludeTagIds?: string, // leaves these out of the spending; the budgets stay
): {
  tree: BudgetNode[];
  spending: (range: Range) => Spending | undefined; // undefined while loading or after a failure
  isLoading: boolean; // true only until the first full load
  isError: boolean; // any request failed
  budgetsAreCurrent: boolean; // the budgets in `tree` are those of `year`, and up to date
} {
  const { start: startDate, end: endDate } = yearRange(year);
  const categories = useCategories();
  const subcategories = useSubcategories();
  const categoryBudgets = useQuery({
    queryKey: ['reports', 'budgets-tab', 'category-budgets', year],
    queryFn: async () =>
      toBudgets(
        await reportsApi.getCategoryBudgetReport({ startDate, endDate }),
        (row) => row.categoryId,
      ),
    placeholderData: keepPreviousData,
    ...alwaysRefetch,
  });
  const subcategoryBudgets = useQuery({
    queryKey: ['reports', 'budgets-tab', 'subcategory-budgets', year],
    queryFn: async () =>
      toBudgets(
        await reportsApi.getSubcategoryBudgetReport({ startDate, endDate }),
        (row) => row.subcategoryId,
      ),
    placeholderData: keepPreviousData,
    ...alwaysRefetch,
  });

  const budgetsReady = !!categoryBudgets.data && !!subcategoryBudgets.data;
  // Budgets of the year that was selected before, shown until this year's arrive.
  const stale = categoryBudgets.isPlaceholderData || subcategoryBudgets.isPlaceholderData;

  const ranges =
    budgetsReady && !stale
      ? distinctRanges([...categoryBudgets.data, ...subcategoryBudgets.data], year)
      : [];
  const spendingQueries = useQueries({
    queries: ranges.map((range) => ({
      queryKey: ['reports', 'budgets-tab', 'spending', range.start, range.end, excludeTagIds],
      queryFn: () => fetchSpending(range, excludeTagIds),
      refetchOnMount: 'always' as const,
    })),
  });

  const [loaded, setLoaded] = useState(false);
  const ready =
    !!categories.data &&
    !!subcategories.data &&
    budgetsReady &&
    !stale &&
    spendingQueries.every((query) => query.data);
  if (ready && !loaded) setLoaded(true);

  const isError = [
    categories,
    subcategories,
    categoryBudgets,
    subcategoryBudgets,
    ...spendingQueries,
  ].some((query) => query.isError);
  // After a failure no figure is shown: some of them may be out of date.
  const spending = (range: Range) =>
    isError ? undefined : spendingQueries[ranges.findIndex((r) => sameRange(r, range))]?.data;

  return {
    tree: buildTree(
      categories.data ?? [],
      subcategories.data ?? [],
      categoryBudgets.data ?? [],
      subcategoryBudgets.data ?? [],
      year,
    ),
    spending,
    isLoading: !loaded && !ready,
    isError,
    // A cached list being fetched again, or kept after a failure, may miss a budget that
    // the duplicate check needs.
    budgetsAreCurrent:
      !stale &&
      [categoryBudgets, subcategoryBudgets].every(
        (query) => query.data && !query.isError && query.fetchStatus === 'idle',
      ),
  };
}

/** The API's message, if it sent one. */
export function errorMessage(error: unknown): string {
  const { response, message } = error as {
    message?: string;
    response?: { data?: { message?: string } };
  };
  return response?.data?.message ?? message ?? 'The request failed';
}

/** Always sends both dates: a clear without them removes the owner's budgets of every period. */
const writeBudget = async ({ kind, id }: Owner, amount: string | null, { start, end }: Range) => {
  const data = { budgetAmount: amount, budgetStartDate: start, budgetEndDate: end };
  if (kind === 'category') await api.put(`/categories/${id}`, data);
  else await api.patch(`/subcategories/${id}`, data);
};

export class OldBudgetNotClearedError extends Error {
  constructor() {
    super('New budget saved, but the old one could not be cleared');
  }
}

/** The mutation stays pending until the lists are fetched again. */
const useRefreshBudgets = () => {
  const client = useQueryClient();
  return () =>
    Promise.all(
      ['categories', 'subcategories', 'reports'].map((key) =>
        client.invalidateQueries({ queryKey: [key] }),
      ),
    );
};

/** Marks every save and clear, so a pending one is known after its row is gone. */
const WRITE_KEY = ['budget-write'];

export const useIsWritingBudget = ({ kind, id }: Owner) =>
  useIsMutating({
    mutationKey: WRITE_KEY,
    predicate: (mutation) => {
      const { owner } = mutation.state.variables as { owner: Owner };
      return owner.kind === kind && owner.id === id;
    },
  }) > 0;

/** Saves the new dates first, then clears `previous` if the dates changed. */
export function useSaveBudget() {
  return useMutation<void, Error, { owner: Owner; amount: string; range: Range; previous?: Range }>(
    {
      mutationKey: WRITE_KEY,
      mutationFn: async ({ owner, amount, range, previous }) => {
        await writeBudget(owner, amount, range);
        if (!previous || sameRange(previous, range)) return;
        try {
          await writeBudget(owner, null, previous);
        } catch {
          throw new OldBudgetNotClearedError();
        }
      },
      onSettled: useRefreshBudgets(),
    },
  );
}

export function useClearBudget() {
  return useMutation<void, Error, { owner: Owner; range: Range }>({
    mutationKey: WRITE_KEY,
    mutationFn: ({ owner, range }) => writeBudget(owner, null, range),
    onSettled: useRefreshBudgets(),
  });
}
