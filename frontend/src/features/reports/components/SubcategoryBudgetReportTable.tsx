import type { SubcategoryBudgetReportRow } from '../types/reports.types';

// Add in cents so decimal strings do not pick up floating point errors.
const sumAmounts = (values: (string | null)[]) =>
  (values.reduce((cents, v) => cents + Math.round(Number(v ?? 0) * 100), 0) / 100).toFixed(2);

export function SubcategoryBudgetReportTable({ rows }: { rows: SubcategoryBudgetReportRow[] }) {
  return (
    <div className="table-responsive">
      <table className="table table-sm align-middle">
        <thead>
          <tr>
            <th>Subcategory</th>
            <th>Category</th>
            <th>Period</th>
            <th className="text-end">Budget</th>
            <th className="text-end">Spent</th>
            <th className="text-end">% Used</th>
            <th className="text-end">Remaining</th>
            <th className="text-center">Over Budget</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={`${r.subcategoryId}-${r.periodStart ?? 'na'}`}>
              <td>{r.subcategoryName}</td>
              <td>
                <span
                  className="badge me-2"
                  style={{ backgroundColor: r.categoryColor ?? '#6c757d' }}
                >
                  &nbsp;
                </span>
                {r.categoryName}
              </td>
              <td>
                {r.periodStart && r.periodEnd ? `${r.periodStart} → ${r.periodEnd}` : '—'}
                {r.budgetPeriod ? ` (${r.budgetPeriod})` : ''}
              </td>
              <td className="text-end">{r.budgetAmount ?? '—'}</td>
              <td className="text-end">{r.totalSpent}</td>
              <td className="text-end">{r.percentUsed ?? '—'}</td>
              <td className="text-end">{r.remainingBudget ?? '—'}</td>
              <td className="text-center">
                {r.isOverBudget ? (
                  <span className="badge bg-danger">Yes</span>
                ) : (
                  <span className="badge bg-success">No</span>
                )}
              </td>
            </tr>
          ))}
          {rows.length === 0 && (
            <tr>
              <td colSpan={8} className="text-center text-muted py-4">
                No data for selected filters
              </td>
            </tr>
          )}
        </tbody>
        {rows.length > 0 && (
          <tfoot>
            <tr className="fw-bold">
              <td colSpan={3}>Total</td>
              <td className="text-end">{sumAmounts(rows.map((r) => r.budgetAmount))}</td>
              <td className="text-end">{sumAmounts(rows.map((r) => r.totalSpent))}</td>
              <td colSpan={3} />
            </tr>
          </tfoot>
        )}
      </table>
    </div>
  );
}
