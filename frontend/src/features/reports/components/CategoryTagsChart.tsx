import { Bar } from 'react-chartjs-2';
import type { Expense } from '@/features/expenses/types/expense.types';
import { sumBySubcategory } from './charts/chartData';
import { COLORS, money } from './charts/chartSetup';

export function CategoryTagsChart({ expenses }: { expenses: Expense[] }) {
  const totals = sumBySubcategory(expenses);
  if (totals.length === 0) return null;

  return (
    // The height follows the number of bars. Long lists scroll.
    <div className="chart-scroll mb-3">
      <div className="chart-box" style={{ height: `${totals.length * 2 + 4}rem` }}>
        <Bar
          aria-label={`Bar chart of matching spending across ${totals.length} subcategories`}
          data={{
            labels: totals.map((t) => t.label),
            datasets: [
              {
                label: 'Spent',
                data: totals.map((t) => t.amount),
                backgroundColor: COLORS.blue,
                borderRadius: 4,
              },
            ],
          }}
          options={{
            indexAxis: 'y',
            maintainAspectRatio: false,
            scales: { x: { beginAtZero: true, ticks: { callback: (v) => money(Number(v)) } } },
            plugins: {
              legend: { display: false },
              tooltip: { callbacks: { label: (item) => ` ${money(item.parsed.x ?? 0)}` } },
            },
          }}
        />
      </div>
    </div>
  );
}
