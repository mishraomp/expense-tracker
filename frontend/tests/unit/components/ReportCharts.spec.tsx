import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import {
  budgetBars,
  fillBuckets,
  sumBySubcategory,
} from '@/features/reports/components/charts/chartData';
import { IncomeVsExpenseChart } from '@/features/reports/components/IncomeVsExpenseChart';
import { SubcategoryBreakdownChart } from '@/features/reports/components/SubcategoryBreakdownChart';
import type { Expense } from '@/features/expenses/types/expense.types';

// jsdom has no canvas.
vi.mock('react-chartjs-2', () => ({
  Line: () => <canvas />,
  Bar: () => <canvas />,
  Doughnut: () => <canvas />,
}));

describe('fillBuckets', () => {
  it('adds empty months as zero', () => {
    const points = [
      { bucket: '2025-11-01', amount: '10.50' },
      { bucket: '2026-02-01', amount: '2' },
    ];
    expect(fillBuckets(points, 'month')).toEqual([
      { bucket: '2025-11-01', amount: 10.5 },
      { bucket: '2025-12-01', amount: 0 },
      { bucket: '2026-01-01', amount: 0 },
      { bucket: '2026-02-01', amount: 2 },
    ]);
  });

  it('steps by day and by week without shifting dates', () => {
    const ends = (a: string, b: string) => [
      { bucket: a, amount: '1' },
      { bucket: b, amount: '1' },
    ];
    expect(fillBuckets(ends('2026-03-07', '2026-03-09'), 'day').map((p) => p.bucket)).toEqual([
      '2026-03-07',
      '2026-03-08',
      '2026-03-09',
    ]);
    expect(fillBuckets(ends('2026-03-02', '2026-03-16'), 'week').map((p) => p.bucket)).toEqual([
      '2026-03-02',
      '2026-03-09',
      '2026-03-16',
    ]);
  });
});

describe('budgetBars', () => {
  it('splits spend into within and over budget, and drops empty rows', () => {
    const row = (name: string, budgetAmount: string | null, totalSpent: string) => ({
      name,
      budgetAmount,
      totalSpent,
      periodStart: null,
    });
    expect(
      budgetBars([
        row('Food', '100', '40'),
        row('Fun', '50', '75'),
        row('Gifts', null, '5'),
        row('Unused', null, '0'),
      ]),
    ).toEqual({
      labels: ['Food', 'Fun', 'Gifts'],
      budget: [100, 50, null],
      within: [40, null, 5],
      over: [null, 75, null],
    });
  });

  it('tells apart two periods of the same name', () => {
    const row = (periodStart: string) => ({
      name: 'Food',
      budgetAmount: '1',
      totalSpent: '0',
      periodStart,
    });
    expect(budgetBars([row('2026-01-01'), row('2026-02-01')]).labels).toEqual([
      'Food (2026-01-01)',
      'Food (2026-02-01)',
    ]);
  });
});

describe('sumBySubcategory', () => {
  it('adds amounts in each subcategory, largest first', () => {
    const expense = (sub: string, amount: number) =>
      ({ category: { name: 'Home' }, subcategory: { name: sub }, amount }) as unknown as Expense;
    expect(sumBySubcategory([expense('A', 0.1), expense('B', 5), expense('A', 0.2)])).toEqual([
      { label: 'Home / B', amount: 5 },
      { label: 'Home / A', amount: 0.3 },
    ]);
  });
});

describe('SubcategoryBreakdownChart', () => {
  const data = [
    {
      subcategoryId: 's1',
      subcategoryName: 'Groceries',
      categoryId: 'c1',
      categoryName: 'Food',
      colorCode: null,
      amount: '30',
    },
  ];

  it('opens line items from a legend button', () => {
    const onClick = vi.fn();
    render(<SubcategoryBreakdownChart data={data} onSubcategoryClick={onClick} />);
    fireEvent.click(screen.getByRole('button', { name: /Groceries \(Food\)/ }));
    expect(onClick).toHaveBeenCalledWith(data[0]);
  });
});

describe('IncomeVsExpenseChart', () => {
  it('selects a month from a button', () => {
    const onMonthClick = vi.fn();
    render(
      <IncomeVsExpenseChart
        report={{
          totalIncome: 5,
          totalExpenses: 2,
          netSavings: 3,
          savingsRate: 60,
          incomeByMonth: [
            { month: '2026-01', income: 5, expenses: 2, netSavings: 3, savingsRate: 60 },
          ],
        }}
        onMonthClick={onMonthClick}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: '2026-01' }));
    expect(onMonthClick).toHaveBeenCalledWith('2026-01');
  });
});
