import { Banner } from '@astryxdesign/core/Banner';
import { Spinner } from '@astryxdesign/core/Spinner';
import { VStack } from '@astryxdesign/core/Stack';
import { ExcludeTagsFilter } from '@/components/tags/ExcludeTagsFilter';
import { SelectField } from '@/components/ui/Field';
import { PageHeader } from '@/components/ui/PageHeader';
import { useState } from 'react';
import { useBudgetsData } from '../api/budgetsApi';
import { BudgetRow } from '../components/BudgetRow';
import { yearRange } from '../lib/period';
import { formatMoney } from '../lib/rollup';

const FIRST_YEAR = 2025;

export default function BudgetsPage() {
  const currentYear = new Date().getFullYear();
  const [year, setYear] = useState(currentYear);
  const [excludedTagIds, setExcludedTagIds] = useState<string[]>([]);
  const { tree, spending, isLoading, isError, budgetsAreCurrent } = useBudgetsData(
    year,
    excludedTagIds.join(',') || undefined,
  );
  const [actionError, setActionError] = useState<string | null>(null);

  const years = Array.from({ length: currentYear + 2 - FIRST_YEAR }, (_, i) => FIRST_YEAR + i);
  const budgeted = tree.filter((node) => node.total !== null);
  const totalBudget = budgeted.reduce((sum, node) => sum + (node.total ?? 0), 0);
  const yearSpending = spending(yearRange(year));
  const totalSpent =
    yearSpending &&
    budgeted.reduce((sum, node) => sum + (yearSpending.category.get(node.id) ?? 0), 0);

  const content = () => {
    const alert = isError && <Banner role="alert" status="error" title="Failed to load budgets" />;
    // Nothing was ever loaded, so there are no rows to keep.
    if (isLoading) return alert || <Spinner role="status" label="Loading..." />;
    return (
      <VStack gap={3}>
        {alert}
        <ul className="stack-list">
          {tree.map((node) => (
            <BudgetRow
              key={node.id}
              kind="category"
              node={node}
              year={year}
              spending={spending}
              unavailable={isError}
              canEdit={budgetsAreCurrent}
              onActionError={setActionError}
            />
          ))}
        </ul>
      </VStack>
    );
  };

  return (
    <VStack gap={5}>
      <PageHeader
        title="Budgets"
        description={
          isLoading || isError
            ? undefined
            : totalSpent === undefined
              ? 'loading'
              : `Spent ${formatMoney(totalSpent)} of ${formatMoney(totalBudget)}`
        }
        actions={
          <SelectField label="Year" value={year} onChange={(e) => setYear(Number(e.target.value))}>
            {years.map((option) => (
              <option key={option} value={option}>
                {option}
              </option>
            ))}
          </SelectField>
        }
      />
      <ExcludeTagsFilter selectedTagIds={excludedTagIds} onChange={setExcludedTagIds} />
      {content()}
      {actionError && (
        <div className="sticky-notice">
          <Banner role="alert" status="warning" title={actionError} />
        </div>
      )}
    </VStack>
  );
}
