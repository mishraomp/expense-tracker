# Budgets Tab Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move budgets out of Categories into a `/budgets` tab that shows spending against yearly, monthly and custom-range budgets and edits them.

**Architecture:** Frontend only. Rows come from the category and subcategory lists, budgets from the two budget report requests, spending from the two spending requests (once per distinct date range). Date and total logic are pure functions; the page only renders them.

**Tech Stack:** React 19, TypeScript strict, TanStack Query and Router, Bootstrap 5, Sass, Vitest with Testing Library.

**Spec:** [specs/budgets-tab-design.md](budgets-tab-design.md)

## Global Constraints

- No backend, database, OpenAPI or MCP changes. No new npm packages.
- Do not change Reports or the Expenses page.
- Dates are `YYYY-MM-DD` strings. Never pass one to `new Date(string)`; no local-time conversion.
- Money is added in integer cents.
- Every save and clear sends both `budgetStartDate` and `budgetEndDate`. `budgetAmount` is a string, or `null` to clear.
- Categories save with `PUT /categories/{id}`, subcategories with `PATCH /subcategories/{id}`. Send budget fields only.
- CSS in `theme.scss`, `rem`/`em` only, works on a phone. Inline style only for bar width and category colour.
- "Over" is written in words, not shown by colour alone.
- Paths below are relative to `frontend/`; run commands there.
- **Do not commit unless the user asks.** The tree already holds unrelated chart work, including `theme.scss`, so never `git add -A`.

## Review Focus

1. A date change saves the new budget but clearing the old one fails: say both now exist, and refresh the list (Task 3).
2. Spending is still loading or failed: never show `$0.00` spent as if it were true (Task 3).
3. A budget of `0` with spending: says "over", no `NaN` or infinite bar (Task 3).
4. February in a leap year: a monthly budget ends on the 29th (Task 1).
5. Amounts such as `-5`, `1e3`, `1.234` or empty: refused, nothing sent (Task 3).

---

### Task 1: Date ranges and totals

**Files:**
- Create: `src/features/budgets/lib/period.ts`, `src/features/budgets/lib/rollup.ts`
- Test: `tests/unit/features/budgets/lib.spec.ts`

**Interfaces — Produces:**

```ts
// period.ts
export interface Range { start: string; end: string }
export type PeriodType = 'yearly' | 'monthly' | 'custom';
export function yearRange(year: number): Range;
export function monthRange(year: number, month: number): Range; // month 1-12
export function periodOf(range: Range, year: number): { type: PeriodType; month?: number };
export function rangeLabel(range: Range): string;
export function sameRange(a: Range, b: Range): boolean;
export function isInside(inner: Range, outer: Range): boolean;

// rollup.ts
export type OwnerKind = 'category' | 'subcategory';
export interface Owner { kind: OwnerKind; id: string }
export interface Budget extends Range { ownerId: string; amount: string }
export interface BudgetNode {
  id: string; name: string; color: string | null;
  budgets: Budget[];      // sorted by start, then end
  total: number | null;   // cents; null = nothing counted in the year
  fromSubs: boolean;
  subs: BudgetNode[];
}
export function toCents(amount: string): number;
export function formatMoney(cents: number): string; // "$1,234.50"
export function uniqueBudgets(budgets: Budget[]): Budget[]; // by ownerId + start + end
export function rowTotal(budgets: Budget[], year: number): number | null;
export function distinctRanges(budgets: Budget[], year: number): Range[]; // year range first
export function buildTree(
  categories: { id: string; name: string; colorCode?: string | null }[],
  subcategories: { id: string; name: string; categoryId: string }[],
  categoryBudgets: Budget[],
  subcategoryBudgets: Budget[],
  year: number,
): BudgetNode[];
```

Rules for `rowTotal`: take budgets inside `yearRange(year)`; drop any that is inside another; add the rest; `null` if none. `buildTree` passes both budget lists through `uniqueBudgets` first (two identical ranges would otherwise drop each other). For a category, `total` is the larger of its own total and the sum of its subcategories' totals (`null` only if both are), and `fromSubs` is true when the subcategory sum is strictly larger or it has no own total.

- [ ] **Step 1: Write the failing tests**

