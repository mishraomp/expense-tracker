import { Button } from '@astryxdesign/core/Button';
import { Banner } from '@astryxdesign/core/Banner';
import { Bar } from 'react-chartjs-2';
import type { IncomeVsExpenseResponse } from '../types/reports.types';
import { COLORS, money } from './charts/chartSetup';

interface IncomeVsExpenseChartProps {
  report: IncomeVsExpenseResponse;
  onMonthClick?: (month: string) => void;
}

export const IncomeVsExpenseChart = ({ report, onMonthClick }: IncomeVsExpenseChartProps) => {
  if (report.incomeByMonth.length === 0) {
    return (
      <Banner status="info" title="No income/expense data available for the selected range." />
    );
  }

  const months = report.incomeByMonth.map((m) => m.month).sort();
  // The bars add up the same rows that the month breakdown shows.
  const expenses = months.map((month) =>
    (report.expensesBySubcategoryByMonth ?? [])
      .filter((r) => r.month === month)
      .reduce((sum, r) => sum + r.amount, 0),
  );
  const income = months.map(
    (month) => report.incomeByMonth.find((m) => m.month === month)?.income ?? 0,
  );

  return (
    <>
      <div className={`chart-box ${onMonthClick ? 'is-clickable' : ''}`}>
        <Bar
          aria-label={`Bar chart of income and expenses for ${months.length} months`}
          data={{
            labels: months,
            datasets: [
              {
                label: 'Expenses',
                data: expenses,
                backgroundColor: COLORS.orange,
                borderRadius: 4,
              },
              { label: 'Income', data: income, backgroundColor: COLORS.blue, borderRadius: 4 },
            ],
          }}
          options={{
            maintainAspectRatio: false,
            interaction: { mode: 'index', intersect: false },
            onClick: (_event, elements) => {
              if (elements.length) onMonthClick?.(months[elements[0].index]);
            },
            scales: { y: { beginAtZero: true, ticks: { callback: (v) => money(Number(v)) } } },
            plugins: {
              tooltip: {
                callbacks: {
                  label: (item) => ` ${item.dataset.label}: ${money(item.parsed.y ?? 0)}`,
                },
              },
            },
          }}
        />
      </div>
      {/* Canvas bars cannot take focus; these buttons are the keyboard path. */}
      <div className="chip-row" role="group" aria-label="Show a month">
        {months.map((month) => (
          <Button
            key={month}
            label={month}
            size="sm"
            variant="secondary"
            onClick={() => onMonthClick?.(month)}
          />
        ))}
      </div>
    </>
  );
};
