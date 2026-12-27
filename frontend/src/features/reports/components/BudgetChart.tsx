import { Bar } from 'react-chartjs-2';
import { budgetBars, type BudgetRow } from './charts/chartData';
import { COLORS, money } from './charts/chartSetup';

export function BudgetChart({ rows }: { rows: BudgetRow[] }) {
  const { labels, budget, within, over } = budgetBars(rows);
  if (labels.length === 0) return null;

  const bars = (label: string, data: (number | null)[], color: string) => ({
    label,
    data,
    backgroundColor: color,
    borderRadius: 4,
    // Each row has "within" or "over", never both.
    skipNull: true,
  });

  return (
    // The height follows the number of rows. Long lists scroll.
    <div className="chart-scroll mb-3">
      <div className="chart-box" style={{ height: `${labels.length * 2.5 + 5}rem` }}>
        <Bar
          aria-label={`Bar chart of budget and spending for ${labels.length} budget rows`}
          data={{
            labels,
            datasets: [
              bars('Budget', budget, COLORS.grey),
              bars('Spent', within, COLORS.blue),
              bars('Spent, over budget', over, COLORS.red),
            ],
          }}
          options={{
            indexAxis: 'y',
            maintainAspectRatio: false,
            scales: { x: { beginAtZero: true, ticks: { callback: (v) => money(Number(v)) } } },
            plugins: {
              tooltip: {
                callbacks: {
                  label: (item) => ` ${item.dataset.label}: ${money(item.parsed.x ?? 0)}`,
                },
              },
            },
          }}
        />
      </div>
    </div>
  );
}