```ts
const b = (ownerId: string, start: string, end: string, amount: string) => ({ ownerId, start, end, amount });
const year = b('c1', '2026-01-01', '2026-12-31', '15000.00');
const march = b('c1', '2026-03-01', '2026-03-31', '800.00');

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
  expect(rangeLabel({ start: '2026-06-01', end: '2026-08-15' })).toBe('Jun 1, 2026 - Aug 15, 2026');
  expect(rangeLabel({ start: '1970-01-01', end: '9999-12-31' })).toBe('All time');
});
it('does not add a budget inside a longer one', () =>
  expect(rowTotal([year, march], 2026)).toBe(1_500_000));
it('adds separate months', () =>
  expect(rowTotal([march, b('c1', '2026-04-01', '2026-04-30', '200.50')], 2026)).toBe(100_050));
it('adds budgets that only partly overlap', () =>
  expect(rowTotal([b('c1', '2026-01-01', '2026-06-30', '100'), b('c1', '2026-06-01', '2026-09-30', '50')], 2026)).toBe(15_000));
it('leaves out budgets that run outside the year', () =>
  expect(rowTotal([b('c1', '2025-12-01', '2026-01-31', '99')], 2026)).toBeNull());
it('uses the larger of a category and its subcategories', () => {
  const [node] = buildTree(
    [{ id: 'c1', name: 'Home' }],
    [{ id: 's1', name: 'Strata', categoryId: 'c1' }],
    [b('c1', '2026-01-01', '2026-12-31', '1000')],
    [b('s1', '2026-01-01', '2026-12-31', '47000.50')],
    2026,
  );
  expect(node).toMatchObject({ total: 4_700_050, fromSubs: true });
});
it('counts a repeated report row once', () => {
  const [node] = buildTree([{ id: 'c1', name: 'Home' }], [], [year, { ...year }], [], 2026);
  expect(node.budgets).toHaveLength(1);
  expect(node.total).toBe(1_500_000);
});
it('asks for each range once', () =>
  expect(distinctRanges([year, march, { ...march, ownerId: 'c2' }], 2026))
    .toEqual([yearRange(2026), { start: march.start, end: march.end }]));
```

- [ ] **Step 2: Run** `npx vitest run tests/unit/features/budgets/lib.spec.ts` — Expected: FAIL, modules not found.
- [ ] **Step 3: Write `period.ts` and `rollup.ts`** to the interfaces above.
- [ ] **Step 4: Run** the same command — Expected: PASS.

---

### Task 2: Budgets page, read only

**Files:**
- Create: `src/features/budgets/api/budgetsApi.ts`, `src/features/budgets/components/BudgetLine.tsx`, `src/features/budgets/components/BudgetRow.tsx`, `src/features/budgets/pages/BudgetsPage.tsx`, `src/routes/budgets.tsx`
- Modify: `src/components/layout/Layout.tsx` (link "Budgets" between Reports and Categories, same markup as its neighbours), `src/styles/theme.scss`, `src/routeTree.gen.ts` (generated)
- Test: `tests/unit/features/budgets/BudgetsPage.spec.tsx`

**Interfaces — Consumes:** Task 1; `useCategories()`, `useSubcategories()`, `reportsApi.getCategoryBudgetReport / getSubcategoryBudgetReport / getSpendingByCategory / getSpendingBySubcategory`. The report functions return `budgetAmount`, `periodStart`, `periodEnd` (already cut to 10 characters); ignore `totalSpent`.

**Interfaces — Produces:**

```ts
export interface Spending { category: Map<string, number>; subcategory: Map<string, number> } // cents by id
export function useBudgetsData(year: number): {
  tree: BudgetNode[];
  spending: (range: Range) => Spending | undefined; // undefined while loading
  isLoading: boolean; // true only until the first full load
  isError: boolean; // any request failed
};
```

Every query key this hook creates for reports starts `['reports', 'budgets-tab', ...]`, so it never shares a cache entry with the Reports page. Spending uses `useQueries`, one per `distinctRanges` entry, with `refetchOnMount: 'always'` so a new expense shows up.

