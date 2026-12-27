import type { Expense } from '@/features/expenses/types/expense.types';
import { toYYYYMMDD } from '@/services/date';
import type { SpendingOverTimePoint } from '../../types/reports.types';

/** The API leaves out periods with no spending; add them as zero. */
export function fillBuckets(points: SpendingOverTimePoint[], interval: 'day' | 'week' | 'month') {
  if (points.length === 0) return [];
  const amounts = new Map(points.map((p) => [p.bucket, Number(p.amount)]));
  // Local date parts: new Date('YYYY-MM-DD') would be UTC and show the day before.
  const [year, month, day] = points[0].bucket.split('-').map(Number);
  const last = points[points.length - 1].bucket;
  const filled: { bucket: string; amount: number }[] = [];
  for (let i = 0; ; i++) {
    const bucket = toYYYYMMDD(
      interval === 'month'
        ? new Date(year, month - 1 + i, day)
        : new Date(year, month - 1, day + i * (interval === 'week' ? 7 : 1)),
    );
    if (bucket > last) return filled;
    filled.push({ bucket, amount: amounts.get(bucket) ?? 0 });
  }
}

export interface BudgetRow {
  name: string;
  budgetAmount: string | null;
  totalSpent: string;
  periodStart: string | null;
}

export function budgetBars(rows: BudgetRow[]) {
  const shown = rows.filter((r) => Number(r.budgetAmount) > 0 || Number(r.totalSpent) > 0);
  const repeated = (name: string) => shown.filter((r) => r.name === name).length > 1;
  const isOver = (r: BudgetRow) =>
    r.budgetAmount !== null && Number(r.totalSpent) > Number(r.budgetAmount);
  return {
    labels: shown.map((r) =>
      repeated(r.name) && r.periodStart ? `${r.name} (${r.periodStart})` : r.name,
    ),
    budget: shown.map((r) => (r.budgetAmount === null ? null : Number(r.budgetAmount))),
    within: shown.map((r) => (isOver(r) ? null : Number(r.totalSpent))),
    over: shown.map((r) => (isOver(r) ? Number(r.totalSpent) : null)),
  };
}

// Not by tag: an expense with two tags would count twice.
export function sumBySubcategory(expenses: Expense[]) {
  const cents = new Map<string, number>();
  for (const e of expenses) {
    const label = [e.category?.name, e.subcategory?.name].filter(Boolean).join(' / ') || 'Other';
    cents.set(label, (cents.get(label) ?? 0) + Math.round(Number(e.amount) * 100));
  }
  return [...cents]
    .map(([label, total]) => ({ label, amount: total / 100 }))
    .sort((a, b) => b.amount - a.amount);
}
