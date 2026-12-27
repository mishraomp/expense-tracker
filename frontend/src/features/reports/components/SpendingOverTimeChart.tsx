import { Banner } from '@astryxdesign/core/Banner';
import { Line } from 'react-chartjs-2';
import type { SpendingOverTimePoint } from '../types/reports.types';
import { fillBuckets } from './charts/chartData';
import { COLORS, money } from './charts/chartSetup';

interface SpendingOverTimeChartProps {
  data: SpendingOverTimePoint[];
  interval: 'day' | 'week' | 'month';
}

export const SpendingOverTimeChart = ({ data, interval }: SpendingOverTimeChartProps) => {
  if (data.length === 0) {
    return <Banner status="info" title="No data available for the selected range." />;
  }

  const points = fillBuckets(data, interval);

  return (
    <div className="chart-box">
      <Line
        aria-label={`Line chart of spending from ${points[0].bucket} to ${points[points.length - 1].bucket}`}
        data={{
          labels: points.map((p) => p.bucket),
          datasets: [
            {
              label: 'Spending',
              data: points.map((p) => p.amount),
              borderColor: COLORS.blue,
              backgroundColor: `${COLORS.blue}26`,
              borderWidth: 2,
              pointRadius: points.length > 60 ? 0 : 4,
              fill: true,
            },
          ],
        }}
        options={{
          maintainAspectRatio: false,
          interaction: { mode: 'index', intersect: false },
          scales: { y: { beginAtZero: true, ticks: { callback: (v) => money(Number(v)) } } },
          plugins: {
            legend: { display: false },
            tooltip: { callbacks: { label: (item) => ` ${money(item.parsed.y ?? 0)}` } },
          },
        }}
      />
    </div>
  );
};