**Screen rules:**
- Heading "Budgets", a labelled "Year" select from 2025 to the current year + 1, default current year.
- Header: `Spent $X of $Y`. `Y` = sum of category totals; `X` = the year's spending of categories whose total is not `null`.
- Each category shows its name, then one `BudgetLine` per budget. Subcategories are hidden behind a button with `aria-expanded` and the name "Show <category> subcategories".
- A line shows the range label, a bar and `$spent / $budget`, plus `over $n` when spent is larger. The bar is `role="progressbar"` with `aria-label="<name> <label>"` and `aria-valuenow` from 0 to 100 (100 when over a zero budget).
- When `fromSubs` is true, add a line for the year labelled `Year <y> (from subcategories)` with no edit buttons.
- A row with no budgets shows `not set, spent $n`.
- A budget outside the year shows `not counted in total`.
- Show the full-page spinner only until the lists, budgets and the first spending results have arrived. After that keep the rows mounted (also while refetching); a line whose `spending(range)` is `undefined` shows "loading" instead of figures.
- On error show one alert "Failed to load budgets" and no figures.

- [ ] **Step 1: Write the failing tests.** Set the clock with `vi.useFakeTimers({ toFake: ['Date'] })` and `vi.setSystemTime(new Date(2026, 5, 15))`. Mock `src/services/api` and render `BudgetsPage` in a fresh `QueryClientProvider` (`retry: false`). `get` answers by URL, using the API's snake_case report rows:

| Data | Values |
|---|---|
| Categories | `c1` Groceries, `c2` Vacation, `c3` Transportation |
| Subcategories | `s1` Produce in `c1` |
| Category budgets | `c1` year 2026 `15000.00`; `c1` March 2026 `800.00`; `c2` 2026-06-01 to 2026-08-15 `3000.00`; dates end `T00:00:00.000Z` |
| Spending, year 2026 | `c1` `1200.00`, `c2` `3400.00`, `c3` `950.00` |
| Spending, March | `c1` `900.00` |
| Spending, custom range | `c2` `100.00` |

Tests and assertions:
- `shows each budget against spending in its own dates`: texts `Spent $4,600.00 of $18,000.00`, `$1,200.00 / $15,000.00`, `$900.00 / $800.00`, `over $100.00`, `$100.00 / $3,000.00`, `not set, spent $950.00`.
- `keeps subcategories collapsed until asked`: "Produce" absent, then present after clicking "Show Groceries subcategories".
- `shows no figures when a request fails`: spending request rejects; the alert shows and no text matches `/\$0\.00/`.
- `shows no figures while spending loads`: spending never resolves; a spinner shows and no text matches `/Spent \$/`.

- [ ] **Step 2: Run** `npx vitest run tests/unit/features/budgets/BudgetsPage.spec.tsx` — Expected: FAIL, module not found.
- [ ] **Step 3: Write the data hook, components, page, route (same shape as `routes/categories.tsx`), nav link and styles.**
- [ ] **Step 4: Run** the same command — Expected: PASS.
- [ ] **Step 5: Run** `npx vite build` (regenerates `routeTree.gen.ts`), then `npx tsc -b` — Expected: both succeed.

---

### Task 3: Add, edit and clear budgets

**Files:**
- Create: `src/features/budgets/components/BudgetForm.tsx`
- Modify: `budgetsApi.ts`, `BudgetLine.tsx`, `BudgetRow.tsx`
- Test: `tests/unit/features/budgets/BudgetsPage.spec.tsx`

**Interfaces — Produces:**

```ts
export function useSaveBudget(): UseMutationResult<void, Error,
  { owner: Owner; amount: string; range: Range; previous?: Range }>;
export function useClearBudget(): UseMutationResult<void, Error, { owner: Owner; range: Range }>;
```

Save sends the new range first; if `previous` differs, it then clears `previous`. If that second request fails, throw `Error('New budget saved, but the old one could not be cleared')`. Both hooks invalidate `['categories']`, `['subcategories']` and `['reports']` in `onSettled`.

