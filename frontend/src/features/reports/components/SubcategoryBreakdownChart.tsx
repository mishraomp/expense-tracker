import { Banner } from '@astryxdesign/core/Banner';
import type { SubcategoryBreakdownItem } from '../types/reports.types';
import { colorAt } from './charts/chartSetup';
import { DoughnutWithLegend } from './charts/DoughnutWithLegend';

interface SubcategoryBreakdownChartProps {
  data: SubcategoryBreakdownItem[];
  onSubcategoryClick?: (subcategory: SubcategoryBreakdownItem) => void;
}

export const SubcategoryBreakdownChart = ({
  data,
  onSubcategoryClick,
}: SubcategoryBreakdownChartProps) => {
  if (data.length === 0) {
    return (
      <Banner
        status="info"
        title="No subcategory spending data available for the selected range."
      />
    );
  }

  const description = `Doughnut chart of spending across ${data.length} subcategories`;

  return (
    <>
      {/* SubcategoryBreakdownModal points aria-describedby at this id. */}
      <p id="pie-desc" className="sr-only">
        {description}
      </p>
      <DoughnutWithLegend
        label={description}
        // One colour for each subcategory: a category colour would repeat.
        slices={data.map((d, i) => ({
          id: d.subcategoryId,
          label: `${d.subcategoryName} (${d.categoryName})`,
          amount: Number(d.amount),
          color: colorAt(i),
        }))}
        onSelect={
          onSubcategoryClick &&
          ((id) => {
            const item = data.find((d) => d.subcategoryId === id);
            if (item) onSubcategoryClick(item);
          })
        }
      />
    </>
  );
};
