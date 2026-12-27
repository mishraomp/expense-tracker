import { useState } from 'react';
import { useBudgetsData } from '../api/budgetsApi';
import { BudgetRow } from '../components/BudgetRow';
import { yearRange } from '../lib/period';
import { formatMoney } from '../lib/rollup';

const FIRST_YEAR = 2025;

export default function BudgetsPage() {
  const currentYear = new Date().getFullYear();
  const [year, setYear] = useState(currentYear);
  const { tree, spending, isLoading, isError, budgetsAreCurrent } = useBudgetsData(year);
  const [actionError, setActionError] = useState<string | null>(null);

  const years = Array.from({ length: currentYear + 2 - FIRST_YEAR }, (_, i) => FIRST_YEAR + i);
  const budgeted = tree.filter((node) => node.total !== null);
  const totalBudget = budgeted.reduce((sum, node) => sum + (node.total ?? 0), 0);
  const yearSpending = spending(yearRange(year));
  const totalSpent =
    yearSpending &&
    budgeted.reduce((sum, node) => sum + (yearSpending.category.get(node.id) ?? 0), 0);

  const content = () => {
    const alert = isError && (
      <div className="alert alert-danger" role="alert">
        Failed to load budgets
      </div>
    );
    // Nothing was ever loaded, so there are no rows to keep.
    if (isLoading) {
      if (alert) return alert;
      return (
        <div className="text-center py-5">
          <div className="spinner-border" role="status">
            <span className="visually-hidden">Loading...</span>
          </div>
        </div>
      );
    }
    return (
      <>
        {alert}
        {!isError && (
          <p className="fs-5">
            {totalSpent === undefined
              ? 'loading'
              : `Spent ${formatMoney(totalSpent)} of ${formatMoney(totalBudget)}`}
          </p>
        )}
        <ul className="list-group">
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
      </>
    );
  };

  return (
    <div className="py-2">
      <div className="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-3">
        <h1 className="h3 mb-0">Budgets</h1>
        <div className="d-flex align-items-center gap-2">
          <label htmlFor="budgetYear" className="form-label mb-0">
            Year
          </label>
          <select
            id="budgetYear"
            className="form-select w-auto"
            value={year}
            onChange={(e) => setYear(Number(e.target.value))}
          >
            {years.map((option) => (
              <option key={option} value={option}>
                {option}
              </option>
            ))}
          </select>
        </div>
      </div>
      {content()}
      {actionError && (
        <div className="alert alert-warning sticky-bottom mt-3" role="alert">
          {actionError}
        </div>
      )}
    </div>
  );
}