**Form rules:**
- Buttons: "Add budget" on each category and subcategory; "Edit" and "Clear" on each budget line. Each has an `aria-label` naming the row and period, such as "Edit Groceries March 2026".
- Fields, all labelled: "Amount"; "Period" (Yearly, Monthly, Custom); "Month" for Monthly; "Start date" and "End date" for Custom. Editing fills them from `periodOf`.
- Refuse, with a message and no request: custom dates that do not overlap the selected year ("Switch the year to edit that period"; the page only loads that year's budgets, so saving could silently overwrite one); amount not matching `^\d+(\.\d{1,2})?$` or above `9999999999.99`; missing or reversed custom dates; dates the row already has on another budget ("This row already has a budget for these dates").
- Save and Cancel; Escape cancels. A failed request keeps the form open and shows the message.
- Clear asks `confirm` first; a failure shows an alert on the page.

- [ ] **Step 1: Write the failing tests** (same fixture as Task 2):
- `saves a yearly edit with both dates`: change Groceries' year amount to `16000`; `put` called with `'/categories/c1', { budgetAmount: '16000', budgetStartDate: '2026-01-01', budgetEndDate: '2026-12-31' }` and only once.
- `adds a monthly budget to a subcategory`: Produce, Monthly, May, `90`; `patch` called with `'/subcategories/s1', { budgetAmount: '90', budgetStartDate: '2026-05-01', budgetEndDate: '2026-05-31' }`.
- `clears only that budget`: clear Groceries March with `confirm` true; `put` called with `{ budgetAmount: null, budgetStartDate: '2026-03-01', budgetEndDate: '2026-03-31' }`.
- `moves a budget to new dates`: edit March to April; first `put` sends April, second sends `budgetAmount: null` with March.
- `says when the old budget could not be cleared`: second `put` rejects; the message above shows and the report requests are made again. The second report response includes the new April budget, and the message is still on screen after it renders.
- `refuses bad amounts`: `it.each(['-5', '1e3', '1.234', ''])`, no `put`.
- `refuses custom dates outside the selected year`: add 2027-01-01 to 2027-12-31 to Produce while viewing 2026; message shows, no `patch`.
- `refuses dates the row already has`: add a March budget to Groceries; message shows, no `put`.
- `shows a zero budget with spending as over`: fixture `c2` amount `0`; its progressbar has `aria-valuenow="100"`, and the Vacation row (not the whole page) shows `over $100.00`.

- [ ] **Step 2: Run** `npx vitest run tests/unit/features/budgets` — Expected: the new tests FAIL.
- [ ] **Step 3: Write the hooks and form.** Use a text input with `inputMode="decimal"` for the amount, so `1e3` reaches the check.
- [ ] **Step 4: Run** the same command — Expected: PASS.

---

### Task 4: Take budgets out of Categories

**Files:**
- Modify: `src/features/expenses/components/CategoryList.tsx`, `CreateCategoryModal.tsx`, `EditCategoryModal.tsx`, `SubcategoryManager.tsx`, `src/styles/theme.scss`
- Delete: `tests/unit/components/CategoryBudgets.spec.tsx`
- Create: `tests/unit/components/CategoriesNoBudgets.spec.tsx`

**Changes:**
- `CategoryList`: remove the date filter, presets, total, budget lines and `useSubcategories`.
- All three editors: remove every budget field, state and helper. `EditCategoryModal` and `SubcategoryManager` lose their `startDate`/`endDate` props and call `useCategories()` / `useSubcategories(category.id)`.
- Predefined categories keep "View" with colour editing.
- Remove `.category-date-control` and `.category-date-input` from `theme.scss`, including inside media queries.
- Leave the API hooks and types as they are.

- [ ] **Step 1: Write the failing tests**, reusing the mocks from `CategoryBudgets.spec.tsx`:
- `shows no budget controls`: `CategoryList` has no "From:" label and no text matching `/budget/i`.
- `has no budget fields in any editor`: `CreateCategoryModal` (the real one, via `vi.importActual`), `EditCategoryModal` and `SubcategoryManager` (with its add and rename forms open) have no label or placeholder matching `/budget/i`.
- `saves a category without touching budgets`: save in `EditCategoryModal`; update called with `{ id: 'c1', data: { name: 'Home' } }`.
- `renames a subcategory without touching budgets`: update called with `{ id: 's1', data: { name: 'Mortgage' } }`.
- Move `shows why a subcategory could not be deleted` over unchanged, then delete the old spec file.

- [ ] **Step 2: Run** `npx vitest run tests/unit/components/CategoriesNoBudgets.spec.tsx` — Expected: FAIL (budget controls still there).
- [ ] **Step 3: Make the changes above.**
- [ ] **Step 4: Run** `npm test`, `npx tsc -b` and `npx eslint src/features/budgets src/features/expenses tests/unit` — Expected: all pass.
- [ ] **Step 5: Check in the browser** with `npm run dev` (API on port 3000): `/budgets` at phone and desktop width, the year picker on 2025, 2026 and 2027, and `/categories`. Do not save or clear: this is the user's real data.
