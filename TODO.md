# TODO

## 1. ~~Fix `bulkCreate` N-refresh problem in `ExpensesService`~~ ✅ Done

`ExpensesService.bulkCreate()` (`backend/src/modules/expenses/expenses.service.ts:922`) loops and calls
`prisma.expense.create()` once per expense. Each `INSERT` fires the `AFTER INSERT ... FOR EACH STATEMENT`
trigger, which runs a full `REFRESH MATERIALIZED VIEW CONCURRENTLY mv_expense_list`. A bulk import of N
expenses currently triggers N sequential full-view refreshes.

**Fix:** switch to a single batch insert (e.g. `prisma.expense.createMany`, or wrap the loop's inserts in
one statement/transaction) so the CRUD trigger fires once per bulk-create call instead of once per row,
and the MV refreshes once at the end.

## 2. Replace `mv_expense_list` materialized view with a hand-rolled trigger-maintained table

`mv_expense_list` (`backend/migrations/V2.9.0__expense_list_mv.sql`, `V3.1.0`, `V3.1.1`) is a true Postgres
`MATERIALIZED VIEW` that gets a full `REFRESH MATERIALIZED VIEW CONCURRENTLY` on every write (`expenses`
INSERT/UPDATE/DELETE via statement-level triggers, plus row-level triggers on `attachments`/`categories`/
`subcategories`/`tags`). Refresh cost is O(all rows across all users) per write, not O(affected rows), and
`REFRESH CONCURRENTLY` only allows one execution at a time per MV, so concurrent writers serialize on it.

`pg_ivm` was evaluated as an incremental-maintenance alternative but is not viable: the view combines
outer joins (`LEFT JOIN categories`/`subcategories`) with correlated aggregate subqueries (tags
`jsonb_agg`/`array_agg`, attachment/item `COUNT`, item names `string_agg`), and `pg_ivm` explicitly
disallows aggregates/subqueries in outer-join views.

**Plan:**
- Convert `mv_expense_list` to a plain table.
- Add an `upsert_mv_expense_list_row(expense_id)` function that recomputes and upserts just the affected row.
- Replace the full-refresh triggers with row-level calls to that function
  (`expenses`/`expense_tags`/`expense_items`/`attachments` keyed by `expense_id`).
- For `categories`/`subcategories`/`tags` renames, do a targeted `UPDATE ... WHERE category_id = NEW.id`
  (etc.) instead of a full rebuild.
- One-time backfill insert using the original full `SELECT` to populate the table on cutover.

## 3. ~~Split `ReportsService`/`ReportsController` (arch-single-responsibility)~~ ✅ Done

`ReportsService` was split by domain into `SpendingReportsService`, `BudgetReportsService`, and
`IncomeReportsService` (`backend/src/modules/reports/*.ts`), each with their own DTOs/interfaces and unit
test file. `ReportsController` stays as a single thin controller (routes/Swagger docs unchanged) that
injects and delegates to the three services instead of one god service.

## 4. ~~Remaining N+1 query spots (db-avoid-n-plus-one)~~ ✅ Done

- `backend/src/modules/expenses/expense-items.service.ts` `bulkCreate()` — the per-item
  `validateSubcategoryCategory()` loop was replaced with a single batched
  `validateSubcategoryCategoryBatch()` call (`subcategory.findMany` with `id: { in: [...] }}`), which
  `validateSubcategoryCategory()` (used by `create()`/`update()`) now delegates to as well.
- `backend/src/modules/import/import.service.ts` `importFullFromZip()` — categories/subcategories/expenses
  are now pre-fetched in bulk (`findMany`) and diffed in memory against the CSV rows instead of a
  `findFirst` per row; writes are batched via `createMany`/`$transaction` instead of one `create`/`update`
  per row. The per-row duplicate-expense check (`checkForDuplicate`) was replaced with a single
  `expense.findMany` pre-fetch plus an in-memory `Set` (also tracks in-batch duplicates as rows are
  processed).
