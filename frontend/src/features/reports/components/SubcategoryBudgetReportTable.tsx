import { Badge } from '@astryxdesign/core/Badge';
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHeader,
  TableHeaderCell,
  TableRow,
} from '@astryxdesign/core/Table';
import type { SubcategoryBudgetReportRow } from '../types/reports.types';

// Add in cents so decimal strings do not pick up floating point errors.
const sumAmounts = (values: (string | null)[]) =>
  (values.reduce((cents, v) => cents + Math.round(Number(v ?? 0) * 100), 0) / 100).toFixed(2);

export function SubcategoryBudgetReportTable({ rows }: { rows: SubcategoryBudgetReportRow[] }) {
  return (
    <div>
      <div className="stack-table">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHeaderCell>Subcategory</TableHeaderCell>
              <TableHeaderCell>Category</TableHeaderCell>
              <TableHeaderCell>Period</TableHeaderCell>
              <TableHeaderCell className="num">Budget</TableHeaderCell>
              <TableHeaderCell className="num">Spent</TableHeaderCell>
              <TableHeaderCell className="num">% Used</TableHeaderCell>
              <TableHeaderCell className="num">Remaining</TableHeaderCell>
              <TableHeaderCell className="center">Over Budget</TableHeaderCell>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((r) => (
              <TableRow key={`${r.subcategoryId}-${r.periodStart ?? 'na'}`}>
                <TableCell data-label="Subcategory">{r.subcategoryName}</TableCell>
                <TableCell data-label="Category">
                  <span
                    className="color-dot"
                    style={{ backgroundColor: r.categoryColor ?? '#6c757d' }}
                  />{' '}
                  {r.categoryName}
                </TableCell>
                <TableCell data-label="Period">
                  {r.periodStart && r.periodEnd ? `${r.periodStart} → ${r.periodEnd}` : '—'}
                  {r.budgetPeriod ? ` (${r.budgetPeriod})` : ''}
                </TableCell>
                <TableCell data-label="Budget" className="num">
                  {r.budgetAmount ?? '—'}
                </TableCell>
                <TableCell data-label="Spent" className="num">
                  {r.totalSpent}
                </TableCell>
                <TableCell data-label="% Used" className="num">
                  {r.percentUsed ?? '—'}
                </TableCell>
                <TableCell data-label="Remaining" className="num">
                  {r.remainingBudget ?? '—'}
                </TableCell>
                <TableCell data-label="Over Budget" className="center">
                  {r.isOverBudget ? (
                    <Badge variant="error" label="Yes" />
                  ) : (
                    <Badge variant="success" label="No" />
                  )}
                </TableCell>
              </TableRow>
            ))}
            {rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={8} className="empty-cell">
                  No data for selected filters
                </TableCell>
              </TableRow>
            )}
          </TableBody>
          {rows.length > 0 && (
            <TableFooter>
              <TableRow>
                <TableCell colSpan={3}>Total</TableCell>
                <TableCell data-label="Budget" className="num">
                  {sumAmounts(rows.map((r) => r.budgetAmount))}
                </TableCell>
                <TableCell data-label="Spent" className="num">
                  {sumAmounts(rows.map((r) => r.totalSpent))}
                </TableCell>
                <TableCell colSpan={3} />
              </TableRow>
            </TableFooter>
          )}
        </Table>
      </div>
    </div>
  );
}
