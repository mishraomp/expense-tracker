import { render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { SubcategoryBudgetReportTable } from '../../../src/features/reports/components/SubcategoryBudgetReportTable';
import type { SubcategoryBudgetReportRow } from '../../../src/features/reports/types/reports.types';

const row = (
  id: string,
  budgetAmount: string | null,
  totalSpent: string,
): SubcategoryBudgetReportRow => ({
  subcategoryId: id,
  subcategoryName: `Sub ${id}`,
  categoryId: 'c1',
  categoryName: 'Bills',
  categoryType: 'custom',
  categoryColor: null,
  categoryIcon: null,
  budgetAmount,
  budgetPeriod: 'annual',
  periodStart: '2027-01-01',
  periodEnd: '2027-12-31',
  totalSpent,
  percentUsed: null,
  remainingBudget: null,
  isOverBudget: false,
  overBudgetAmount: null,
});

describe('SubcategoryBudgetReportTable totals', () => {
  it('shows total budgeted and total spent after the last row', () => {
    render(
      <SubcategoryBudgetReportTable
        rows={[row('a', '860.00', '0.10'), row('b', '1800.00', '0.20'), row('c', null, '5')]}
      />,
    );

    const totalRow = screen.getAllByRole('row').at(-1)!;
    const cells = within(totalRow)
      .getAllByRole('cell')
      .map((cell) => cell.textContent);

    expect(cells).toEqual(['Total', '2660.00', '5.30', '']);
  });

  it('shows no total row when there is no data', () => {
    render(<SubcategoryBudgetReportTable rows={[]} />);

    expect(screen.queryByText('Total')).toBeNull();
  });
});
