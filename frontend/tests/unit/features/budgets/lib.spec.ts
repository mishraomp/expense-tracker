import { describe, expect, it } from 'vitest';
import {
  isInside,
  monthRange,
  periodOf,
  rangeLabel,
  sameRange,
  yearRange,
} from '@/features/budgets/lib/period';
import {
  buildTree,
  distinctRanges,
  formatMoney,
  rowTotal,
  toCents,
} from '@/features/budgets/lib/rollup';

const b = (ownerId: string, start: string, end: string, amount: string) => ({
  ownerId,
  start,
  end,
  amount,
});
const year = b('c1', '2026-01-01', '2026-12-31', '15000.00');
const march = b('c1', '2026-03-01', '2026-03-31', '800.00');
const home = [{ id: 'c1', name: 'Home' }];
const strata = [{ id: 's1', name: 'Strata', categoryId: 'c1' }];

describe('budget date ranges', () => {
  it('ends February on the 29th in a leap year', () =>
    expect(monthRange(2028, 2)).toEqual({ start: '2028-02-01', end: '2028-02-29' }));
  it('reads the period type from the dates', () => {
    expect(periodOf(yearRange(2026), 2026)).toEqual({ type: 'yearly' });
    expect(periodOf(march, 2026)).toEqual({ type: 'monthly', month: 3 });
    expect(periodOf({ start: '2026-06-01', end: '2026-08-15' }, 2026)).toEqual({ type: 'custom' });
    expect(periodOf(yearRange(2025), 2026)).toEqual({ type: 'custom' });
  });
  it('labels ranges without shifting days', () => {
    expect(rangeLabel(yearRange(2026))).toBe('Year 2026');
    expect(rangeLabel(march)).toBe('March 2026');
    expect(rangeLabel({ start: '2026-06-01', end: '2026-08-15' })).toBe(
      'Jun 1, 2026 - Aug 15, 2026',
    );
    expect(rangeLabel({ start: '1970-01-01', end: '9999-12-31' })).toBe('All time');
  });
  it('compares ranges, edges included', () => {
    expect(sameRange(march, monthRange(2026, 3))).toBe(true);
    expect(sameRange(march, year)).toBe(false);
    expect(isInside(march, year)).toBe(true);
    expect(isInside(year, year)).toBe(true);
    expect(isInside(year, march)).toBe(false);
  });
});

describe('budget totals', () => {
  it('does not add a budget inside a longer one', () =>
    expect(rowTotal([year, march], 2026)).toBe(1_500_000));
  it('adds separate months', () =>
    expect(rowTotal([march, b('c1', '2026-04-01', '2026-04-30', '200.50')], 2026)).toBe(100_050));
  it('adds budgets that only partly overlap', () =>
    expect(
      rowTotal(
        [b('c1', '2026-01-01', '2026-06-30', '100'), b('c1', '2026-06-01', '2026-09-30', '50')],
        2026,
      ),
    ).toBe(15_000));
  it('leaves out budgets that run outside the year', () =>
    expect(rowTotal([b('c1', '2025-12-01', '2026-01-31', '99')], 2026)).toBeNull());
  it('counts a month even when an all-time budget covers it', () =>
    expect(rowTotal([b('c1', '1970-01-01', '9999-12-31', '1'), march], 2026)).toBe(80_000));
  it('adds money in cents and formats it', () => {
    expect(toCents('0.29')).toBe(29);
    expect(formatMoney(123_450)).toBe('$1,234.50');
  });
  it('uses the larger of a category and its subcategories', () => {
    const [node] = buildTree(
      home,
      strata,
      [b('c1', '2026-01-01', '2026-12-31', '1000')],
      [b('s1', '2026-01-01', '2026-12-31', '47000.50')],
      2026,
    );
    expect(node).toMatchObject({ total: 4_700_050, fromSubs: true });
  });
  it('keeps the category total when the subcategories only match it', () => {
    const [node] = buildTree(home, strata, [year], [{ ...year, ownerId: 's1' }], 2026);
    expect(node).toMatchObject({ total: 1_500_000, fromSubs: false });
  });
  it('tells a zero budget from no budget', () => {
    const [none] = buildTree(home, strata, [], [], 2026);
    expect(none).toMatchObject({ total: null, fromSubs: false, color: null });
    const [zero] = buildTree(home, strata, [], [{ ...march, ownerId: 's1', amount: '0' }], 2026);
    expect(zero).toMatchObject({ total: 0, fromSubs: true });
  });
  it('sorts budgets by start, then end', () => {
    const april = b('c1', '2026-04-01', '2026-04-30', '1');
    const input = [april, year, march];
    const [node] = buildTree(home, [], input, [], 2026);
    expect(node.budgets).toEqual([year, march, april]);
    expect(input).toEqual([april, year, march]);
  });
  it('counts a repeated report row once', () => {
    const [node] = buildTree(home, [], [year, { ...year }], [], 2026);
    expect(node.budgets).toHaveLength(1);
    expect(node.total).toBe(1_500_000);
  });
  it('asks for each range once', () =>
    expect(distinctRanges([year, march, { ...march, ownerId: 'c2' }], 2026)).toEqual([
      yearRange(2026),
      { start: march.start, end: march.end },
    ]));
});

describe('budget row order', () => {
  it('sorts categories and their subcategories by name, ignoring case', () => {
    const named = (...names: string[]) => names.map((name) => ({ id: name, name }));
    const tree = buildTree(
      named('travel', 'Home', 'auto', 'Food'),
      named('water', 'Strata', 'hydro').map((sub) => ({ ...sub, categoryId: 'Home' })),
      [],
      [],
      2026,
    );
    expect(tree.map((node) => node.name)).toEqual(['auto', 'Food', 'Home', 'travel']);
    expect(tree[2].subs.map((node) => node.name)).toEqual(['hydro', 'Strata', 'water']);
  });
});
