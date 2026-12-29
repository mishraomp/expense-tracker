import { Banner } from '@astryxdesign/core/Banner';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { SelectField } from '@/components/ui/Field';
import { toYYYYMMDD } from '@/services/date';
import { useMemo, useState, useCallback } from 'react';
import { useIncomeVsExpense, useTotalBudget, useBudgetedExpenses } from '../hooks/useReports';
import type { SubcategorySpendingByMonth } from '../types/reports.types';
import { IncomeVsExpenseChart } from './IncomeVsExpenseChart';
import SubcategoryBreakdownModal from './SubcategoryBreakdownModal';
// SubcategoryBreakdownChart is used inside `SubcategoryBreakdownModal`

export const IncomeVsExpenseReport = ({ excludeTagIds }: { excludeTagIds?: string }) => {
  const today = new Date();
  const currentYear = today.getFullYear();
  const [selectedYear, setSelectedYear] = useState<number>(currentYear);

  // Compute the start and end dates here so the report can't be filtered by arbitrary date,
  // only by year.
  const startDate = toYYYYMMDD(new Date(selectedYear, 0, 1));
  const endDate = toYYYYMMDD(new Date(selectedYear, 11, 31));

  const query = useIncomeVsExpense({ startDate, endDate, excludeTagIds });

  // Fetch total budget for the selected year directly from the budgets table
  const budgetQuery = useTotalBudget({ startDate, endDate });

  // Fetch expenses against budgeted categories for the selected year
  const budgetedExpensesQuery = useBudgetedExpenses({ startDate, endDate, excludeTagIds });

  // Get the total budget value
  const totalBudget = budgetQuery.data?.totalBudget ?? 0;

  // Get the total expenses against budgeted categories
  const budgetedExpenses = budgetedExpensesQuery.data?.budgetedExpenses ?? 0;

  // Remaining Budget = Total Budget - Expenses against budgeted categories
  const remainingBudget = useMemo(() => {
    return totalBudget - budgetedExpenses;
  }, [totalBudget, budgetedExpenses]);

  // Probable Savings = Income - Total Expenses - Remaining Budget
  const probableSavings = useMemo(() => {
    if (!query.data) return 0;
    return query.data.totalIncome - query.data.totalExpenses - remainingBudget;
  }, [query.data, remainingBudget]);

  // Keep hooks at top-level so the hook order never changes between renders
  const [selectedMonth, setSelectedMonth] = useState<string | null>(null);
  const onMonthClick = useCallback((m: string) => setSelectedMonth(m), []);

  const yearOptions = (() => {
    const years: number[] = [];
    for (let y = currentYear + 1; y >= currentYear - 10; y--) {
      years.push(y);
    }
    return years;
  })();

  const subcategoryForMonth = useMemo(() => {
    if (!selectedMonth || !query.data?.expensesBySubcategoryByMonth) return [];
    return (query.data.expensesBySubcategoryByMonth || [])
      .filter((r: SubcategorySpendingByMonth) => r.month === selectedMonth)
      .map((r) => ({
        subcategoryId: r.subcategoryId,
        subcategoryName: r.subcategoryName,
        categoryId: r.categoryId,
        categoryName: r.categoryName,
        colorCode: r.colorCode ?? null,
        amount: r.amount.toString(),
      }));
  }, [query.data, selectedMonth]);

  if (query.isLoading) return <Spinner label="Loading..." />;

  if (query.isError) {
    return (
      <Banner
        status="error"
        title={`Error loading report: ${query.error?.message || 'Unknown error'}`}
      />
    );
  }

  if (!query.data) {
    return null;
  }

  const figures = [
    { label: `Total Income (${selectedYear})`, value: query.data.totalIncome },
    { label: `Total Expenses (${selectedYear})`, value: query.data.totalExpenses },
    { label: `Total Budget (${selectedYear})`, value: totalBudget },
    { label: 'Remaining Budget', value: remainingBudget },
    { label: 'Probable Savings', value: probableSavings },
  ];

  return (
    <VStack gap={4}>
      <HStack>
        <SelectField
          label="Select report year"
          value={selectedYear}
          onChange={(e) => {
            setSelectedYear(Number(e.target.value));
            setSelectedMonth(null);
          }}
        >
          {yearOptions.map((y) => (
            <option key={y} value={y}>
              {y}
            </option>
          ))}
        </SelectField>
      </HStack>

      <dl className="figure-row">
        {figures.map((figure) => (
          <div key={figure.label}>
            <dt className="text-subtle">{figure.label}</dt>
            <dd className={`figure ${figure.value < 0 ? 'text-over' : ''}`}>
              $
              {figure.value.toLocaleString(undefined, {
                minimumFractionDigits: 2,
                maximumFractionDigits: 2,
              })}
            </dd>
          </div>
        ))}
      </dl>

      <div className="report-chart-container min-h-22">
        <IncomeVsExpenseChart report={query.data} onMonthClick={onMonthClick} />
      </div>
      <SubcategoryBreakdownModal
        isOpen={Boolean(selectedMonth)}
        data={subcategoryForMonth}
        month={selectedMonth}
        onClose={() => setSelectedMonth(null)}
      />
      {!selectedMonth && (
        <Text type="supporting">Click a month to view expense breakdown by subcategory.</Text>
      )}
    </VStack>
  );
};
