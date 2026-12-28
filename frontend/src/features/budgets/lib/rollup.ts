import { isInside, sameRange, yearRange, type Range } from './period';

export type OwnerKind = 'category' | 'subcategory';

export interface Owner {
  kind: OwnerKind;
  id: string;
}

export interface Budget extends Range {
  ownerId: string;
  amount: string;
}

export interface BudgetNode {
  id: string;
  name: string;
  color: string | null;
  /** Sorted by start, then end. */
  budgets: Budget[];
  /** Cents. `null` means nothing is counted in the year. */
  total: number | null;
  fromSubs: boolean;
  subs: BudgetNode[];
}

const money = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' });

export function toCents(amount: string): number {
  return Math.round(Number(amount) * 100);
}

export function formatMoney(cents: number): string {
  return money.format(cents / 100);
}

export function uniqueBudgets(budgets: Budget[]): Budget[] {
  return [...new Map(budgets.map((b) => [`${b.ownerId}|${b.start}|${b.end}`, b])).values()];
}

const sum = (cents: number[]) =>
  cents.length === 0 ? null : cents.reduce((total, value) => total + value, 0);

/** Total of one owner's budgets in the year. A budget inside another is not added again. */
export function rowTotal(budgets: Budget[], year: number): number | null {
  const inYear = budgets.filter((b) => isInside(b, yearRange(year)));
  const outer = inYear.filter((b) => !inYear.some((other) => other !== b && isInside(b, other)));
  return sum(outer.map((b) => toCents(b.amount)));
}

export function distinctRanges(budgets: Budget[], year: number): Range[] {
  const ranges = [yearRange(year)];
  for (const { start, end } of budgets) {
    if (!ranges.some((range) => sameRange(range, { start, end }))) ranges.push({ start, end });
  }
  return ranges;
}

const budgetsOf = (budgets: Budget[], ownerId: string) =>
  budgets
    .filter((b) => b.ownerId === ownerId)
    .sort((a, b) => a.start.localeCompare(b.start) || a.end.localeCompare(b.end));

const byName = (a: { name: string }, b: { name: string }) =>
  a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });

/** Categories and their subcategories, both in name order. */
export function buildTree(
  categories: { id: string; name: string; colorCode?: string | null }[],
  subcategories: { id: string; name: string; categoryId: string }[],
  categoryBudgets: Budget[],
  subcategoryBudgets: Budget[],
  year: number,
): BudgetNode[] {
  const ownCategory = uniqueBudgets(categoryBudgets);
  const ownSubcategory = uniqueBudgets(subcategoryBudgets);

  return [...categories].sort(byName).map((category) => {
    const subs = subcategories
      .filter((sub) => sub.categoryId === category.id)
      .sort(byName)
      .map((sub): BudgetNode => {
        const budgets = budgetsOf(ownSubcategory, sub.id);
        return {
          id: sub.id,
          name: sub.name,
          color: null,
          budgets,
          total: rowTotal(budgets, year),
          fromSubs: false,
          subs: [],
        };
      });
    const budgets = budgetsOf(ownCategory, category.id);
    const own = rowTotal(budgets, year);
    const subSum = sum(subs.flatMap((sub) => (sub.total === null ? [] : [sub.total])));
    const fromSubs = subSum !== null && (own === null || subSum > own);
    return {
      id: category.id,
      name: category.name,
      color: category.colorCode ?? null,
      budgets,
      total: fromSubs ? subSum : own,
      fromSubs,
      subs,
    };
  });
}
