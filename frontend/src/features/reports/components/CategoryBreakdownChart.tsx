import type { CategoryBreakdownItem } from '../types/reports.types';
import { colorAt } from './charts/chartSetup';
import { DoughnutWithLegend } from './charts/DoughnutWithLegend';

export const CategoryBreakdownChart = ({ data }: { data: CategoryBreakdownItem[] }) => {
  if (data.length === 0) {
    return (
      <div className="alert alert-info" role="alert">
        No spending data available for the selected range.
      </div>
    );
  }

  return (
    <DoughnutWithLegend
      label={`Doughnut chart of spending across ${data.length} categories`}
      slices={data.map((d, i) => ({
        id: d.categoryId,
        label: d.categoryName,
        amount: Number(d.amount),
        color: d.colorCode || colorAt(i),
      }))}
    />
  );
};
