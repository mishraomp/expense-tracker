import { Badge } from '@astryxdesign/core/Badge';
import {
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
} from '@astryxdesign/core/Table';
import type { CategoryBudgetReportRow } from '../types/reports.types';

export function CategoryBudgetReportTable({ rows }: { rows: CategoryBudgetReportRow[] }) {
  return (
    <div>
      <div className="stack-table">
        <Table>
          <TableHeader>
            <TableRow>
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
              <TableRow key={`${r.categoryId}-${r.periodStart ?? 'na'}`}>
                <TableCell data-label="Category">
                  <span
                    className="color-dot"
                    style={{ backgroundColor: r.colorCode ?? '#6c757d' }}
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
                <TableCell colSpan={7} className="empty-cell">
                  No data for selected filters
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </div>
    </div>
  );
}
